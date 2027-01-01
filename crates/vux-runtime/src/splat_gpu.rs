//! Unified `wgpu 30` Gaussian Splat Compute + Sort + Multi-Pass Compositor Engine (`0 B` Z-Buffer).
//!
//! Architectural guarantees:
//! - `#![forbid(unsafe_code)]`: zero `unsafe` blocks, safe byte serialization.
//! - `0 B` hardware Z-buffer: `depth_stencil: None` on every pipeline and `depth_stencil_attachment: None`
//!   on every render pass.
//! - Camera-relative `det_f64` origin rebasing (`mu - eye`) performed in `f64` strictly before `f32` cast.
//! - 4-pass compositor: `SplatBackPass -> UiLayerPass -> SplatFrontPass -> ModalScrimPass`.
//! - Supports all 5 `SplatRenderMode`s (`DataFieldAdditive`, `DataFieldOit`, `Radiance3D`, `Image2D`,
//!   `PlanarDisk2D`), analytical `fwidth`-AA $2\sigma$ wireframe ring capped to `wireframe_budget`,
//!   and headless offscreen execution for CI parity verification against Tier 0 `rgb_raster`.

use std::collections::BTreeMap;
use std::sync::mpsc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use vux_math::det_f64::{exp_f64, sin_cos_f64, sqrt_f64};
use vux_math::splat::{GaussianSplat2D, GaussianSplat3D, SplatRenderMode};
use vux_math::{
    Camera3D, LinearRgba, MotionProfile, OKLCH_CYLINDER_C0, OklchColor, Sha256Hasher, Srgb8, Vec3,
    VuxError, linear_to_srgb_channel, oklch_cylinder_chroma_env, oklch_to_linear_srgb_clamped,
    require_finite, srgb_to_linear_channel, srgb8_to_linear_srgb, tan_f64,
};

use crate::io::ClockPort;
use crate::layout::ComputedLayout;
use crate::renderer::CompositorLayersFrame;
use crate::scene::{SplatCamera, SplatSourceRef, UiNodeKind, UiTree};

/// Bit 31 of `GpuSplatPacked::cluster_flags`: indicates a `GaussianSplat2D` entry.
const SPLAT_FLAG_IS_2D: u32 = 1u32 << 31;
/// Bit 30 of `GpuSplatPacked::cluster_flags`: selected for `DIR-05` wireframe ring.
const SPLAT_FLAG_WIREFRAME: u32 = 1u32 << 30;
/// Mask for `cluster_id` bits `0..30`.
const SPLAT_CLUSTER_MASK: u32 = 0x3FFF_FFFFu32;

/// Packed 64-byte GPU Gaussian splat record uploaded to `wgpu` storage buffers (`<= 64 B/splat`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuSplatPacked {
    /// For 3D splats: camera-relative position `mu - eye` (`det_f64` rebased before `f32`).
    /// For 2D splats: `[center_px.x, center_px.y, depth_view]`.
    pub pos_rel: [f32; 3],
    pub opacity: f32,
    /// For 3D splats: `[scale.x, scale.y, scale.z]`.
    /// For 2D splats: `[cxx, cxy, cyy]` inverse 2x2 covariance upper triangle.
    pub scale_or_inv_cov: [f32; 3],
    /// Bits `0..30`: `cluster_id`; bit `30`: wireframe flag; bit `31`: `1` if `GaussianSplat2D`.
    pub cluster_flags: u32,
    /// For 3D splats: unit quaternion `[w, x, y, z]`.
    /// For 2D splats: `[radius_3sigma_px, 0.0, 0.0, 0.0]`.
    pub rot_quat: [f32; 4],
    /// Resolved linear sRGB + alpha (`[r, g, b, a]`).
    pub linear_rgba: [f32; 4],
}

impl GpuSplatPacked {
    /// Serializes this 64-byte struct into little-endian bytes without `unsafe`.
    pub fn write_le_bytes(&self, out: &mut Vec<u8>) {
        for &v in &self.pos_rel {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&self.opacity.to_le_bytes());
        for &v in &self.scale_or_inv_cov {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&self.cluster_flags.to_le_bytes());
        for &v in &self.rot_quat {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for &v in &self.linear_rgba {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
}

/// Active `wgpu` adapter telemetry returned alongside offscreen render results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WgpuAdapterInfo {
    pub name: String,
    pub backend: String,
    pub device_type: String,
}

impl WgpuAdapterInfo {
    fn from_adapter(adapter: &wgpu::Adapter) -> Self {
        let info = adapter.get_info();
        Self {
            name: info.name,
            backend: format!("{:?}", info.backend),
            device_type: format!("{:?}", info.device_type),
        }
    }
}

/// Input specification for headless offscreen `wgpu 30` Gaussian splat rendering.
#[derive(Debug, Clone, Copy)]
pub struct WgpuSplatRenderInput<'a> {
    pub splats_3d: &'a [GaussianSplat3D],
    pub splats_2d: &'a [GaussianSplat2D],
    pub sh_coeffs: &'a [f64],
    pub mode: SplatRenderMode,
    pub camera: SplatCamera,
    pub width: u32,
    pub height: u32,
    pub background: LinearRgba,
    pub wireframe: bool,
    pub wireframe_k_sigma: f64,
    pub wireframe_budget: u32,
    pub iso_contours: &'a [f64],
    pub slice_plane: Option<[f32; 4]>,
    pub max_splats: u32,
}

impl<'a> WgpuSplatRenderInput<'a> {
    /// Constructs a canonical `WgpuSplatRenderInput` with defaults matching Tier 0 `SplatRenderInput`.
    pub fn new(
        splats_3d: &'a [GaussianSplat3D],
        splats_2d: &'a [GaussianSplat2D],
        mode: SplatRenderMode,
        camera: SplatCamera,
        width: u32,
        height: u32,
        background: LinearRgba,
    ) -> Self {
        Self {
            splats_3d,
            splats_2d,
            sh_coeffs: &[],
            mode,
            camera,
            width,
            height,
            background,
            wireframe: false,
            wireframe_k_sigma: 2.0,
            wireframe_budget: 2_048,
            iso_contours: &[],
            slice_plane: None,
            max_splats: 1_048_576,
        }
    }
}

/// Number of 8-bit LSD passes executed by the `O(N)` GPU radix sorter (32-bit key -> 4 passes).
pub const GPU_RADIX_SORT_PASSES: u32 = 4;
/// Fixed compute dispatches for the `O(N)` 4-pass GPU radix sort (`4 passes x 4 kernels = 16`, independent of `N`).
pub const GPU_RADIX_SORT_DISPATCHES: u32 = 16;

/// Returns the deterministic GPU sort compute dispatch count for `splat_count` entries.
#[inline]
pub const fn gpu_sort_dispatch_count(splat_count: u32) -> u32 {
    if splat_count <= 1 {
        0
    } else {
        GPU_RADIX_SORT_DISPATCHES
    }
}

/// Output produced by [`render_splats_wgpu_offscreen`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WgpuSplatRenderOutput {
    pub width: u32,
    pub height: u32,
    /// Straight-alpha sRGB RGBA8 framebuffer (`width * height * 4` bytes).
    pub rgba8: Vec<u8>,
    pub splats_submitted: u32,
    /// Structurally `0` (`depth_stencil: None` across all passes).
    pub z_buffer_bytes: usize,
    pub adapter: WgpuAdapterInfo,
}

/// Output produced by [`render_compositor_wgpu_offscreen`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WgpuCompositorOutput {
    pub width: u32,
    pub height: u32,
    /// Straight-alpha sRGB RGBA8 framebuffer (`width * height * 4` bytes).
    pub rgba8: Vec<u8>,
    /// Structurally `0` (`depth_stencil_attachment: None` on every pass).
    pub z_buffer_bytes: usize,
    pub passes_executed: Vec<&'static str>,
    pub adapter: WgpuAdapterInfo,
}

/// Cached resolved splat asset cloud (`.ply`, `.spz`, `.glb`, `.vuxs`).
#[derive(Debug, Clone, Default)]
pub struct SplatAssetCache {
    entries: BTreeMap<String, vux_splat::SplatCloud>,
}

impl SplatAssetCache {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, uri: impl Into<String>, cloud: vux_splat::SplatCloud) {
        self.entries.insert(uri.into(), cloud);
    }

    pub fn get(&self, uri: &str) -> Option<&vux_splat::SplatCloud> {
        self.entries.get(uri)
    }

    /// Attempts to resolve and decode a local file URI (`.ply`, `.spz`, `.glb`, `.vuxs`).
    pub fn load_or_get(&mut self, uri: &str) -> Result<&vux_splat::SplatCloud, String> {
        if !self.entries.contains_key(uri) {
            let path_str = uri.strip_prefix("file://").unwrap_or(uri);
            let bytes = std::fs::read(path_str)
                .map_err(|e| format!("failed to read splat asset '{uri}': {e}"))?;
            let budget = vux_bsp::DecodeBudget::default();
            let lower = path_str.to_ascii_lowercase();
            let cloud = if lower.ends_with(".ply") {
                vux_splat::parse_ply(&bytes, budget).map_err(|e| format!("ply decode: {e}"))?
            } else if lower.ends_with(".spz") {
                vux_splat::parse_spz(&bytes, budget).map_err(|e| format!("spz decode: {e}"))?
            } else if lower.ends_with(".glb") || lower.ends_with(".gltf") {
                vux_splat::parse_glb_khr_gaussian_splatting(&bytes, budget)
                    .map_err(|e| format!("glb decode: {e}"))?
            } else if lower.ends_with(".vuxs") {
                let view =
                    vux_bsp::VuxsView::parse(&bytes).map_err(|e| format!("vuxs parse: {e}"))?;
                let splats = view
                    .decode_all(&budget)
                    .map_err(|e| format!("vuxs decode_all: {e}"))?;
                vux_splat::SplatCloud::new(splats, Vec::new(), 0, vux_splat::CoordSystem::Rub)
                    .map_err(|e| format!("vuxs cloud build: {e:?}"))?
            } else {
                return Err(format!("unsupported splat asset extension for '{uri}'"));
            };
            self.entries.insert(uri.to_string(), cloud);
        }
        Ok(self.entries.get(uri).expect("inserted"))
    }
}

/// WGSL Compute Shader: frustum cull + EWA 3D-to-2D projection (`-Z` forward) + UI-plane half-space split.
pub(crate) const CULL_PROJECT_WGSL: &str = r#"
struct SplatUniforms {
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_forward: vec4<f32>,
    cam_proj: vec4<f32>,      // (half_w, half_h, ortho_w, ortho_h)
    cam_meta: vec4<f32>,      // (z_near, z_far, orthographic_flag, mode_u32_as_f32)
    viewport: vec4<f32>,      // (width, height, wireframe_enabled, wireframe_k_sigma)
    viewport_origin: vec4<f32>, // (rx, ry, 0, 0) in physical framebuffer pixels
    slice_plane: vec4<f32>,   // (nx, ny, nz, d_rel)
    background_lin: vec4<f32>,// (r, g, b, a) linear
    counts: vec4<u32>,        // (splat_count, padded_count, mode_u32, iso_count)
    iso_contours: vec4<f32>,  // up to 4 iso contour thresholds
};

struct GpuSplatPacked {
    pos_rel: vec3<f32>,
    opacity: f32,
    scale_or_inv_cov: vec3<f32>,
    cluster_flags: u32,
    rot_quat: vec4<f32>,
    linear_rgba: vec4<f32>,
};

struct ProjectedGpuSplat {
    center_px: vec2<f32>,
    half_extents: vec2<f32>,
    inv_cov_px: vec3<f32>,
    depth_view: f32,
    linear_rgba: vec4<f32>,
    opacity: f32,
    side: u32,
    visible: u32,
    wire_flag: u32,
    pos_rel: vec3<f32>,
    scale_u: f32,
    tangent_u: vec3<f32>,
    scale_v: f32,
    tangent_v: vec3<f32>,
    pad0: f32,
};

struct SortEntry {
    key: u32,
    orig_idx: u32,
};

@group(0) @binding(0) var<uniform> u: SplatUniforms;
@group(0) @binding(1) var<storage, read> input_splats: array<GpuSplatPacked>;
@group(0) @binding(2) var<storage, read_write> proj_splats: array<ProjectedGpuSplat>;
@group(0) @binding(3) var<storage, read_write> sort_entries: array<SortEntry>;

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    let total = u.counts.x;
    let padded = u.counts.y;
    if (idx >= padded) {
        return;
    }

    if (idx >= total) {
        sort_entries[idx] = SortEntry(0xFFFFFFFFu, idx);
        return;
    }

    let s = input_splats[idx];
    let is_2d = (s.cluster_flags & 0x80000000u) != 0u;
    let wire_flag = select(0u, 1u, (s.cluster_flags & 0x40000000u) != 0u);

    var out: ProjectedGpuSplat;
    out.linear_rgba = s.linear_rgba;
    out.opacity = s.opacity;
    out.wire_flag = wire_flag;
    out.visible = 0u;
    out.side = 0u;
    out.pos_rel = s.pos_rel;
    out.scale_u = 1.0;
    out.scale_v = 1.0;
    out.tangent_u = vec3<f32>(1.0, 0.0, 0.0);
    out.tangent_v = vec3<f32>(0.0, 1.0, 0.0);
    out.pad0 = 0.0;

    let has_plane = dot(u.slice_plane.xyz, u.slice_plane.xyz) > 1e-12;

    if (is_2d) {
        out.center_px = s.pos_rel.xy;
        out.depth_view = max(s.pos_rel.z, u.cam_meta.x);
        out.inv_cov_px = s.scale_or_inv_cov;
        let cxx = s.scale_or_inv_cov.x;
        let cxy = s.scale_or_inv_cov.y;
        let cyy = s.scale_or_inv_cov.z;
        let det = max(cxx * cyy - cxy * cxy, 1e-24);
        let k_max = max(3.0, select(3.0, u.viewport.w + 0.5, u.viewport.z > 0.5 && wire_flag == 1u));
        let hx = k_max * sqrt(max(cyy / det, 0.0)) + 1.5;
        let hy = k_max * sqrt(max(cxx / det, 0.0)) + 1.5;
        out.half_extents = vec2<f32>(hx, hy);
        out.side = 0u;
        out.visible = 1u;
    } else {
        let p_rel = s.pos_rel;
        let tx = dot(p_rel, u.cam_right.xyz);
        let ty = dot(p_rel, u.cam_up.xyz);
        let z_d = dot(p_rel, u.cam_forward.xyz);

        if (u.cam_meta.z < 0.5 && z_d < u.cam_meta.x) {
            proj_splats[idx] = out;
            sort_entries[idx] = SortEntry(0xFFFFFFFFu, idx);
            return;
        }

        // UI-plane half-space split: side = select(0u, 1u, dot(n_p, mu_rel) - d_p >= 0.0)
        out.side = select(0u, 1u, has_plane && (dot(u.slice_plane.xyz, p_rel) - u.slice_plane.w >= 0.0));

        // Quaternion [w, x, y, z] -> orthonormal basis columns (r0, r1, r2)
        let qn = max(length(s.rot_quat), 1e-12);
        let q = s.rot_quat / qn;
        let w = q.x;
        let x = q.y;
        let y = q.z;
        let z = q.w;
        let xx = x * x;
        let yy = y * y;
        let zz = z * z;
        let xy = x * y;
        let xz = x * z;
        let yz = y * z;
        let wx = w * x;
        let wy = w * y;
        let wz = w * z;

        let r0 = vec3<f32>(1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy));
        let r1 = vec3<f32>(2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx));
        let r2 = vec3<f32>(2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy));

        out.tangent_u = r0;
        out.tangent_v = r1;
        out.scale_u = s.scale_or_inv_cov.x;
        out.scale_v = s.scale_or_inv_cov.y;

        // PlanarDisk2D (mode == 4) uses minimal Z envelope thickness for tight EWA bounding quad
        let is_planar_disk = (u.counts.z == 4u);
        let sz = select(s.scale_or_inv_cov.z, 1e-4, is_planar_disk);
        let m0 = r0 * s.scale_or_inv_cov.x;
        let m1 = r1 * s.scale_or_inv_cov.y;
        let m2 = r2 * sz;

        var ndc_c: vec2<f32>;
        var t_row0: vec3<f32>;
        var t_row1: vec3<f32>;
        if (u.cam_meta.z > 0.5) {
            let fx = (0.5 * u.viewport.x) / u.cam_proj.z;
            let fy = (0.5 * u.viewport.y) / u.cam_proj.w;
            ndc_c = vec2<f32>(tx / u.cam_proj.z, ty / u.cam_proj.w);
            t_row0 = fx * u.cam_right.xyz;
            t_row1 = -fy * u.cam_up.xyz;
        } else {
            let fx = (0.5 * u.viewport.x) / u.cam_proj.x;
            let fy = (0.5 * u.viewport.y) / u.cam_proj.y;
            let lim_x = 1.3 * u.cam_proj.x;
            let lim_y = 1.3 * u.cam_proj.y;
            let tx_c = z_d * clamp(tx / z_d, -lim_x, lim_x);
            let ty_c = z_d * clamp(ty / z_d, -lim_y, lim_y);
            let inv_z = 1.0 / z_d;
            let inv_z2 = inv_z * inv_z;
            ndc_c = vec2<f32>(tx / (z_d * u.cam_proj.x), ty / (z_d * u.cam_proj.y));
            t_row0 = (fx * inv_z) * u.cam_right.xyz - (fx * tx_c * inv_z2) * u.cam_forward.xyz;
            t_row1 = (-fy * inv_z) * u.cam_up.xyz + (fy * ty_c * inv_z2) * u.cam_forward.xyz;
        }

        out.center_px = vec2<f32>(
            (ndc_c.x + 1.0) * 0.5 * u.viewport.x,
            (1.0 - ndc_c.y) * 0.5 * u.viewport.y
        );
        out.depth_view = z_d;

        // Sigma_2D = T * (m0*m0^T + m1*m1^T + m2*m2^T) * T^T + 0.3 * I_2
        let p00 = dot(t_row0, m0);
        let p01 = dot(t_row0, m1);
        let p02 = dot(t_row0, m2);
        let p10 = dot(t_row1, m0);
        let p11 = dot(t_row1, m1);
        let p12 = dot(t_row1, m2);

        let a = p00 * p00 + p01 * p01 + p02 * p02 + 0.3;
        let b = p00 * p10 + p01 * p11 + p02 * p12;
        let c = p10 * p10 + p11 * p11 + p12 * p12 + 0.3;

        let det = max(a * c - b * b, 1e-12);
        let inv_det = 1.0 / det;
        let cxx = c * inv_det;
        let cxy = -b * inv_det;
        let cyy = a * inv_det;
        out.inv_cov_px = vec3<f32>(cxx, cxy, cyy);

        let base_k = select(3.0, 3.25, is_planar_disk);
        let k_max = max(base_k, select(base_k, u.viewport.w + 0.5, u.viewport.z > 0.5 && wire_flag == 1u));
        let hx = k_max * sqrt(max(a, 0.0)) + select(1.5, 2.5, is_planar_disk);
        let hy = k_max * sqrt(max(c, 0.0)) + select(1.5, 2.5, is_planar_disk);
        out.half_extents = vec2<f32>(hx, hy);

        if (out.center_px.x + hx < 0.0 || out.center_px.x - hx > u.viewport.x ||
            out.center_px.y + hy < 0.0 || out.center_px.y - hy > u.viewport.y) {
            proj_splats[idx] = out;
            sort_entries[idx] = SortEntry(0xFFFFFFFFu, idx);
            return;
        }
        out.visible = 1u;
    }

    proj_splats[idx] = out;

    // Sort key: for OIT/Radiance3D/PlanarDisk2D sort Back-to-Front (largest depth_view first);
    // for DataFieldAdditive / Image2D keep canonical index order.
    let mode = u.counts.z;
    var key: u32 = idx;
    if (mode == 1u || mode == 2u || mode == 4u) {
        let d_bits = bitcast<u32>(max(out.depth_view, 0.0));
        key = (~d_bits) & 0x7FFFFFFFu;
    }
    sort_entries[idx] = SortEntry(key, idx);
}
"#;

/// WGSL Compute Shader: deterministic `O(N)` 4-pass 8-bit LSD stable GPU Radix Sort over `SortEntry`.
///
/// Executes a constant `16` compute dispatches (`4 passes x 4 kernels`) for any splat count `N`
/// (up to `1,048,576+` splats with zero power-of-two padding), preserving exact ascending
/// `orig_idx` tie-breaking stability on duplicate keys.
pub(crate) const RADIX_SORT_WGSL: &str = r#"
struct SortEntry {
    key: u32,
    orig_idx: u32,
};

struct RadixPassUniform {
    count: u32,
    num_blocks: u32,
    shift: u32,
    pad0: u32,
};

@group(0) @binding(0) var<storage, read> src_entries: array<SortEntry>;
@group(0) @binding(1) var<storage, read_write> dst_entries: array<SortEntry>;
@group(0) @binding(2) var<storage, read_write> block_hist: array<u32>;
@group(0) @binding(3) var<storage, read_write> digit_totals: array<u32>;
@group(1) @binding(0) var<uniform> params: RadixPassUniform;

var<workgroup> local_hist: array<atomic<u32>, 256>;
var<workgroup> s_scan: array<u32, 256>;
var<workgroup> s_digits: array<u32, 256>;

@compute @workgroup_size(256, 1, 1)
fn radix_histogram(
    @builtin(workgroup_id) wid: vec3<u32>,
    @builtin(local_invocation_index) lid: u32,
) {
    let b = wid.x;
    let i = b * 256u + lid;
    atomicStore(&local_hist[lid], 0u);
    workgroupBarrier();

    if (i < params.count) {
        let digit = (src_entries[i].key >> params.shift) & 0xFFu;
        atomicAdd(&local_hist[digit], 1u);
    }
    workgroupBarrier();

    block_hist[lid * params.num_blocks + b] = atomicLoad(&local_hist[lid]);
}

@compute @workgroup_size(256, 1, 1)
fn radix_scan_digits(
    @builtin(workgroup_id) wid: vec3<u32>,
    @builtin(local_invocation_index) lid: u32,
) {
    let d = wid.x;
    let base = d * params.num_blocks;
    var carry: u32 = 0u;
    var chunk: u32 = 0u;

    loop {
        if (chunk >= params.num_blocks) {
            break;
        }
        let b = chunk + lid;
        var val: u32 = 0u;
        if (b < params.num_blocks) {
            val = block_hist[base + b];
        }
        s_scan[lid] = val;
        workgroupBarrier();

        var off: u32 = 1u;
        for (var step: u32 = 0u; step < 8u; step = step + 1u) {
            var add_v: u32 = 0u;
            if (lid >= off) {
                add_v = s_scan[lid - off];
            }
            workgroupBarrier();
            s_scan[lid] = s_scan[lid] + add_v;
            workgroupBarrier();
            off = off << 1u;
        }

        if (b < params.num_blocks) {
            block_hist[base + b] = carry + (s_scan[lid] - val);
        }
        carry = carry + s_scan[255u];
        workgroupBarrier();
        chunk = chunk + 256u;
    }

    if (lid == 0u) {
        digit_totals[d] = carry;
    }
}

@compute @workgroup_size(256, 1, 1)
fn radix_scan_totals(@builtin(local_invocation_index) lid: u32) {
    let val = digit_totals[lid];
    s_scan[lid] = val;
    workgroupBarrier();

    var off: u32 = 1u;
    for (var step: u32 = 0u; step < 8u; step = step + 1u) {
        var add_v: u32 = 0u;
        if (lid >= off) {
            add_v = s_scan[lid - off];
        }
        workgroupBarrier();
        s_scan[lid] = s_scan[lid] + add_v;
        workgroupBarrier();
        off = off << 1u;
    }

    digit_totals[lid] = s_scan[lid] - val;
}

@compute @workgroup_size(256, 1, 1)
fn radix_scatter(
    @builtin(workgroup_id) wid: vec3<u32>,
    @builtin(local_invocation_index) lid: u32,
) {
    let b = wid.x;
    let i = b * 256u + lid;
    var entry = SortEntry(0xFFFFFFFFu, 0u);
    var digit: u32 = 256u;

    if (i < params.count) {
        entry = src_entries[i];
        digit = (entry.key >> params.shift) & 0xFFu;
    }
    s_digits[lid] = digit;
    workgroupBarrier();

    if (i < params.count) {
        var local_rank: u32 = 0u;
        for (var k: u32 = 0u; k < lid; k = k + 1u) {
            if (s_digits[k] == digit) {
                local_rank = local_rank + 1u;
            }
        }
        let dst = digit_totals[digit] + block_hist[digit * params.num_blocks + b] + local_rank;
        dst_entries[dst] = entry;
    }
}
"#;

/// WGSL Render Shader: Instanced EWA / PlanarDisk2D / Additive / Image2D Splat Rasterization (`0 B` Z-buffer).
pub(crate) const SPLAT_RASTER_WGSL: &str = r#"
struct SplatUniforms {
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_forward: vec4<f32>,
    cam_proj: vec4<f32>,
    cam_meta: vec4<f32>,
    viewport: vec4<f32>,
    viewport_origin: vec4<f32>,
    slice_plane: vec4<f32>,
    background_lin: vec4<f32>,
    counts: vec4<u32>,        // (splat_count, padded_count, mode_u32, iso_count)
    iso_contours: vec4<f32>,
};

struct PassFilterUniform {
    side_filter: u32, // 0u = BackPass, 1u = FrontPass, 2u = All sides
    pad0: u32,
    pad1: u32,
    pad2: u32,
};

struct ProjectedGpuSplat {
    center_px: vec2<f32>,
    half_extents: vec2<f32>,
    inv_cov_px: vec3<f32>,
    depth_view: f32,
    linear_rgba: vec4<f32>,
    opacity: f32,
    side: u32,
    visible: u32,
    wire_flag: u32,
    pos_rel: vec3<f32>,
    scale_u: f32,
    tangent_u: vec3<f32>,
    scale_v: f32,
    tangent_v: vec3<f32>,
    pad0: f32,
};

struct SortEntry {
    key: u32,
    orig_idx: u32,
};

@group(0) @binding(0) var<uniform> u: SplatUniforms;
@group(0) @binding(1) var<storage, read> proj_splats: array<ProjectedGpuSplat>;
@group(0) @binding(2) var<storage, read> sort_entries: array<SortEntry>;
@group(1) @binding(0) var<uniform> pass_filter: PassFilterUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) proj_idx: u32,
    @location(1) @interpolate(flat) center_px: vec2<f32>,
    @location(2) @interpolate(flat) inv_cov_px: vec3<f32>,
    @location(3) @interpolate(flat) linear_rgba: vec4<f32>,
    @location(4) @interpolate(flat) opacity: f32,
    @location(5) @interpolate(flat) wire_flag: u32,
    @location(6) delta_px: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, @builtin(instance_index) iid: u32) -> VsOut {
    var out: VsOut;
    out.pos = vec4<f32>(-2.0, -2.0, 0.0, 1.0);
    out.proj_idx = 0u;
    out.center_px = vec2<f32>(0.0);
    out.inv_cov_px = vec3<f32>(1.0, 0.0, 1.0);
    out.linear_rgba = vec4<f32>(0.0);
    out.opacity = 0.0;
    out.wire_flag = 0u;
    out.delta_px = vec2<f32>(0.0);

    if (iid >= u.counts.x) {
        return out;
    }
    let entry = sort_entries[iid];
    if (entry.orig_idx >= u.counts.x) {
        return out;
    }
    let p = proj_splats[entry.orig_idx];
    if (p.visible == 0u) {
        return out;
    }
    if (pass_filter.side_filter < 2u && p.side != pass_filter.side_filter) {
        return out;
    }

    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>( 1.0, -1.0), vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>( 1.0,  1.0), vec2<f32>(-1.0,  1.0)
    );
    let corner = corners[vid % 6u];
    let delta = corner * p.half_extents;
    let px_pos = p.center_px + delta;
    let ndc = vec2<f32>(
        (px_pos.x / u.viewport.x) * 2.0 - 1.0,
        1.0 - (px_pos.y / u.viewport.y) * 2.0
    );

    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.proj_idx = entry.orig_idx;
    out.center_px = p.center_px;
    out.inv_cov_px = p.inv_cov_px;
    out.linear_rgba = p.linear_rgba;
    out.opacity = p.opacity;
    out.wire_flag = p.wire_flag;
    out.delta_px = delta;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let local_pos = in.pos.xy - u.viewport_origin.xy;
    let d = local_pos - in.center_px;
    let cxx = in.inv_cov_px.x;
    let cxy = in.inv_cov_px.y;
    let cyy = in.inv_cov_px.z;
    let q_ewa = 0.5 * (cxx * d.x * d.x + 2.0 * cxy * d.x * d.y + cyy * d.y * d.y);

    // Hoist fwidth strictly before any discard/branch (`DEF-RT-03`)
    let fw_q = max(fwidth(q_ewa), 1e-4);

    let mode = u.counts.z;
    let wire_active = (u.viewport.z > 0.5) && (in.wire_flag == 1u);

    if (mode == 0u) {
        // DataFieldAdditive: accumulate (density, grad_x, grad_y, 0.0)
        if (q_ewa > 4.5) {
            discard;
        }
        let g = in.opacity * exp(-max(q_ewa, 0.0));
        let gx = -g * (cxx * d.x + cxy * d.y);
        let gy = -g * (cxy * d.x + cyy * d.y);
        return vec4<f32>(g, gx, gy, 0.0);
    }

    if (mode == 3u) {
        // Image2D: accumulate (g * rgb, g)
        if (q_ewa > 4.5) {
            discard;
        }
        let eff_a = clamp(in.opacity * in.linear_rgba.a, 0.0, 1.0);
        let g = eff_a * exp(-max(q_ewa, 0.0));
        return vec4<f32>(in.linear_rgba.rgb * g, g);
    }

    var w_g = 0.0;
    if (mode == 4u) {
        // PlanarDisk2D (Huang et al., 2024): exact ray-plane intersection in camera-relative space
        let p = proj_splats[in.proj_idx];
        let ndc_x = 2.0 * (local_pos.x / u.viewport.x) - 1.0;
        let ndc_y = 1.0 - 2.0 * (local_pos.y / u.viewport.y);
        var ro: vec3<f32>;
        var rd: vec3<f32>;
        if (u.cam_meta.z > 0.5) {
            ro = u.cam_right.xyz * (ndc_x * u.cam_proj.z) + u.cam_up.xyz * (ndc_y * u.cam_proj.w);
            rd = u.cam_forward.xyz;
        } else {
            ro = vec3<f32>(0.0);
            rd = normalize(
                u.cam_right.xyz * (ndc_x * u.cam_proj.x)
                + u.cam_up.xyz * (ndc_y * u.cam_proj.y)
                + u.cam_forward.xyz
            );
        }
        let normal = cross(p.tangent_u, p.tangent_v);
        let denom = dot(rd, normal);
        let delta = ro - p.pos_rel;
        if (abs(denom) > 1e-12) {
            let t_hit = dot(-delta, normal) / denom;
            if (t_hit > 0.0) {
                // Plücker ray-plane intersection avoids large `t_hit * rd - p_rel` f32 cancellation
                let lu = (dot(cross(rd, delta), p.tangent_v) / denom) / max(p.scale_u, 1e-6);
                let lv = (dot(cross(delta, rd), p.tangent_u) / denom) / max(p.scale_v, 1e-6);
                let q_disk = 0.5 * (lu * lu + lv * lv) / (1.0 + 0.09);
                if (q_disk <= 4.5) {
                    let eff_a = clamp(p.opacity * p.linear_rgba.a, 0.0, 1.0);
                    w_g = eff_a * exp(-max(q_disk, 0.0));
                }
            }
        }
    } else {
        // DataFieldOit (1u) or Radiance3D (2u)
        if (q_ewa <= 4.5) {
            let eff_a = clamp(in.opacity * in.linear_rgba.a, 0.0, 1.0);
            w_g = eff_a * exp(-max(q_ewa, 0.0));
        }
    }

    var rgb = in.linear_rgba.rgb;
    if (wire_active) {
        let target_q = 0.5 * u.viewport.w * u.viewport.w;
        let ring = 1.0 - smoothstep(0.0, fw_q * 1.5, abs(q_ewa - target_q));
        if (ring > 1e-4) {
            let wire_col = vec3<f32>(0.95, 0.97, 1.0);
            let ring_a = ring * 0.9;
            rgb = mix(rgb, wire_col, ring_a);
            w_g = max(w_g, ring_a);
        }
    }

    if (w_g <= 1e-6) {
        discard;
    }
    return vec4<f32>(rgb * w_g, w_g);
}
"#;

/// WGSL Resolve / Compositor Blit Shaders:
/// - `fs_resolve_additive`: resolves `DataFieldAdditive` or `Image2D` accumulation buffer into premultiplied linear `comp_tex`.
/// - `fs_composite_ui`: premultiplies straight/sRGB UI layer and composites onto `comp_tex`.
/// - `fs_present_rgba8`: unpremultiplies `comp_tex` and applies exact IEC 61966-2-1 linear->sRGB into `Rgba8Unorm`.
/// - `fs_present_surface_srgb`: unpremultiplies `comp_tex` directly for `*Srgb` swapchains.
/// - `fs_present_surface_linear`: unpremultiplies `comp_tex` and encodes sRGB for non-sRGB swapchains.
pub(crate) const COMPOSITOR_RESOLVE_WGSL: &str = r#"
struct SplatUniforms {
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_forward: vec4<f32>,
    cam_proj: vec4<f32>,
    cam_meta: vec4<f32>,
    viewport: vec4<f32>,
    viewport_origin: vec4<f32>,
    slice_plane: vec4<f32>,
    background_lin: vec4<f32>,
    counts: vec4<u32>,
    iso_contours: vec4<f32>,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    var uv = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 2.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(2.0, 0.0),
    );
    var out: VsOut;
    out.pos = vec4<f32>(pos[vid], 0.0, 1.0);
    out.uv = uv[vid];
    return out;
}

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_samp: sampler;
@group(0) @binding(2) var<uniform> u: SplatUniforms;

fn alg_bij(x: f32) -> f32 {
    return 0.5 * (1.0 + x / (1.0 + abs(x)));
}

fn oklch_data_cylinder_linear(u_l: f32, u_c: f32, u_h: f32) -> vec3<f32> {
    let pl = alg_bij(u_l);
    let pc = alg_bij(u_c);
    let ph = alg_bij(u_h);
    let l_ok = 0.35 + 0.45 * pl;
    let c_env = 0.08 * sin(3.141592653589793 * (l_ok - 0.15) / 0.80);
    let c_ok = c_env * pc;
    let h_ok = 6.283185307179586 * ph;
    let a_ok = c_ok * cos(h_ok);
    let b_ok = c_ok * sin(h_ok);

    let lp = l_ok + 0.3963377774 * a_ok + 0.2158037573 * b_ok;
    let mp = l_ok - 0.1055613458 * a_ok - 0.0638541728 * b_ok;
    let sp = l_ok - 0.0894841775 * a_ok - 1.2914855480 * b_ok;
    let l = lp * lp * lp;
    let m = mp * mp * mp;
    let s = sp * sp * sp;

    let r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
    let g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
    let b = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;
    return clamp(vec3<f32>(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_resolve_additive(in: VsOut) -> @location(0) vec4<f32> {
    let coords = vec2<i32>(in.pos.xy);
    let acc = textureLoad(src_tex, coords, 0);
    let mode = u.counts.z;
    if (mode == 3u) {
        // Image2D: acc = (sum_rgb, sum_w), already premultiplied by Gaussian weight `g`.
        // Output premultiplied foreground only (discard where empty) so `comp_view`
        // (`SplatBackPass` + `UiLayerPass` or cleared background) is strictly preserved.
        let sum_w = max(acc.a, 0.0);
        if (sum_w <= 1e-6) {
            discard;
        }
        let fg_a = clamp(sum_w, 0.0, 1.0);
        let fg_rgb = clamp(acc.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
        return vec4<f32>(fg_rgb, fg_a);
    }

    // DataFieldAdditive: acc = (d, gx, gy, 0.0). Output premultiplied foreground only
    // (discard where empty) so `PREMULTIPLIED_ALPHA_BLENDING` never overwrites `comp_view`.
    let d = max(acc.r, 0.0);
    var out_rgb = vec3<f32>(0.0);
    var out_a = 0.0;
    if (d > 1e-7) {
        let sat = 1.0 - exp(-d);
        let lin = oklch_data_cylinder_linear(2.4 * sat - 0.9, 0.6 * sat, 1.8 * (1.0 - exp(-0.65 * d)) - 0.9);
        let cov = clamp(sat, 0.0, 1.0);
        out_rgb = lin * cov;
        out_a = cov;
    }

    let gnorm = length(acc.gb);
    if (gnorm > 1e-6 && u.counts.w > 0u) {
        let contour_col = vec3<f32>(0.96, 0.97, 0.99);
        for (var i = 0u; i < min(u.counts.w, 4u); i = i + 1u) {
            let tau = u.iso_contours[i];
            if (tau > 0.0) {
                let dist_px = abs(d - tau) / gnorm;
                if (dist_px < 1.5) {
                    let aa = clamp(0.5 - (dist_px - 0.65), 0.0, 1.0);
                    if (aa > 0.0) {
                        let inv = 1.0 - aa;
                        out_rgb = contour_col * aa + out_rgb * inv;
                        out_a = clamp(aa + out_a * inv, 0.0, 1.0);
                    }
                }
            }
        }
    }
    if (out_a <= 1e-6) {
        discard;
    }
    return vec4<f32>(out_rgb, out_a);
}

@fragment
fn fs_composite_ui(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(src_tex, src_samp, in.uv);
    return vec4<f32>(c.rgb * c.a, c.a);
}

fn linear_to_srgb_ch(x: f32) -> f32 {
    let c = clamp(x, 0.0, 1.0);
    if (c <= 0.0031308) {
        return 12.92 * c;
    }
    return 1.055 * pow(c, 1.0 / 2.4) - 0.055;
}

@fragment
fn fs_present_rgba8(in: VsOut) -> @location(0) vec4<f32> {
    let coords = vec2<i32>(in.pos.xy);
    let premul = textureLoad(src_tex, coords, 0);
    let a = clamp(premul.a, 0.0, 1.0);
    var straight = vec3<f32>(0.0);
    if (a > 1e-6) {
        straight = clamp(premul.rgb / a, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return vec4<f32>(
        linear_to_srgb_ch(straight.r),
        linear_to_srgb_ch(straight.g),
        linear_to_srgb_ch(straight.b),
        a
    );
}

@fragment
fn fs_present_surface_srgb(in: VsOut) -> @location(0) vec4<f32> {
    let premul = textureSample(src_tex, src_samp, in.uv);
    let a = clamp(premul.a, 0.0, 1.0);
    var straight = vec3<f32>(0.0);
    if (a > 1e-6) {
        straight = clamp(premul.rgb / a, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return vec4<f32>(straight, a);
}

@fragment
fn fs_present_surface_linear(in: VsOut) -> @location(0) vec4<f32> {
    let premul = textureSample(src_tex, src_samp, in.uv);
    let a = clamp(premul.a, 0.0, 1.0);
    var straight = vec3<f32>(0.0);
    if (a > 1e-6) {
        straight = clamp(premul.rgb / a, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return vec4<f32>(
        linear_to_srgb_ch(straight.r),
        linear_to_srgb_ch(straight.g),
        linear_to_srgb_ch(straight.b),
        a
    );
}
"#;

/// Uniform block matching `SplatUniforms` in WGSL (`11 * 16 = 176` bytes).
#[derive(Debug, Clone, Copy)]
struct SplatUniformsData {
    cam_right: [f32; 4],
    cam_up: [f32; 4],
    cam_forward: [f32; 4],
    cam_proj: [f32; 4],
    cam_meta: [f32; 4],
    viewport: [f32; 4],
    viewport_origin: [f32; 4],
    slice_plane: [f32; 4],
    background_lin: [f32; 4],
    counts: [u32; 4],
    iso_contours: [f32; 4],
}

impl SplatUniformsData {
    fn to_bytes(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(176);
        for arr in [
            self.cam_right,
            self.cam_up,
            self.cam_forward,
            self.cam_proj,
            self.cam_meta,
            self.viewport,
            self.viewport_origin,
            self.slice_plane,
            self.background_lin,
        ] {
            for v in arr {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        for v in self.counts {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.iso_contours {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }
}

/// Reusable `wgpu 30` Gaussian Splat + 4-Pass UI Compositor engine (`0 B` hardware Z-buffer).
pub struct SplatGpuCompositor {
    comp_format: wgpu::TextureFormat,
    accum_format: wgpu::TextureFormat,
    cull_pipeline: wgpu::ComputePipeline,
    cull_bgl: wgpu::BindGroupLayout,
    radix_hist_pipeline: wgpu::ComputePipeline,
    radix_scan_digits_pipeline: wgpu::ComputePipeline,
    radix_scan_totals_pipeline: wgpu::ComputePipeline,
    radix_scatter_pipeline: wgpu::ComputePipeline,
    sort_data_bgl: wgpu::BindGroupLayout,
    sort_step_bgl: wgpu::BindGroupLayout,
    raster_oit_pipeline: wgpu::RenderPipeline,
    raster_add_pipeline: wgpu::RenderPipeline,
    raster_data_bgl: wgpu::BindGroupLayout,
    resolve_add_pipeline: wgpu::RenderPipeline,
    resolve_add_bgl: wgpu::BindGroupLayout,
    ui_comp_pipeline: wgpu::RenderPipeline,
    present_rgba8_pipeline: wgpu::RenderPipeline,
    present_surface_pipeline: Option<wgpu::RenderPipeline>,
    resolve_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    nearest_sampler: wgpu::Sampler,
    uniform_align: u32,
    pass_filter_bgl_groups: [wgpu::BindGroup; 3],
    comp_tex: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    accum_tex: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    resolve_tex: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    ui_normal_tex: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    ui_modal_tex: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
}

impl SplatGpuCompositor {
    /// Creates a headless offscreen `wgpu::Device` + `wgpu::Queue` + [`WgpuAdapterInfo`]
    /// (trying HW adapter first, then fallback) with strict `#![forbid(unsafe_code)]`.
    pub(crate) fn create_offscreen_device_and_queue(
    ) -> Result<(wgpu::Device, wgpu::Queue, WgpuAdapterInfo), String> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .or_else(|_| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
                ..Default::default()
            }))
        })
        .map_err(|e| format!("wgpu offscreen request_adapter failed: {e}"))?;
        let adapter_info = WgpuAdapterInfo::from_adapter(&adapter);
        let req_features = adapter.features() & wgpu::Features::FLOAT32_BLENDABLE;
        let adapter_limits = adapter.limits();
        let mut req_limits = wgpu::Limits::default().using_resolution(adapter_limits.clone());
        req_limits.max_storage_buffer_binding_size = adapter_limits
            .max_storage_buffer_binding_size
            .min(512 * 1024 * 1024);
        req_limits.max_buffer_size = adapter_limits.max_buffer_size.min(512 * 1024 * 1024);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("vux-splat-offscreen-device"),
            required_features: req_features,
            required_limits: req_limits,
            ..Default::default()
        }))
        .map_err(|e| format!("wgpu offscreen request_device failed: {e}"))?;
        Ok((device, queue, adapter_info))
    }

    /// Initializes a headless `wgpu::Device` + `Queue` (trying HW adapter first, then fallback)
    /// along with a ready `SplatGpuCompositor`.
    pub fn new_offscreen() -> Result<(wgpu::Device, wgpu::Queue, WgpuAdapterInfo, Self), String> {
        let (device, queue, adapter_info) = Self::create_offscreen_device_and_queue()?;
        let comp = Self::new_for_device(&device, None)?;
        Ok((device, queue, adapter_info, comp))
    }

    /// Creates all `wgpu 30` compute, sort, splat raster, and compositor pipelines (`depth_stencil: None`).
    pub fn new_for_device(
        device: &wgpu::Device,
        surface_format: Option<wgpu::TextureFormat>,
    ) -> Result<Self, String> {
        let comp_format = wgpu::TextureFormat::Rgba16Float;
        let accum_format = if device.features().contains(wgpu::Features::FLOAT32_BLENDABLE) {
            wgpu::TextureFormat::Rgba32Float
        } else {
            wgpu::TextureFormat::Rgba16Float
        };
        let uniform_align = device.limits().min_uniform_buffer_offset_alignment.max(256);

        let cull_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vux-splat-cull-shader"),
            source: wgpu::ShaderSource::Wgsl(CULL_PROJECT_WGSL.into()),
        });
        let sort_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vux-splat-radix-sort-shader"),
            source: wgpu::ShaderSource::Wgsl(RADIX_SORT_WGSL.into()),
        });
        let raster_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vux-splat-raster-shader"),
            source: wgpu::ShaderSource::Wgsl(SPLAT_RASTER_WGSL.into()),
        });
        let resolve_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vux-splat-resolve-shader"),
            source: wgpu::ShaderSource::Wgsl(COMPOSITOR_RESOLVE_WGSL.into()),
        });

        let cull_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-splat-cull-bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE, false),
                bgl_storage(1, wgpu::ShaderStages::COMPUTE, true),
                bgl_storage(2, wgpu::ShaderStages::COMPUTE, false),
                bgl_storage(3, wgpu::ShaderStages::COMPUTE, false),
            ],
        });
        let cull_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vux-splat-cull-pl"),
            bind_group_layouts: &[Some(&cull_bgl)],
            immediate_size: 0,
        });
        let cull_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("vux-splat-cull-pipeline"),
            layout: Some(&cull_pl),
            module: &cull_mod,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });

        let sort_data_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-splat-radix-data-bgl"),
            entries: &[
                bgl_storage(0, wgpu::ShaderStages::COMPUTE, true),
                bgl_storage(1, wgpu::ShaderStages::COMPUTE, false),
                bgl_storage(2, wgpu::ShaderStages::COMPUTE, false),
                bgl_storage(3, wgpu::ShaderStages::COMPUTE, false),
            ],
        });
        let sort_step_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-splat-radix-pass-bgl"),
            entries: &[bgl_uniform(0, wgpu::ShaderStages::COMPUTE, true)],
        });
        let sort_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vux-splat-radix-pl"),
            bind_group_layouts: &[Some(&sort_data_bgl), Some(&sort_step_bgl)],
            immediate_size: 0,
        });
        let make_radix_pipe = |label: &str, entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&sort_pl),
                module: &sort_mod,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let radix_hist_pipeline = make_radix_pipe("vux-splat-radix-hist", "radix_histogram");
        let radix_scan_digits_pipeline =
            make_radix_pipe("vux-splat-radix-scan-digits", "radix_scan_digits");
        let radix_scan_totals_pipeline =
            make_radix_pipe("vux-splat-radix-scan-totals", "radix_scan_totals");
        let radix_scatter_pipeline = make_radix_pipe("vux-splat-radix-scatter", "radix_scatter");

        let raster_data_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-splat-raster-data-bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT, false),
                bgl_storage(1, wgpu::ShaderStages::VERTEX_FRAGMENT, true),
                bgl_storage(2, wgpu::ShaderStages::VERTEX, true),
            ],
        });
        let raster_pass_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-splat-raster-pass-bgl"),
            entries: &[bgl_uniform(0, wgpu::ShaderStages::VERTEX, false)],
        });
        let raster_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vux-splat-raster-pl"),
            bind_group_layouts: &[Some(&raster_data_bgl), Some(&raster_pass_bgl)],
            immediate_size: 0,
        });

        let raster_oit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vux-splat-oit-pipeline"),
            layout: Some(&raster_pl),
            vertex: wgpu::VertexState {
                module: &raster_mod,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &raster_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: comp_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let raster_add_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vux-splat-add-pipeline"),
            layout: Some(&raster_pl),
            vertex: wgpu::VertexState {
                module: &raster_mod,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &raster_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: accum_format,
                    blend: Some(additive_blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let resolve_add_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-splat-resolve-add-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
                bgl_uniform(2, wgpu::ShaderStages::FRAGMENT, false),
            ],
        });
        let resolve_add_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vux-splat-resolve-add-pl"),
            bind_group_layouts: &[Some(&resolve_add_bgl)],
            immediate_size: 0,
        });

        let resolve_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-splat-resolve-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                bgl_uniform(2, wgpu::ShaderStages::FRAGMENT, false),
            ],
        });
        let resolve_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vux-splat-resolve-pl"),
            bind_group_layouts: &[Some(&resolve_bgl)],
            immediate_size: 0,
        });

        let make_fullscreen_pipe = |label, entry, target_fmt, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&resolve_pl),
                vertex: wgpu::VertexState {
                    module: &resolve_mod,
                    entry_point: Some("vs_fullscreen"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &resolve_mod,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_fmt,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };

        let resolve_add_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vux-splat-resolve-add"),
            layout: Some(&resolve_add_pl),
            vertex: wgpu::VertexState {
                module: &resolve_mod,
                entry_point: Some("vs_fullscreen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &resolve_mod,
                entry_point: Some("fs_resolve_additive"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: comp_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let ui_comp_pipeline = make_fullscreen_pipe(
            "vux-splat-ui-comp",
            "fs_composite_ui",
            comp_format,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
        );
        let present_rgba8_pipeline = make_fullscreen_pipe(
            "vux-splat-present-rgba8",
            "fs_present_rgba8",
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::BlendState::REPLACE,
        );
        let present_surface_pipeline = surface_format.map(|fmt| {
            let entry = if fmt.is_srgb() {
                "fs_present_surface_srgb"
            } else {
                "fs_present_surface_linear"
            };
            make_fullscreen_pipe("vux-splat-present-surface", entry, fmt, wgpu::BlendState::REPLACE)
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let nearest_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        // Pre-allocate pass filter buffer with 3 aligned slots: side=0 (Back), side=1 (Front), side=2 (All)
        let stride = uniform_align as usize;
        let mut pf_bytes = vec![0u8; stride * 3];
        for side in 0u32..3u32 {
            let base = (side as usize) * stride;
            pf_bytes[base..base + 4].copy_from_slice(&side.to_le_bytes());
        }
        let pass_filter_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vux-splat-pass-filters"),
            size: pf_bytes.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: true,
        });
        pass_filter_buf
            .slice(..)
            .get_mapped_range_mut()
            .map_err(|e| format!("pass_filter_buf map failed: {e:?}"))?
            .copy_from_slice(&pf_bytes);
        pass_filter_buf.unmap();

        let make_pf_bg = |label, offset| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &raster_pass_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &pass_filter_buf,
                        offset,
                        size: std::num::NonZeroU64::new(16),
                    }),
                }],
            })
        };
        let pass_filter_bgl_groups = [
            make_pf_bg("vux-pf-back", 0),
            make_pf_bg("vux-pf-front", stride as u64),
            make_pf_bg("vux-pf-all", (stride * 2) as u64),
        ];

        Ok(Self {
            comp_format,
            accum_format,
            cull_pipeline,
            cull_bgl,
            radix_hist_pipeline,
            radix_scan_digits_pipeline,
            radix_scan_totals_pipeline,
            radix_scatter_pipeline,
            sort_data_bgl,
            sort_step_bgl,
            raster_oit_pipeline,
            raster_add_pipeline,
            raster_data_bgl,
            resolve_add_pipeline,
            resolve_add_bgl,
            ui_comp_pipeline,
            present_rgba8_pipeline,
            present_surface_pipeline,
            resolve_bgl,
            sampler,
            nearest_sampler,
            uniform_align,
            pass_filter_bgl_groups,
            comp_tex: None,
            accum_tex: None,
            resolve_tex: None,
            ui_normal_tex: None,
            ui_modal_tex: None,
        })
    }

    fn ensure_tex(
        device: &wgpu::Device,
        slot: &mut Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
        label: &str,
        w: u32,
        h: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) {
        let recreate = match slot {
            Some((cw, ch, _, _)) => *cw != w || *ch != h,
            None => true,
        };
        if recreate {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            *slot = Some((w, h, tex, view));
        }
    }

    /// Executes the 4-pass `wgpu 30` compositor (`SplatBackPass -> UiLayerPass -> SplatFrontPass -> ModalScrimPass`)
    /// into the internal `comp_tex` (`Rgba16Float`), then optionally resolves to `resolve_tex` (`Rgba8Unorm`)
    /// or a swapchain `surface_view` (`depth_stencil_attachment: None` on every single pass!).
    #[allow(clippy::too_many_arguments)]
    pub fn render_compositor(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        tree: &UiTree,
        computed: &ComputedLayout,
        layers: &CompositorLayersFrame,
        asset_cache: &mut SplatAssetCache,
        surface_view: Option<&wgpu::TextureView>,
    ) -> Result<Vec<&'static str>, String> {
        let w = (layers.width as u32).max(1);
        let h = (layers.height as u32).max(1);

        Self::ensure_tex(
            device,
            &mut self.comp_tex,
            "vux-comp-hdr",
            w,
            h,
            self.comp_format,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        Self::ensure_tex(
            device,
            &mut self.accum_tex,
            "vux-comp-accum",
            w,
            h,
            self.accum_format,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        Self::ensure_tex(
            device,
            &mut self.ui_normal_tex,
            "vux-ui-normal-tex",
            w,
            h,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        Self::ensure_tex(
            device,
            &mut self.ui_modal_tex,
            "vux-ui-modal-tex",
            w,
            h,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        if surface_view.is_none() {
            Self::ensure_tex(
                device,
                &mut self.resolve_tex,
                "vux-comp-resolve-rgba8",
                w,
                h,
                wgpu::TextureFormat::Rgba8Unorm,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            );
        }

        let bg_lin = srgb8_to_linear_srgb(Srgb8::new(
            tree.background[0],
            tree.background[1],
            tree.background[2],
            tree.background[3],
        ));
        let bg_arr = [bg_lin.r, bg_lin.g, bg_lin.b, bg_lin.a];
        let bg_premul = wgpu::Color {
            r: bg_lin.r * bg_lin.a,
            g: bg_lin.g * bg_lin.a,
            b: bg_lin.b * bg_lin.a,
            a: bg_lin.a,
        };

        // Upload normal UI layer and modal UI layer textures
        {
            let ui_tex = &self.ui_normal_tex.as_ref().expect("ui normal tex").2;
            write_rgba8_texture(queue, ui_tex, &layers.normal_layer_rgba8, w, h);
        }
        if layers.has_open_modals {
            let modal_tex = &self.ui_modal_tex.as_ref().expect("ui modal tex").2;
            write_rgba8_texture(queue, modal_tex, &layers.modal_layer_rgba8, w, h);
        }

        // Prepare GPU splat jobs per active SplatViewport
        let mut prepared_vps = Vec::with_capacity(layers.splat_viewports.len());
        for sv in &layers.splat_viewports {
            let Some(node) = tree.get(sv.node_id) else {
                continue;
            };
            let UiNodeKind::SplatViewport {
                source,
                mode,
                camera,
                wireframe,
                wireframe_budget,
                max_splats,
                slice_plane,
                iso_contours,
                ..
            } = &node.kind
            else {
                continue;
            };

            let [rx, ry, rw, rh] = sv.physical_rect;
            if rw < 2 || rh < 2 {
                continue;
            }
            let resolved = resolve_source_splats(source, asset_cache)?;
            let job = self.prepare_viewport_job(
                device,
                resolved.splats_3d.as_slice(),
                resolved.splats_2d.as_slice(),
                resolved.sh_coeffs.as_slice(),
                *mode,
                camera,
                rw,
                rh,
                bg_lin_from_arr(bg_arr),
                *wireframe,
                2.0,
                *wireframe_budget,
                iso_contours,
                *slice_plane,
                *max_splats,
                [rx, ry, rw, rh],
            )?;
            prepared_vps.push(job);
        }

        let mut passes_executed = Vec::with_capacity(4);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("vux-4pass-compositor-enc"),
        });

        // Compute pass: project + GPU sort for every SplatViewport
        for job in &prepared_vps {
            job.encode_compute_sort(self, &mut encoder);
        }

        let comp_view = &self.comp_tex.as_ref().expect("comp_tex").3;
        let accum_view = &self.accum_tex.as_ref().expect("accum_tex").3;

        // Pass 1: SplatBackPass (clears comp_tex to linear premultiplied `tree.background`, draws side == 0 splats)
        passes_executed.push("SplatBackPass");
        if prepared_vps.is_empty() {
            let _rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("SplatBackPass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: comp_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(bg_premul),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
        } else {
            // Clear comp_tex first
            {
                let _rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("SplatBackPass_Clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: comp_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(bg_premul),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
            }
            for job in &prepared_vps {
                job.encode_draw_side(
                    self,
                    device,
                    &mut encoder,
                    comp_view,
                    accum_view,
                    0,
                    "SplatBackPass",
                );
            }
        }

        // Pass 2: UiLayerPass (normal_layer_rgba8 over SplatBackPass)
        passes_executed.push("UiLayerPass");
        {
            let ui_view = &self.ui_normal_tex.as_ref().expect("ui_normal_tex").3;
            let dummy_uniform = create_default_uniform_buf(device, w, h, bg_arr)?;
            let ui_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vux-ui-layer-bg"),
                layout: &self.resolve_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(ui_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: dummy_uniform.as_entire_binding(),
                    },
                ],
            });
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("UiLayerPass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: comp_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.ui_comp_pipeline);
            rpass.set_bind_group(0, &ui_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        // Pass 3: SplatFrontPass (side == 1 splats strictly in front of intersecting UI planes)
        passes_executed.push("SplatFrontPass");
        for job in &prepared_vps {
            if job.has_slice_plane {
                job.encode_draw_side(
                    self,
                    device,
                    &mut encoder,
                    comp_view,
                    accum_view,
                    1,
                    "SplatFrontPass",
                );
            }
        }

        // Pass 4: ModalScrimPass (open top-layer modals strictly LAST -> 0% bleed-through)
        passes_executed.push("ModalScrimPass");
        if layers.has_open_modals {
            let modal_view = &self.ui_modal_tex.as_ref().expect("ui_modal_tex").3;
            let dummy_uniform = create_default_uniform_buf(device, w, h, bg_arr)?;
            let modal_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vux-modal-layer-bg"),
                layout: &self.resolve_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(modal_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: dummy_uniform.as_entire_binding(),
                    },
                ],
            });
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ModalScrimPass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: comp_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.ui_comp_pipeline);
            rpass.set_bind_group(0, &modal_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        // Final Resolve -> Surface or Offscreen Rgba8Unorm
        let dummy_uniform = create_default_uniform_buf(device, w, h, bg_arr)?;
        let present_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vux-present-bg"),
            layout: &self.resolve_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(comp_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: dummy_uniform.as_entire_binding(),
                },
            ],
        });

        if let Some(sview) = surface_view {
            let pipe = self
                .present_surface_pipeline
                .as_ref()
                .ok_or_else(|| String::from("surface pipeline not initialized"))?;
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vux-present-surface-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: sview,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(pipe);
            rpass.set_bind_group(0, &present_bg, &[]);
            rpass.draw(0..3, 0..1);
        } else {
            let rview = &self.resolve_tex.as_ref().expect("resolve_tex").3;
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vux-resolve-rgba8-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: rview,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.present_rgba8_pipeline);
            rpass.set_bind_group(0, &present_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        queue.submit(Some(encoder.finish()));
        let _ = computed;
        Ok(passes_executed)
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_viewport_job(
        &self,
        device: &wgpu::Device,
        splats_3d: &[GaussianSplat3D],
        splats_2d: &[GaussianSplat2D],
        sh_coeffs: &[f64],
        mode: SplatRenderMode,
        camera: &SplatCamera,
        vp_w: u32,
        vp_h: u32,
        background: LinearRgba,
        wireframe: bool,
        wireframe_k_sigma: f64,
        wireframe_budget: u32,
        iso_contours: &[f64],
        slice_plane: Option<[f32; 4]>,
        max_splats: u32,
        viewport_rect: [u32; 4],
    ) -> Result<PreparedViewportJob, String> {
        let cam3d = validate_camera_and_inputs(
            splats_3d,
            splats_2d,
            sh_coeffs,
            camera,
            vp_w,
            vp_h,
            background,
            wireframe,
            wireframe_k_sigma,
            iso_contours,
        )?;

        let [rx, ry, rw, rh] = viewport_rect;
        let width_f = rw as f64;
        let height_f = rh as f64;
        let aspect = width_f / height_f;
        let to_target = cam3d.target - cam3d.eye;
        let focus_dist = to_target.length();
        let forward = to_target
            .try_normalize()
            .map_err(|e| format!("camera forward singular: {e:?}"))?;
        let right = forward
            .cross(cam3d.up)
            .try_normalize()
            .map_err(|e| format!("camera right singular: {e:?}"))?;
        let up = right
            .cross(forward)
            .try_normalize()
            .map_err(|e| format!("camera up singular: {e:?}"))?;
        let half_h = tan_f64(0.5 * cam3d.fov_y_rad) / cam3d.zoom;
        let half_w = half_h * aspect;
        let ortho_h = focus_dist.max(1.0) * half_h;
        let ortho_w = ortho_h * aspect;

        let packed = pack_splats_camera_relative(
            splats_3d,
            splats_2d,
            sh_coeffs,
            mode,
            &cam3d,
            wireframe,
            wireframe_budget,
            max_splats,
        )?;
        let splat_count = packed.len() as u32;
        // O(N) GPU radix sort requires zero power-of-two buffer padding!
        let padded_count = splat_count.max(1);
        let num_blocks = padded_count.div_ceil(256);

        let rebased_plane = match slice_plane {
            Some([nx, ny, nz, d_world]) => {
                if !nx.is_finite() || !ny.is_finite() || !nz.is_finite() || !d_world.is_finite() {
                    return Err(String::from("slice_plane contains non-finite values"));
                }
                let eye_dot = (nx as f64) * cam3d.eye.x
                    + (ny as f64) * cam3d.eye.y
                    + (nz as f64) * cam3d.eye.z;
                let d_rel = ((d_world as f64) - eye_dot) as f32;
                [nx, ny, nz, d_rel]
            }
            None => [0.0, 0.0, 0.0, 0.0],
        };
        let has_slice_plane = slice_plane.is_some_and(|p| p[0] * p[0] + p[1] * p[1] + p[2] * p[2] > 1e-12);

        let mut iso_arr = [0.0f32; 4];
        let mut iso_count = 0u32;
        for &tau in iso_contours.iter().take(4) {
            if tau > 0.0 {
                iso_arr[iso_count as usize] = tau as f32;
                iso_count += 1;
            }
        }

        let uniforms = SplatUniformsData {
            cam_right: [right.x as f32, right.y as f32, right.z as f32, 0.0],
            cam_up: [up.x as f32, up.y as f32, up.z as f32, 0.0],
            cam_forward: [forward.x as f32, forward.y as f32, forward.z as f32, 0.0],
            cam_proj: [
                half_w as f32,
                half_h as f32,
                ortho_w as f32,
                ortho_h as f32,
            ],
            cam_meta: [
                cam3d.z_near as f32,
                cam3d.z_far as f32,
                if cam3d.orthographic { 1.0 } else { 0.0 },
                (mode as u8) as f32,
            ],
            viewport: [
                rw as f32,
                rh as f32,
                if wireframe { 1.0 } else { 0.0 },
                wireframe_k_sigma as f32,
            ],
            viewport_origin: [rx as f32, ry as f32, 0.0, 0.0],
            slice_plane: rebased_plane,
            background_lin: [
                background.r as f32,
                background.g as f32,
                background.b as f32,
                background.a as f32,
            ],
            counts: [splat_count, padded_count, (mode as u8) as u32, iso_count],
            iso_contours: iso_arr,
        };
        let uniform_bytes = uniforms.to_bytes();
        let uniform_buf = create_buf_with_bytes(
            device,
            "vux-splat-uniforms",
            &uniform_bytes,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        )?;

        let mut splat_bytes = Vec::with_capacity((splat_count.max(1) as usize) * 64);
        if packed.is_empty() {
            splat_bytes.resize(64, 0);
        } else {
            for p in &packed {
                p.write_le_bytes(&mut splat_bytes);
            }
        }
        let input_buf = create_buf_with_bytes(
            device,
            "vux-splat-input-buf",
            &splat_bytes,
            wgpu::BufferUsages::STORAGE,
        )?;

        // ProjectedGpuSplat is 128 bytes per padded_count
        let proj_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vux-splat-proj-buf"),
            size: (padded_count as u64) * 128,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        // Ping-pong SortEntry buffers (8 bytes per splat, no power-of-two bloat)
        let sort_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vux-splat-sort-buf-a"),
            size: (padded_count as u64) * 8,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let sort_buf_b = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vux-splat-sort-buf-b"),
            size: (padded_count as u64) * 8,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let block_hist_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vux-splat-radix-block-hist"),
            size: (256u64 * (num_blocks as u64)) * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let digit_totals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vux-splat-radix-digit-totals"),
            size: 256 * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });

        let cull_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vux-splat-cull-bg"),
            layout: &self.cull_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: input_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: proj_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: sort_buf.as_entire_binding(),
                },
            ],
        });

        let sort_ab_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vux-splat-radix-ab-bg"),
            layout: &self.sort_data_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sort_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: sort_buf_b.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: block_hist_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: digit_totals_buf.as_entire_binding(),
                },
            ],
        });
        let sort_ba_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vux-splat-radix-ba-bg"),
            layout: &self.sort_data_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sort_buf_b.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: sort_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: block_hist_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: digit_totals_buf.as_entire_binding(),
                },
            ],
        });

        // Fixed 4-pass 8-bit LSD radix uniform table (shift = 0, 8, 16, 24)
        let stride = self.uniform_align as usize;
        let mut step_offsets = [0u32; 4];
        let mut step_bytes = Vec::with_capacity(stride * 4);
        for (pass_idx, shift) in [0u32, 8, 16, 24].iter().enumerate() {
            let off = step_bytes.len() as u32;
            step_offsets[pass_idx] = off;
            step_bytes.extend_from_slice(&splat_count.to_le_bytes());
            step_bytes.extend_from_slice(&num_blocks.to_le_bytes());
            step_bytes.extend_from_slice(&shift.to_le_bytes());
            step_bytes.extend_from_slice(&0u32.to_le_bytes());
            step_bytes.resize(off as usize + stride, 0);
        }
        let sort_step_buf = create_buf_with_bytes(
            device,
            "vux-splat-radix-passes",
            &step_bytes,
            wgpu::BufferUsages::UNIFORM,
        )?;
        let sort_step_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vux-splat-radix-pass-bg"),
            layout: &self.sort_step_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &sort_step_buf,
                    offset: 0,
                    size: std::num::NonZeroU64::new(16),
                }),
            }],
        });

        let raster_data_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vux-splat-raster-data-bg"),
            layout: &self.raster_data_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: proj_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: sort_buf.as_entire_binding(),
                },
            ],
        });

        Ok(PreparedViewportJob {
            splat_count,
            padded_count,
            num_blocks,
            mode,
            viewport_rect: [rx, ry, rw, rh],
            has_slice_plane,
            uniform_buf,
            cull_bg,
            sort_ab_bg,
            sort_ba_bg,
            sort_step_bg,
            step_offsets,
            raster_data_bg,
        })
    }

    pub(crate) fn readback_resolve_rgba8(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        w: u32,
        h: u32,
    ) -> Result<Vec<u8>, String> {
        let resolve_tex = &self
            .resolve_tex
            .as_ref()
            .ok_or_else(|| String::from("resolve_tex not allocated"))?
            .2;
        let row_bytes = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = row_bytes.div_ceil(align) * align;
        let buf_size = (padded_bpr as u64) * (h as u64);

        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vux-splat-readback"),
            size: buf_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("vux-splat-readback-enc"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: resolve_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bpr),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("wgpu device.poll failed: {e:?}"))?;
        rx.recv()
            .map_err(|e| format!("readback map channel failed: {e}"))?
            .map_err(|e| format!("readback map_async failed: {e:?}"))?;

        let mapped = slice
            .get_mapped_range()
            .map_err(|e| format!("readback get_mapped_range failed: {e:?}"))?;
        let mut rgba8 = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..(h as usize) {
            let start = row * (padded_bpr as usize);
            rgba8.extend_from_slice(&mapped[start..start + (row_bytes as usize)]);
        }
        drop(mapped);
        staging.unmap();
        Ok(rgba8)
    }
}

struct PreparedViewportJob {
    splat_count: u32,
    padded_count: u32,
    num_blocks: u32,
    mode: SplatRenderMode,
    viewport_rect: [u32; 4],
    has_slice_plane: bool,
    uniform_buf: wgpu::Buffer,
    cull_bg: wgpu::BindGroup,
    sort_ab_bg: wgpu::BindGroup,
    sort_ba_bg: wgpu::BindGroup,
    sort_step_bg: wgpu::BindGroup,
    step_offsets: [u32; 4],
    raster_data_bg: wgpu::BindGroup,
}

impl PreparedViewportJob {
    fn encode_compute_sort(&self, comp: &SplatGpuCompositor, encoder: &mut wgpu::CommandEncoder) {
        if self.splat_count == 0 {
            return;
        }
        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("vux-splat-cull-radix-sort"),
            timestamp_writes: None,
        });
        let cull_wg = self.padded_count.div_ceil(64);
        cpass.set_pipeline(&comp.cull_pipeline);
        cpass.set_bind_group(0, &self.cull_bg, &[]);
        cpass.dispatch_workgroups(cull_wg, 1, 1);

        if self.splat_count > 1 {
            // Fixed 4-pass O(N) 8-bit LSD stable GPU radix sort (16 dispatches for any N)
            for (pass_idx, &off) in self.step_offsets.iter().enumerate() {
                let data_bg = if pass_idx % 2 == 0 {
                    &self.sort_ab_bg
                } else {
                    &self.sort_ba_bg
                };
                cpass.set_bind_group(0, data_bg, &[]);
                cpass.set_bind_group(1, &self.sort_step_bg, &[off]);

                cpass.set_pipeline(&comp.radix_hist_pipeline);
                cpass.dispatch_workgroups(self.num_blocks, 1, 1);

                cpass.set_pipeline(&comp.radix_scan_digits_pipeline);
                cpass.dispatch_workgroups(256, 1, 1);

                cpass.set_pipeline(&comp.radix_scan_totals_pipeline);
                cpass.dispatch_workgroups(1, 1, 1);

                cpass.set_pipeline(&comp.radix_scatter_pipeline);
                cpass.dispatch_workgroups(self.num_blocks, 1, 1);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn encode_draw_side(
        &self,
        comp: &SplatGpuCompositor,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        comp_view: &wgpu::TextureView,
        accum_view: &wgpu::TextureView,
        side_filter_idx: usize,
        pass_label: &str,
    ) {
        if self.splat_count == 0 {
            return;
        }
        let [rx, ry, rw, rh] = self.viewport_rect;
        let is_additive = matches!(
            self.mode,
            SplatRenderMode::DataFieldAdditive | SplatRenderMode::Image2D
        );
        if is_additive {
            {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(pass_label),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: accum_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
                rpass.set_viewport(rx as f32, ry as f32, rw as f32, rh as f32, 0.0, 1.0);
                rpass.set_scissor_rect(rx, ry, rw, rh);
                rpass.set_pipeline(&comp.raster_add_pipeline);
                rpass.set_bind_group(0, &self.raster_data_bg, &[]);
                rpass.set_bind_group(1, &comp.pass_filter_bgl_groups[side_filter_idx], &[]);
                rpass.draw(0..6, 0..self.splat_count);
            }
            let resolve_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vux-add-resolve-bg"),
                layout: &comp.resolve_add_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(accum_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&comp.nearest_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.uniform_buf.as_entire_binding(),
                    },
                ],
            });
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vux-add-resolve-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: comp_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            rpass.set_scissor_rect(rx, ry, rw, rh);
            rpass.set_pipeline(&comp.resolve_add_pipeline);
            rpass.set_bind_group(0, &resolve_bg, &[]);
            rpass.draw(0..3, 0..1);
        } else {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(pass_label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: comp_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            rpass.set_viewport(rx as f32, ry as f32, rw as f32, rh as f32, 0.0, 1.0);
            rpass.set_scissor_rect(rx, ry, rw, rh);
            rpass.set_pipeline(&comp.raster_oit_pipeline);
            rpass.set_bind_group(0, &self.raster_data_bg, &[]);
            rpass.set_bind_group(1, &comp.pass_filter_bgl_groups[side_filter_idx], &[]);
            rpass.draw(0..6, 0..self.splat_count);
        }
    }
}

/// Honest steady-state GPU throughput receipt isolating cold device/pipeline initialization
/// and one-time storage-buffer upload from warm per-frame cull + 16-dispatch LSD radix sort +
/// EWA rasterization (`VUX-SPEC-13` §5.1.2, `0 B` hardware Z-buffer).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WarmSplatBenchReceipt {
    pub schema_version: String,
    pub adapter_name: String,
    pub backend: String,
    pub splat_count: u32,
    pub width: u32,
    pub height: u32,
    pub warmup_frames: u32,
    pub measure_frames: u32,
    pub cold_init_ms: f64,
    pub upload_ms: f64,
    pub warm_p50_ms: f64,
    pub warm_p95_ms: f64,
    pub warm_p99_ms: f64,
    pub warm_mean_ms: f64,
    pub effective_fps_p50: f64,
    pub effective_fps_p95: f64,
    pub radix_dispatches: u32,
    pub z_buffer_bytes: usize,
    pub final_non_bg_pixels: u64,
    pub final_frame_sha256: String,
    pub passed: bool,
}

impl SplatGpuCompositor {
    /// Measures steady-state GPU Gaussian splat throughput (`VUX-SPEC-13` §5.1.2):
    /// 1. One-time `wgpu 30` offscreen device & pipeline creation (`cold_init_ms`).
    /// 2. One-time `splats` camera-relative packing & storage-buffer upload (`upload_ms`).
    /// 3. `warmup_frames` + `measure_frames` live camera-orientation sweep frames updating only
    ///    the 176 B uniform buffer and executing the full cull + 16-dispatch `O(N)` GPU LSD radix
    ///    sort + EWA raster + resolve pass (`depth_stencil: None`, `z_buffer_bytes == 0`), synced
    ///    via `device.poll(Wait)` with zero per-frame CPU readback stall.
    /// 4. One final RGBA8 readback verifying non-blank rendered output and deterministic SHA-256.
    pub fn bench_warm_throughput(
        splats: &[GaussianSplat3D],
        width: u32,
        height: u32,
        warmup_frames: u32,
        measure_frames: u32,
    ) -> Result<WarmSplatBenchReceipt, String> {
        if width < 2 || height < 2 {
            return Err(format!(
                "bench_warm_throughput requires >= 2x2 viewport, got {width}x{height}"
            ));
        }
        if splats.is_empty() {
            return Err(String::from("bench_warm_throughput requires >= 1 splat"));
        }

        let t_init = Instant::now();
        let (device, queue, adapter, mut comp) = SplatGpuCompositor::new_offscreen()?;
        let cold_init_ms = t_init.elapsed().as_secs_f64() * 1000.0;
        comp.bench_warm_throughput_on(
            &device,
            &queue,
            adapter,
            cold_init_ms,
            splats,
            width,
            height,
            warmup_frames,
            measure_frames,
        )
    }

    /// Executes steady-state GPU Gaussian splat throughput benchmark on an already-initialized
    /// `(device, queue, adapter)` + `SplatGpuCompositor` (used by both cold and safe pooled runs).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn bench_warm_throughput_on(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        adapter: WgpuAdapterInfo,
        base_init_ms: f64,
        splats: &[GaussianSplat3D],
        width: u32,
        height: u32,
        warmup_frames: u32,
        measure_frames: u32,
    ) -> Result<WarmSplatBenchReceipt, String> {
        let measure_n = measure_frames.max(1);
        let total_frames = warmup_frames.saturating_add(measure_n);
        let t_tex = Instant::now();
        SplatGpuCompositor::ensure_tex(
            device,
            &mut self.comp_tex,
            "vux-warm-comp",
            width,
            height,
            self.comp_format,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        SplatGpuCompositor::ensure_tex(
            device,
            &mut self.accum_tex,
            "vux-warm-accum",
            width,
            height,
            self.accum_format,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        SplatGpuCompositor::ensure_tex(
            device,
            &mut self.resolve_tex,
            "vux-warm-resolve",
            width,
            height,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let cold_init_ms = base_init_ms + t_tex.elapsed().as_secs_f64() * 1000.0;

        let bg = LinearRgba::new(0.02, 0.03, 0.05, 1.0);
        let base_eye = [0.0f64, 0.4, 4.2];
        let base_cam = SplatCamera {
            eye: base_eye,
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_rad: core::f64::consts::FRAC_PI_3,
            z_near: 0.1,
            z_far: 100.0,
            orthographic: false,
        };

        let t_upload = Instant::now();
        let job = self.prepare_viewport_job(
            device,
            splats,
            &[],
            &[],
            SplatRenderMode::Radiance3D,
            &base_cam,
            width,
            height,
            bg,
            false,
            2.0,
            0,
            &[],
            None,
            splats.len() as u32,
            [0, 0, width, height],
        )?;
        let dummy_uniform = create_default_uniform_buf(
            device,
            width,
            height,
            [bg.r, bg.g, bg.b, bg.a],
        )?;
        let comp_view = &self.comp_tex.as_ref().expect("comp_tex").3;
        let accum_view = &self.accum_tex.as_ref().expect("accum_tex").3;
        let rview = &self.resolve_tex.as_ref().expect("resolve_tex").3;
        let present_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vux-warm-present-bg"),
            layout: &self.resolve_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(comp_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: dummy_uniform.as_entire_binding(),
                },
            ],
        });
        // Flush one-time upload queue before measuring warm frames
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("wgpu upload poll failed: {e:?}"))?;
        let upload_ms = t_upload.elapsed().as_secs_f64() * 1000.0;

        let bg_premul = wgpu::Color {
            r: bg.r * bg.a,
            g: bg.g * bg.a,
            b: bg.b * bg.a,
            a: bg.a,
        };
        let aspect = (width as f64) / (height as f64);
        let eye_v = Vec3::new(base_eye[0], base_eye[1], base_eye[2]);
        let up_world = Vec3::new(0.0, 1.0, 0.0);

        let mut samples_ms = Vec::with_capacity(measure_n as usize);
        for frame_idx in 0..total_frames {
            let phase = ((frame_idx as f64) / (total_frames.max(1) as f64)) * 0.44 - 0.22;
            let target_v = Vec3::new(phase.sin() * 1.1, (phase * 2.0).sin() * 0.22, 0.0);
            let to_target = target_v - eye_v;
            let focus_dist = to_target.length();
            let forward = to_target
                .try_normalize()
                .map_err(|e| format!("camera forward singular: {e:?}"))?;
            let right = forward
                .cross(up_world)
                .try_normalize()
                .map_err(|e| format!("camera right singular: {e:?}"))?;
            let up = right
                .cross(forward)
                .try_normalize()
                .map_err(|e| format!("camera up singular: {e:?}"))?;
            let fov = core::f64::consts::FRAC_PI_3 * (1.0 + 0.04 * (phase * 3.0).cos());
            let half_h = tan_f64(0.5 * fov);
            let half_w = half_h * aspect;
            let ortho_h = focus_dist.max(1.0) * half_h;
            let ortho_w = ortho_h * aspect;

            let uniforms = SplatUniformsData {
                cam_right: [right.x as f32, right.y as f32, right.z as f32, 0.0],
                cam_up: [up.x as f32, up.y as f32, up.z as f32, 0.0],
                cam_forward: [forward.x as f32, forward.y as f32, forward.z as f32, 0.0],
                cam_proj: [
                    half_w as f32,
                    half_h as f32,
                    ortho_w as f32,
                    ortho_h as f32,
                ],
                cam_meta: [
                    base_cam.z_near as f32,
                    base_cam.z_far as f32,
                    0.0,
                    (SplatRenderMode::Radiance3D as u8) as f32,
                ],
                viewport: [width as f32, height as f32, 0.0, 2.0],
                viewport_origin: [0.0, 0.0, 0.0, 0.0],
                slice_plane: [0.0, 0.0, 0.0, 0.0],
                background_lin: [bg.r as f32, bg.g as f32, bg.b as f32, bg.a as f32],
                counts: [
                    job.splat_count,
                    job.padded_count,
                    (SplatRenderMode::Radiance3D as u8) as u32,
                    0,
                ],
                iso_contours: [0.0; 4],
            };

            let tf = Instant::now();
            queue.write_buffer(&job.uniform_buf, 0, &uniforms.to_bytes());
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vux-warm-splat-enc"),
            });
            job.encode_compute_sort(self, &mut encoder);
            {
                let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("vux-warm-clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: comp_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(bg_premul),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
            }
            job.encode_draw_side(
                self,
                device,
                &mut encoder,
                comp_view,
                accum_view,
                2,
                "vux-warm-splat-pass",
            );
            {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("vux-warm-resolve-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: rview,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                    multiview_mask: None,
                });
                rpass.set_pipeline(&self.present_rgba8_pipeline);
                rpass.set_bind_group(0, &present_bg, &[]);
                rpass.draw(0..3, 0..1);
            }
            queue.submit(Some(encoder.finish()));
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|e| format!("wgpu warm frame poll failed: {e:?}"))?;
            let frame_ms = tf.elapsed().as_secs_f64() * 1000.0;
            if frame_idx >= warmup_frames {
                samples_ms.push(frame_ms);
            }
        }

        // One final RGBA8 readback to prove non-blank rendered output
        let rgba8 = self.readback_resolve_rgba8(device, queue, width, height)?;
        let bg_r = (linear_to_srgb_channel(bg.r).clamp(0.0, 1.0) * 255.0).round() as i32;
        let bg_g = (linear_to_srgb_channel(bg.g).clamp(0.0, 1.0) * 255.0).round() as i32;
        let bg_b = (linear_to_srgb_channel(bg.b).clamp(0.0, 1.0) * 255.0).round() as i32;
        let mut non_bg_pixels = 0u64;
        for px in rgba8.as_chunks::<4>().0 {
            if (px[0] as i32 - bg_r).abs() > 3
                || (px[1] as i32 - bg_g).abs() > 3
                || (px[2] as i32 - bg_b).abs() > 3
            {
                non_bg_pixels += 1;
            }
        }
        let mut h = Sha256Hasher::new();
        h.update(&rgba8);
        let digest = h.finalize();
        let mut sha_hex = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut sha_hex, "{b:02x}");
        }

        samples_ms.sort_by(|a, b| a.total_cmp(b));
        let pct = |p: f64| -> f64 {
            let idx = (((samples_ms.len() - 1) as f64) * p).round() as usize;
            samples_ms[idx.min(samples_ms.len() - 1)]
        };
        let warm_p50_ms = pct(0.50);
        let warm_p95_ms = pct(0.95);
        let warm_p99_ms = pct(0.99);
        let warm_mean_ms = samples_ms.iter().sum::<f64>() / (samples_ms.len() as f64);
        let effective_fps_p50 = 1000.0 / warm_p50_ms.max(1.0e-6);
        let effective_fps_p95 = 1000.0 / warm_p95_ms.max(1.0e-6);
        let radix_dispatches = gpu_sort_dispatch_count(job.splat_count);
        let passed = non_bg_pixels > 0
            && radix_dispatches == GPU_RADIX_SORT_DISPATCHES
            && job.splat_count == splats.len() as u32;

        Ok(WarmSplatBenchReceipt {
            schema_version: String::from("vux-splat-warm-bench/v1"),
            adapter_name: adapter.name,
            backend: adapter.backend,
            splat_count: job.splat_count,
            width,
            height,
            warmup_frames,
            measure_frames: measure_n,
            cold_init_ms,
            upload_ms,
            warm_p50_ms,
            warm_p95_ms,
            warm_p99_ms,
            warm_mean_ms,
            effective_fps_p50,
            effective_fps_p95,
            radix_dispatches,
            z_buffer_bytes: 0,
            final_non_bg_pixels: non_bg_pixels,
            final_frame_sha256: sha_hex,
            passed,
        })
    }
}

/// Renders Gaussian splats headlessly via `wgpu 30` (`0 B` hardware Z-buffer) for parity verification
/// against Tier 0 `vux_render::splat_render::render_splats_rgba8`.
pub fn render_splats_wgpu_offscreen(
    input: &WgpuSplatRenderInput<'_>,
) -> Result<WgpuSplatRenderOutput, String> {
    if input.width < 2 || input.height < 2 {
        return Err(format!(
            "render_splats_wgpu_offscreen requires >= 2x2 viewport, got {}x{}",
            input.width, input.height
        ));
    }

    let (device, queue, adapter, mut comp) = SplatGpuCompositor::new_offscreen()?;
    let w = input.width;
    let h = input.height;

    SplatGpuCompositor::ensure_tex(
        &device,
        &mut comp.comp_tex,
        "vux-offscreen-comp",
        w,
        h,
        comp.comp_format,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
    );
    SplatGpuCompositor::ensure_tex(
        &device,
        &mut comp.accum_tex,
        "vux-offscreen-accum",
        w,
        h,
        comp.accum_format,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
    );
    SplatGpuCompositor::ensure_tex(
        &device,
        &mut comp.resolve_tex,
        "vux-offscreen-resolve",
        w,
        h,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );

    let job = comp.prepare_viewport_job(
        &device,
        input.splats_3d,
        input.splats_2d,
        input.sh_coeffs,
        input.mode,
        &input.camera,
        w,
        h,
        input.background,
        input.wireframe,
        input.wireframe_k_sigma,
        input.wireframe_budget,
        input.iso_contours,
        input.slice_plane,
        input.max_splats,
        [0, 0, w, h],
    )?;

    let bg_premul = wgpu::Color {
        r: input.background.r * input.background.a,
        g: input.background.g * input.background.a,
        b: input.background.b * input.background.a,
        a: input.background.a,
    };

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("vux-splat-offscreen-enc"),
    });
    job.encode_compute_sort(&comp, &mut encoder);

    let comp_view = &comp.comp_tex.as_ref().expect("comp_tex").3;
    let accum_view = &comp.accum_tex.as_ref().expect("accum_tex").3;
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vux-offscreen-clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: comp_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(bg_premul),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
    }
    job.encode_draw_side(
        &comp,
        &device,
        &mut encoder,
        comp_view,
        accum_view,
        2, // all sides
        "vux-offscreen-splat-pass",
    );

    let rview = &comp.resolve_tex.as_ref().expect("resolve_tex").3;
    let dummy_uniform = create_default_uniform_buf(
        &device,
        w,
        h,
        [
            input.background.r,
            input.background.g,
            input.background.b,
            input.background.a,
        ],
    )?;
    let present_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("vux-offscreen-present-bg"),
        layout: &comp.resolve_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(comp_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&comp.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: dummy_uniform.as_entire_binding(),
            },
        ],
    });
    {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vux-offscreen-resolve-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: rview,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        rpass.set_pipeline(&comp.present_rgba8_pipeline);
        rpass.set_bind_group(0, &present_bg, &[]);
        rpass.draw(0..3, 0..1);
    }

    queue.submit(Some(encoder.finish()));
    let rgba8 = comp.readback_resolve_rgba8(&device, &queue, w, h)?;

    Ok(WgpuSplatRenderOutput {
        width: w,
        height: h,
        rgba8,
        splats_submitted: job.splat_count,
        z_buffer_bytes: 0,
        adapter,
    })
}

/// Renders an entire [`UiTree`] + [`CompositorLayersFrame`] headlessly through the 4-pass
/// `wgpu 30` compositor (`SplatBackPass -> UiLayerPass -> SplatFrontPass -> ModalScrimPass`).
pub fn render_compositor_wgpu_offscreen(
    tree: &UiTree,
    computed: &ComputedLayout,
    layers: &CompositorLayersFrame,
) -> Result<WgpuCompositorOutput, String> {
    let (device, queue, adapter, mut comp) = SplatGpuCompositor::new_offscreen()?;
    let mut cache = SplatAssetCache::new();
    let passes_executed = comp.render_compositor(
        &device,
        &queue,
        tree,
        computed,
        layers,
        &mut cache,
        None,
    )?;
    let w = (layers.width as u32).max(1);
    let h = (layers.height as u32).max(1);
    let rgba8 = comp.readback_resolve_rgba8(&device, &queue, w, h)?;

    Ok(WgpuCompositorOutput {
        width: w,
        height: h,
        rgba8,
        z_buffer_bytes: 0,
        passes_executed,
        adapter,
    })
}

struct ResolvedSourceSplats {
    splats_3d: Vec<GaussianSplat3D>,
    splats_2d: Vec<GaussianSplat2D>,
    sh_coeffs: Vec<f64>,
}

fn resolve_source_splats(
    source: &SplatSourceRef,
    cache: &mut SplatAssetCache,
) -> Result<ResolvedSourceSplats, String> {
    match source {
        SplatSourceRef::Procedural(v) => Ok(ResolvedSourceSplats {
            splats_3d: v.clone(),
            splats_2d: Vec::new(),
            sh_coeffs: Vec::new(),
        }),
        SplatSourceRef::Procedural2D(v) => Ok(ResolvedSourceSplats {
            splats_3d: Vec::new(),
            splats_2d: v.clone(),
            sh_coeffs: Vec::new(),
        }),
        SplatSourceRef::AssetUri(uri) => {
            if uri.trim().is_empty() {
                return Ok(ResolvedSourceSplats {
                    splats_3d: Vec::new(),
                    splats_2d: Vec::new(),
                    sh_coeffs: Vec::new(),
                });
            }
            let cloud = cache.load_or_get(uri)?;
            Ok(ResolvedSourceSplats {
                splats_3d: cloud.splats.clone(),
                splats_2d: Vec::new(),
                sh_coeffs: cloud.sh_coeffs.clone(),
            })
        }
    }
}

fn bg_lin_from_arr(arr: [f64; 4]) -> LinearRgba {
    LinearRgba::new(arr[0], arr[1], arr[2], arr[3])
}

#[allow(clippy::too_many_arguments)]
fn validate_camera_and_inputs(
    splats_3d: &[GaussianSplat3D],
    splats_2d: &[GaussianSplat2D],
    sh_coeffs: &[f64],
    camera: &SplatCamera,
    vp_w: u32,
    vp_h: u32,
    background: LinearRgba,
    wireframe: bool,
    wireframe_k_sigma: f64,
    iso_contours: &[f64],
) -> Result<Camera3D, String> {
    if vp_w < 2 || vp_h < 2 {
        return Err(format!("invalid viewport {vp_w}x{vp_h}"));
    }
    let cam = camera.to_camera3d();
    cam.eye.require_finite().map_err(|e| format!("{e:?}"))?;
    cam.target.require_finite().map_err(|e| format!("{e:?}"))?;
    cam.up.require_finite().map_err(|e| format!("{e:?}"))?;
    require_finite(cam.fov_y_rad).map_err(|e| format!("{e:?}"))?;
    require_finite(cam.z_near).map_err(|e| format!("{e:?}"))?;
    require_finite(cam.z_far).map_err(|e| format!("{e:?}"))?;
    require_finite(background.r).map_err(|e| format!("{e:?}"))?;
    require_finite(background.g).map_err(|e| format!("{e:?}"))?;
    require_finite(background.b).map_err(|e| format!("{e:?}"))?;
    require_finite(background.a).map_err(|e| format!("{e:?}"))?;
    require_finite(wireframe_k_sigma).map_err(|e| format!("{e:?}"))?;
    if wireframe && wireframe_k_sigma <= 0.0 {
        return Err(String::from("wireframe_k_sigma must be > 0"));
    }
    if cam.fov_y_rad <= 0.0
        || cam.fov_y_rad >= core::f64::consts::PI
        || cam.z_near <= 0.0
        || cam.z_far <= cam.z_near
    {
        return Err(String::from("invalid camera frustum parameters"));
    }
    for &t in iso_contours {
        require_finite(t).map_err(|e| format!("{e:?}"))?;
    }
    for &c in sh_coeffs {
        require_finite(c).map_err(|e| format!("{e:?}"))?;
    }
    for s in splats_3d {
        GaussianSplat3D::new_checked(
            s.center,
            s.scale,
            s.rot_quat,
            s.opacity,
            s.color,
            s.sh_offset,
            s.sh_degree,
            s.cluster_id,
        )
        .map_err(|e| format!("invalid GaussianSplat3D: {e:?}"))?;
    }
    for s in splats_2d {
        GaussianSplat2D::new_checked(s.center, s.inv_cov_upper, s.opacity, s.color)
            .map_err(|e| format!("invalid GaussianSplat2D: {e:?}"))?;
    }
    Ok(cam)
}

#[allow(clippy::too_many_arguments)]
fn pack_splats_camera_relative(
    splats_3d: &[GaussianSplat3D],
    splats_2d: &[GaussianSplat2D],
    sh_coeffs: &[f64],
    mode: SplatRenderMode,
    cam: &Camera3D,
    wireframe: bool,
    wireframe_budget: u32,
    max_splats: u32,
) -> Result<Vec<GpuSplatPacked>, String> {
    let cap = (max_splats as usize).max(1);
    let budget = if wireframe { wireframe_budget as usize } else { 0 };
    let mut wire_selected = vec![false; splats_3d.len()];
    if wireframe && budget > 0 && !splats_3d.is_empty() {
        if splats_3d.len() <= budget {
            wire_selected.fill(true);
        } else {
            let mut ranked: Vec<(f64, usize)> = splats_3d
                .iter()
                .enumerate()
                .map(|(i, s)| (s.opacity * s.scale.x.max(s.scale.y).max(s.scale.z), i))
                .collect();
            ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            for &(_, idx) in ranked.iter().take(budget) {
                wire_selected[idx] = true;
            }
        }
    }

    let mut out = Vec::with_capacity((splats_3d.len() + splats_2d.len()).min(cap));
    for (idx, s) in splats_3d.iter().enumerate() {
        if out.len() >= cap {
            break;
        }
        // Camera-relative origin rebasing strictly in det_f64 BEFORE casting to f32!
        let rel = s.center - cam.eye;
        let lin = resolve_splat3d_color(s, cam.eye, sh_coeffs, mode)
            .map_err(|e| format!("color resolve: {e:?}"))?;
        let mut flags = s.cluster_id & SPLAT_CLUSTER_MASK;
        if wire_selected[idx] {
            flags |= SPLAT_FLAG_WIREFRAME;
        }
        out.push(GpuSplatPacked {
            pos_rel: [rel.x as f32, rel.y as f32, rel.z as f32],
            opacity: s.opacity as f32,
            scale_or_inv_cov: [s.scale.x as f32, s.scale.y as f32, s.scale.z as f32],
            cluster_flags: flags,
            rot_quat: [
                s.rot_quat[0] as f32,
                s.rot_quat[1] as f32,
                s.rot_quat[2] as f32,
                s.rot_quat[3] as f32,
            ],
            linear_rgba: [lin.r as f32, lin.g as f32, lin.b as f32, lin.a as f32],
        });
    }

    let rem_wire = budget.saturating_sub(wire_selected.iter().filter(|&&b| b).count());
    for (idx, s) in splats_2d.iter().enumerate() {
        if out.len() >= cap {
            break;
        }
        let col = match mode {
            SplatRenderMode::DataFieldAdditive | SplatRenderMode::DataFieldOit => {
                let c = clamp_data_cylinder(s.color).map_err(|e| format!("{e:?}"))?;
                oklch_to_linear_srgb_clamped(c).map_err(|e| format!("{e:?}"))?
            }
            _ => oklch_to_linear_srgb_clamped(s.color).map_err(|e| format!("{e:?}"))?,
        };
        let (_, rad3) = s.eigen_ellipse_axes(3.0);
        let mut flags = (idx as u32 & SPLAT_CLUSTER_MASK) | SPLAT_FLAG_IS_2D;
        if wireframe && idx < rem_wire {
            flags |= SPLAT_FLAG_WIREFRAME;
        }
        out.push(GpuSplatPacked {
            pos_rel: [s.center.x as f32, s.center.y as f32, cam.z_near as f32],
            opacity: s.opacity as f32,
            scale_or_inv_cov: [
                s.inv_cov_upper[0] as f32,
                s.inv_cov_upper[1] as f32,
                s.inv_cov_upper[2] as f32,
            ],
            cluster_flags: flags,
            rot_quat: [rad3 as f32, 0.0, 0.0, 0.0],
            linear_rgba: [col.r as f32, col.g as f32, col.b as f32, col.a as f32],
        });
    }
    Ok(out)
}

fn clamp_data_cylinder(col: OklchColor) -> Result<OklchColor, VuxError> {
    col.require_finite()?;
    let l = col.l.clamp(0.35, 0.80);
    let c_env = oklch_cylinder_chroma_env(l).clamp(0.0, OKLCH_CYLINDER_C0);
    Ok(OklchColor::new(
        l,
        col.c.clamp(0.0, c_env),
        col.h,
        col.a.clamp(0.0, 1.0),
    ))
}

fn resolve_splat3d_color(
    splat: &GaussianSplat3D,
    eye: Vec3,
    sh_coeffs: &[f64],
    mode: SplatRenderMode,
) -> Result<LinearRgba, VuxError> {
    match mode {
        SplatRenderMode::DataFieldAdditive | SplatRenderMode::DataFieldOit => {
            let clamped = clamp_data_cylinder(splat.color)?;
            oklch_to_linear_srgb_clamped(clamped)
        }
        SplatRenderMode::Radiance3D | SplatRenderMode::PlanarDisk2D | SplatRenderMode::Image2D => {
            let base_lin = oklch_to_linear_srgb_clamped(splat.color)?;
            if splat.sh_degree == 0 || sh_coeffs.is_empty() {
                return Ok(base_lin);
            }
            let basis = match splat.sh_degree {
                1 => 3usize,
                2 => 8,
                3 => 15,
                _ => 0,
            };
            let need = basis * 3;
            let start = splat.sh_offset as usize;
            let end = start.checked_add(need).ok_or(VuxError::DomainOverflow)?;
            let rest = sh_coeffs.get(start..end).ok_or(VuxError::InvalidDimension)?;
            let dir = (splat.center - eye).normalized_or(Vec3::new(0.0, 0.0, -1.0));
            let (x, y, z) = (dir.x, dir.y, dir.z);

            let mut r_srgb = linear_to_srgb_channel(base_lin.r);
            let mut g_srgb = linear_to_srgb_channel(base_lin.g);
            let mut b_srgb = linear_to_srgb_channel(base_lin.b);

            const C1: f64 = 0.488_602_511_902_919_9;
            let b1 = [-C1 * y, C1 * z, -C1 * x];
            for (k, &bk) in b1.iter().enumerate() {
                let o = k * 3;
                r_srgb += bk * rest[o];
                g_srgb += bk * rest[o + 1];
                b_srgb += bk * rest[o + 2];
            }
            if splat.sh_degree >= 2 {
                let xx = x * x;
                let yy = y * y;
                let zz = z * z;
                let xy = x * y;
                let yz = y * z;
                let xz = x * z;
                const C2: [f64; 5] = [
                    1.092_548_430_592_079_2,
                    -1.092_548_430_592_079_2,
                    0.315_391_565_252_520_05,
                    -1.092_548_430_592_079_2,
                    0.546_274_215_296_039_6,
                ];
                let b2 = [
                    C2[0] * xy,
                    C2[1] * yz,
                    C2[2] * (2.0 * zz - xx - yy),
                    C2[3] * xz,
                    C2[4] * (xx - yy),
                ];
                for (k, &bk) in b2.iter().enumerate() {
                    let o = (3 + k) * 3;
                    r_srgb += bk * rest[o];
                    g_srgb += bk * rest[o + 1];
                    b_srgb += bk * rest[o + 2];
                }
                if splat.sh_degree >= 3 {
                    const C3: [f64; 7] = [
                        -0.590_043_589_926_643_5,
                        2.890_611_442_640_554,
                        -0.457_045_799_464_465_8,
                        0.373_176_332_590_115_4,
                        -0.457_045_799_464_465_8,
                        1.445_305_721_320_277,
                        -0.590_043_589_926_643_5,
                    ];
                    let b3 = [
                        C3[0] * y * (3.0 * xx - yy),
                        C3[1] * xy * z,
                        C3[2] * y * (4.0 * zz - xx - yy),
                        C3[3] * z * (2.0 * zz - 3.0 * xx - 3.0 * yy),
                        C3[4] * x * (4.0 * zz - xx - yy),
                        C3[5] * z * (xx - yy),
                        C3[6] * x * (xx - 3.0 * yy),
                    ];
                    for (k, &bk) in b3.iter().enumerate() {
                        let o = (8 + k) * 3;
                        r_srgb += bk * rest[o];
                        g_srgb += bk * rest[o + 1];
                        b_srgb += bk * rest[o + 2];
                    }
                }
            }
            Ok(LinearRgba::new(
                srgb_to_linear_channel(r_srgb.clamp(0.0, 1.0)),
                srgb_to_linear_channel(g_srgb.clamp(0.0, 1.0)),
                srgb_to_linear_channel(b_srgb.clamp(0.0, 1.0)),
                base_lin.a,
            ))
        }
    }
}

fn bgl_uniform(binding: u32, visibility: wgpu::ShaderStages, has_dynamic_offset: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset,
            min_binding_size: None,
        },
        count: None,
    }
}

fn bgl_storage(binding: u32, visibility: wgpu::ShaderStages, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn create_buf_with_bytes(
    device: &wgpu::Device,
    label: &str,
    bytes: &[u8],
    usage: wgpu::BufferUsages,
) -> Result<wgpu::Buffer, String> {
    let size = bytes.len().max(16) as u64;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: true,
    });
    buf.slice(..bytes.len() as u64)
        .get_mapped_range_mut()
        .map_err(|e| format!("{label} get_mapped_range_mut failed: {e:?}"))?
        .copy_from_slice(bytes);
    buf.unmap();
    Ok(buf)
}

fn create_default_uniform_buf(
    device: &wgpu::Device,
    w: u32,
    h: u32,
    bg_arr: [f64; 4],
) -> Result<wgpu::Buffer, String> {
    let u = SplatUniformsData {
        cam_right: [1.0, 0.0, 0.0, 0.0],
        cam_up: [0.0, 1.0, 0.0, 0.0],
        cam_forward: [0.0, 0.0, -1.0, 0.0],
        cam_proj: [1.0, 1.0, 1.0, 1.0],
        cam_meta: [0.1, 100.0, 0.0, 0.0],
        viewport: [w as f32, h as f32, 0.0, 2.0],
        viewport_origin: [0.0; 4],
        slice_plane: [0.0; 4],
        background_lin: [
            bg_arr[0] as f32,
            bg_arr[1] as f32,
            bg_arr[2] as f32,
            bg_arr[3] as f32,
        ],
        counts: [0, 1, 0, 0],
        iso_contours: [0.0; 4],
    };
    create_buf_with_bytes(
        device,
        "vux-default-uniforms",
        &u.to_bytes(),
        wgpu::BufferUsages::UNIFORM,
    )
}

fn write_rgba8_texture(queue: &wgpu::Queue, tex: &wgpu::Texture, rgba8: &[u8], w: u32, h: u32) {
    let need = (w as usize) * (h as usize) * 4;
    if rgba8.len() < need {
        return;
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &rgba8[..need],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

// =========================================================================
// P6: MULTI-CLOUD UNIFIED RADIX SORTING & 4DGS DELTA-FRAME PLAYBACK
// (`VUX-SPEC-14` §3.1.4)
// =========================================================================

/// Independent positioned, rotated, and scaled Gaussian splat cloud instance participating in
/// unified `16`-dispatch `O(N)` GPU radix sorting (`0 B` Z-buffer, exact inter-cloud alpha blending).
#[derive(Debug, Clone, PartialEq)]
pub struct SplatCloudInstance {
    pub cloud_id: u32,
    pub splats: Vec<GaussianSplat3D>,
    pub sh_coeffs: Vec<f64>,
    pub sh_degree: u8,
    pub translation: Vec3,
    /// Unit quaternion `[w, x, y, z]` orienting this instance in world `RUB` coordinates.
    pub rotation_quat: [f64; 4],
    /// Positive isotropic world scale factor.
    pub scale: f64,
    pub visible: bool,
}

impl SplatCloudInstance {
    /// Constructs a visible identity-transformed [`SplatCloudInstance`].
    pub fn new(cloud_id: u32, splats: Vec<GaussianSplat3D>) -> Self {
        Self {
            cloud_id,
            splats,
            sh_coeffs: Vec::new(),
            sh_degree: 0,
            translation: Vec3::ZERO,
            rotation_quat: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
            visible: true,
        }
    }
}

/// Output produced by [`render_multi_cloud_wgpu_offscreen`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiCloudRenderOutput {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    pub total_splats: u32,
    pub visible_clouds: usize,
    pub radix_dispatches: u32,
    /// Structurally `0` (`depth_stencil: None` across all pipelines & render passes).
    pub z_buffer_bytes: usize,
    pub adapter: WgpuAdapterInfo,
}

#[inline]
fn quat_normalize_det(q: [f64; 4]) -> Result<[f64; 4], String> {
    for &c in &q {
        if !c.is_finite() {
            return Err(String::from("non-finite quaternion component"));
        }
    }
    let n = sqrt_f64(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]);
    if !n.is_finite() || n <= 1e-15 {
        return Err(String::from("singular zero-length quaternion"));
    }
    let inv = 1.0 / n;
    Ok([q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv])
}

#[inline]
fn quat_mul_det(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
        a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
        a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
        a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
    ]
}

#[inline]
fn quat_from_axis_angle_det(axis_angle: [f64; 3]) -> [f64; 4] {
    let angle = sqrt_f64(
        axis_angle[0] * axis_angle[0]
            + axis_angle[1] * axis_angle[1]
            + axis_angle[2] * axis_angle[2],
    );
    if !angle.is_finite() || angle <= 1e-12 {
        return [1.0, 0.0, 0.0, 0.0];
    }
    let (s, c) = sin_cos_f64(0.5 * angle);
    let k = s / angle;
    [c, axis_angle[0] * k, axis_angle[1] * k, axis_angle[2] * k]
}

/// Composes multiple visible [`SplatCloudInstance`]s into a single unified world-space splat +
/// Wigner-rotated SH buffer in `det_f64`, ready for unified `16`-dispatch GPU radix sorting.
pub fn compose_multi_cloud_world(
    instances: &[SplatCloudInstance],
) -> Result<(Vec<GaussianSplat3D>, Vec<f64>, usize), String> {
    let total_est: usize = instances
        .iter()
        .filter(|i| i.visible)
        .map(|i| i.splats.len())
        .sum();
    let mut world_splats = Vec::with_capacity(total_est);
    let mut world_sh = Vec::new();
    let mut visible_clouds = 0usize;

    for inst in instances {
        if !inst.visible || inst.splats.is_empty() {
            continue;
        }
        visible_clouds += 1;
        inst.translation
            .require_finite()
            .map_err(|e| format!("invalid cloud translation: {e:?}"))?;
        if !inst.scale.is_finite() || inst.scale <= 0.0 {
            return Err(format!("invalid cloud scale {}", inst.scale));
        }
        let q_inst = quat_normalize_det(inst.rotation_quat)?;
        let rot_mat = vux_splat::quat_to_rot_matrix(q_inst);
        let ac_per_splat = vux_splat::sh_ac_floats_per_splat(inst.sh_degree);
        let has_sh = ac_per_splat > 0 && inst.sh_coeffs.len() == inst.splats.len() * ac_per_splat;
        let wigner = if has_sh {
            Some(
                vux_splat::WignerShTransform::from_ortho_matrix(&rot_mat)
                    .map_err(|e| format!("wigner sh matrix error: {e:?}"))?,
            )
        } else {
            None
        };

        for (i, s) in inst.splats.iter().enumerate() {
            let scaled = Vec3::new(
                s.center.x * inst.scale,
                s.center.y * inst.scale,
                s.center.z * inst.scale,
            );
            let rotated = Vec3::new(
                rot_mat[0][0] * scaled.x + rot_mat[0][1] * scaled.y + rot_mat[0][2] * scaled.z,
                rot_mat[1][0] * scaled.x + rot_mat[1][1] * scaled.y + rot_mat[1][2] * scaled.z,
                rot_mat[2][0] * scaled.x + rot_mat[2][1] * scaled.y + rot_mat[2][2] * scaled.z,
            );
            let center = rotated + inst.translation;
            let scale = Vec3::new(
                s.scale.x * inst.scale,
                s.scale.y * inst.scale,
                s.scale.z * inst.scale,
            );
            let q_world = quat_mul_det(q_inst, s.rot_quat);
            let sh_offset = if has_sh { world_sh.len() as u32 } else { 0 };
            let sh_deg = if has_sh { inst.sh_degree } else { 0 };
            let sp = GaussianSplat3D::new_normalized(
                center,
                scale,
                q_world,
                s.opacity,
                s.color,
                sh_offset,
                sh_deg,
                inst.cloud_id,
            )
            .map_err(|e| format!("multi-cloud splat invalid: {e:?}"))?;
            world_splats.push(sp);

            if let Some(w) = &wigner {
                let start = i * ac_per_splat;
                let dst_start = world_sh.len();
                world_sh.extend_from_slice(&inst.sh_coeffs[start..start + ac_per_splat]);
                w.apply_to_splat_ac(&mut world_sh[dst_start..dst_start + ac_per_splat], inst.sh_degree);
            }
        }
    }

    Ok((world_splats, world_sh, visible_clouds))
}

/// Renders multiple overlapping [`SplatCloudInstance`]s in a single unified `16`-dispatch
/// `O(N)` GPU radix sort + EWA raster pass (`0 B` hardware Z-buffer, exact inter-cloud alpha blending).
pub fn render_multi_cloud_wgpu_offscreen(
    instances: &[SplatCloudInstance],
    mode: SplatRenderMode,
    camera: SplatCamera,
    width: u32,
    height: u32,
    background: LinearRgba,
) -> Result<MultiCloudRenderOutput, String> {
    let (splats, sh_coeffs, visible_clouds) = compose_multi_cloud_world(instances)?;
    let mut input = WgpuSplatRenderInput::new(&splats, &[], mode, camera, width, height, background);
    input.sh_coeffs = &sh_coeffs;
    let out = render_splats_wgpu_offscreen(&input)?;
    let radix_dispatches = gpu_sort_dispatch_count(out.splats_submitted);
    Ok(MultiCloudRenderOutput {
        width: out.width,
        height: out.height,
        rgba8: out.rgba8,
        total_splats: out.splats_submitted,
        visible_clouds,
        radix_dispatches,
        z_buffer_bytes: out.z_buffer_bytes,
        adapter: out.adapter,
    })
}

/// Sparse per-splat delta payload for 4DGS keyframe deformation (`VUX-SPEC-14` §3.1.4).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SplatDeltaEntry {
    pub splat_index: u32,
    /// Additive position offset `(dx, dy, dz)` relative to base keyframe `t = 0`.
    pub d_pos: [f32; 3],
    /// Axis-angle rotation delta `(rx, ry, rz)` in radians applied on top of base quaternion.
    pub d_rot_axis_angle: [f32; 3],
    /// Additive log-scale delta `(d_ln_sx, d_ln_sy, d_ln_sz)`.
    pub d_log_scale: [f32; 3],
    /// Additive opacity delta clamped to `[0.0, 1.0]`.
    pub d_opacity: f32,
}

/// Single timestamped sparse 4DGS delta keyframe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplatDeltaFrame {
    pub time_s: f64,
    pub deltas: Vec<SplatDeltaEntry>,
}

/// Deterministic 4DGS delta-frame playback sequence honoring `K-P-4` (`MotionProfile::Still`
/// freezes deterministically at base keyframe `t = 0.0`).
#[derive(Debug, Clone, PartialEq)]
pub struct Splat4dSequence {
    pub base_splats: Vec<GaussianSplat3D>,
    pub frames: Vec<SplatDeltaFrame>,
    pub duration_s: f64,
    pub looping: bool,
}

impl Splat4dSequence {
    /// Constructs a validated 4DGS sequence sorted deterministically by ascending `time_s`.
    pub fn new(
        base_splats: Vec<GaussianSplat3D>,
        mut frames: Vec<SplatDeltaFrame>,
        duration_s: f64,
        looping: bool,
    ) -> Result<Self, String> {
        if !duration_s.is_finite() || duration_s < 0.0 {
            return Err(format!("invalid 4DGS duration_s {duration_s}"));
        }
        for f in &frames {
            if !f.time_s.is_finite() || f.time_s < 0.0 {
                return Err(format!("invalid 4DGS frame time_s {}", f.time_s));
            }
            let mut seen_indices = std::collections::BTreeSet::new();
            for d in &f.deltas {
                if (d.splat_index as usize) >= base_splats.len() {
                    return Err(format!(
                        "4DGS delta splat_index {} out of bounds (len={})",
                        d.splat_index,
                        base_splats.len()
                    ));
                }
                if !seen_indices.insert(d.splat_index) {
                    return Err(format!(
                        "duplicate 4DGS delta splat_index {} at time_s={}",
                        d.splat_index, f.time_s
                    ));
                }
                if !d.d_opacity.is_finite()
                    || d.d_pos.iter().any(|v| !v.is_finite())
                    || d.d_rot_axis_angle.iter().any(|v| !v.is_finite())
                    || d.d_log_scale.iter().any(|v| !v.is_finite())
                {
                    return Err(String::from("non-finite 4DGS delta field"));
                }
            }
        }
        frames.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
        Ok(Self {
            base_splats,
            frames,
            duration_s,
            looping,
        })
    }

    /// Evaluates the deformed splat cloud at `time_s` under `motion_profile` (`det_f64`).
    ///
    /// Strict `K-P-4` invariant: when `motion_profile == MotionProfile::Still`, returns an exact
    /// bit-identical copy of `base_splats` (`t = 0.0`) regardless of `time_s`.
    pub fn sample_at(
        &self,
        time_s: f64,
        motion_profile: MotionProfile,
    ) -> Result<Vec<GaussianSplat3D>, String> {
        if !time_s.is_finite() {
            return Err(String::from("non-finite 4DGS sample time_s"));
        }
        // Strict K-P-4 reduced-motion freeze at t = 0.0
        if motion_profile == MotionProfile::Still || self.frames.is_empty() || time_s <= 0.0 {
            return Ok(self.base_splats.clone());
        }

        let max_t = self
            .duration_s
            .max(self.frames.last().map_or(0.0, |f| f.time_s));
        let t = if self.looping && max_t > 1e-12 {
            time_s.rem_euclid(max_t)
        } else {
            time_s.clamp(0.0, max_t)
        };

        // Locate bracketing delta frames `(prev, next, alpha)` (treating implicit t=0 as zero delta)
        let mut prev_idx: Option<usize> = None;
        let mut next_idx: Option<usize> = None;
        for (i, f) in self.frames.iter().enumerate() {
            if f.time_s <= t {
                prev_idx = Some(i);
            } else {
                next_idx = Some(i);
                break;
            }
        }

        let mut acc_pos = vec![[0.0f64; 3]; self.base_splats.len()];
        let mut acc_rot = vec![[0.0f64; 3]; self.base_splats.len()];
        let mut acc_lsc = vec![[0.0f64; 3]; self.base_splats.len()];
        let mut acc_opa = vec![0.0f64; self.base_splats.len()];
        let mut touched = vec![false; self.base_splats.len()];

        match (prev_idx, next_idx) {
            (None, Some(ni)) => {
                let nf = &self.frames[ni];
                let alpha = if nf.time_s > 1e-12 {
                    (t / nf.time_s).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                for d in &nf.deltas {
                    let i = d.splat_index as usize;
                    touched[i] = true;
                    for a in 0..3 {
                        acc_pos[i][a] = (d.d_pos[a] as f64) * alpha;
                        acc_rot[i][a] = (d.d_rot_axis_angle[a] as f64) * alpha;
                        acc_lsc[i][a] = (d.d_log_scale[a] as f64) * alpha;
                    }
                    acc_opa[i] = (d.d_opacity as f64) * alpha;
                }
            }
            (Some(pi), None) => {
                for d in &self.frames[pi].deltas {
                    let i = d.splat_index as usize;
                    touched[i] = true;
                    for a in 0..3 {
                        acc_pos[i][a] = d.d_pos[a] as f64;
                        acc_rot[i][a] = d.d_rot_axis_angle[a] as f64;
                        acc_lsc[i][a] = d.d_log_scale[a] as f64;
                    }
                    acc_opa[i] = d.d_opacity as f64;
                }
            }
            (Some(pi), Some(ni)) => {
                let pf = &self.frames[pi];
                let nf = &self.frames[ni];
                let dt = (nf.time_s - pf.time_s).max(1e-12);
                let alpha = ((t - pf.time_s) / dt).clamp(0.0, 1.0);
                let w0 = 1.0 - alpha;
                let w1 = alpha;
                for d in &pf.deltas {
                    let i = d.splat_index as usize;
                    touched[i] = true;
                    for a in 0..3 {
                        acc_pos[i][a] += (d.d_pos[a] as f64) * w0;
                        acc_rot[i][a] += (d.d_rot_axis_angle[a] as f64) * w0;
                        acc_lsc[i][a] += (d.d_log_scale[a] as f64) * w0;
                    }
                    acc_opa[i] += (d.d_opacity as f64) * w0;
                }
                for d in &nf.deltas {
                    let i = d.splat_index as usize;
                    touched[i] = true;
                    for a in 0..3 {
                        acc_pos[i][a] += (d.d_pos[a] as f64) * w1;
                        acc_rot[i][a] += (d.d_rot_axis_angle[a] as f64) * w1;
                        acc_lsc[i][a] += (d.d_log_scale[a] as f64) * w1;
                    }
                    acc_opa[i] += (d.d_opacity as f64) * w1;
                }
            }
            (None, None) => return Ok(self.base_splats.clone()),
        }

        let mut out = self.base_splats.clone();
        for (i, s) in out.iter_mut().enumerate() {
            if !touched[i] {
                continue;
            }
            let center = Vec3::new(
                s.center.x + acc_pos[i][0],
                s.center.y + acc_pos[i][1],
                s.center.z + acc_pos[i][2],
            );
            let scale = Vec3::new(
                (s.scale.x * exp_f64(acc_lsc[i][0].clamp(-8.0, 8.0))).max(1e-6),
                (s.scale.y * exp_f64(acc_lsc[i][1].clamp(-8.0, 8.0))).max(1e-6),
                (s.scale.z * exp_f64(acc_lsc[i][2].clamp(-8.0, 8.0))).max(1e-6),
            );
            let dq = quat_from_axis_angle_det(acc_rot[i]);
            let rot_quat = quat_mul_det(dq, s.rot_quat);
            let opacity = (s.opacity + acc_opa[i]).clamp(0.0, 1.0);
            *s = GaussianSplat3D::new_normalized(
                center,
                scale,
                rot_quat,
                opacity,
                s.color,
                s.sh_offset,
                s.sh_degree,
                s.cluster_id,
            )
            .map_err(|e| format!("4DGS sampled splat invalid: {e:?}"))?;
        }
        Ok(out)
    }

    /// Samples this 4DGS sequence directly from any deterministic [`ClockPort`] (e.g., `VirtualClock`).
    pub fn sample_clock(
        &self,
        clock: &dyn ClockPort,
        motion_profile: MotionProfile,
    ) -> Result<Vec<GaussianSplat3D>, String> {
        self.sample_at((clock.now_ms() as f64) / 1000.0, motion_profile)
    }
}
