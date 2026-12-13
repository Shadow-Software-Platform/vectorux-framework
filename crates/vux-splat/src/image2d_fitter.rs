//! Clean-Room Deterministic 2DGS Analytical Image Fitter & `.vux-gs2d` (`"VUXG\x01\x00"`) Codec.
//!
//! Reference: Zhang et al. (2024), *GaussianImage: 1000 FPS Image Representation and Compression
//! by 2D Gaussian Splatting* (Proc. ECCV 2024, arXiv:2403.08551).
//!
//! Uses strictly deterministic Cholesky-parameterized SPD 2D Gaussians (`Sigma^{-1} = L L^T`),
//! stratified grid + residual-guided progressive seeding, and analytical sRGB-loss Adam
//! optimization in `det_f64` (zero OS RNG, zero third-party dependencies).

use vux_bsp::DecodeBudget;
use vux_math::det_f64::{
    abs_f64, ceil_f64, exp_f64, floor_f64, ln_f64, pow_f64, round_ties_even_f64, sqrt_f64,
};
use vux_math::{
    GaussianSplat2D, LinearRgba, Vec2, VuxError, crc32_ieee, linear_srgb_to_srgb8,
    linear_to_srgb_channel, srgb8_to_linear_srgb, Srgb8,
};

use crate::{linear_rgb_to_oklch, oklch_to_linear_rgb};

/// Canonical 6-byte magic + v1.0 version prefix (`"VUXG\x01\x00"`).
pub const VUX_GS2D_MAGIC_VERSION: [u8; 6] = [b'V', b'U', b'X', b'G', 0x01, 0x00];

const VUX_GS2D_HEADER_BYTES: usize = 48;
const VUX_GS2D_RECORD_BYTES: usize = 72;
const MAX_IMAGE_PIXELS: usize = 16 * 1024 * 1024;
const LOSSLESS_PSNR_DB: f64 = 120.0;

/// Analytical 2D Gaussian Splat Image Asset (`.vux-gs2d`).
#[derive(Debug, Clone, PartialEq)]
pub struct VuxGs2dAsset {
    pub width: u32,
    pub height: u32,
    pub bg_linear: [f64; 3],
    pub splats: Vec<GaussianSplat2D>,
}

impl VuxGs2dAsset {
    /// Serializes this asset into `.vux-gs2d` (`"VUXG\x01\x00"`) binary wire format.
    pub fn to_bytes(&self) -> Result<Vec<u8>, VuxError> {
        serialize_vux_gs2d(self)
    }

    /// Deserializes a `.vux-gs2d` binary stream, enforcing `DecodeBudget`.
    pub fn from_bytes(bytes: &[u8], budget: DecodeBudget) -> Result<Self, VuxError> {
        deserialize_vux_gs2d(bytes, budget)
    }

    /// Reconstructs RGBA8 pixels and computes 3-channel sRGB PSNR (in dB) against `reference_rgba`.
    pub fn compute_psnr_db(&self, reference_rgba: &[u8]) -> Result<f64, VuxError> {
        let recon = decode_vux_gs2d_rgba8(self)?;
        compute_psnr_rgba8(reference_rgba, &recon)
    }
}

/// Computes deterministic RGB PSNR (dB) between two equal-length RGBA8 buffers.
pub fn compute_psnr_rgba8(reference_rgba: &[u8], reconstructed_rgba: &[u8]) -> Result<f64, VuxError> {
    if reference_rgba.len() != reconstructed_rgba.len()
        || reference_rgba.is_empty()
        || !reference_rgba.len().is_multiple_of(4)
    {
        return Err(VuxError::InvalidDimension);
    }
    let pixels = reference_rgba.len() / 4;
    let mut sq_err = 0.0f64;
    for i in 0..pixels {
        let off = i * 4;
        for ch in 0..3 {
            let d = (reference_rgba[off + ch] as f64) - (reconstructed_rgba[off + ch] as f64);
            sq_err += d * d;
        }
    }
    let mse = sq_err / ((pixels as f64) * 3.0);
    if mse <= 1.0e-12 {
        Ok(LOSSLESS_PSNR_DB)
    } else {
        let log10_ratio = ln_f64((255.0 * 255.0) / mse) / ln_f64(10.0);
        Ok((10.0 * log10_ratio).min(LOSSLESS_PSNR_DB))
    }
}

/// Fits an RGBA8 image into at most `max_splats` analytical 2D Gaussians (`GaussianSplat2D`)
/// using deterministic progressive seeding + analytical sRGB-loss Adam optimization.
pub fn encode_vux_gs2d(
    rgba: &[u8],
    width: u32,
    height: u32,
    max_splats: usize,
    iters: usize,
) -> Result<VuxGs2dAsset, VuxError> {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || max_splats == 0 {
        return Err(VuxError::InvalidDimension);
    }
    let pixels = w
        .checked_mul(h)
        .ok_or(VuxError::ResourceLimitExceeded {
            limit: MAX_IMAGE_PIXELS,
            requested: usize::MAX,
        })?;
    if pixels > MAX_IMAGE_PIXELS {
        return Err(VuxError::ResourceLimitExceeded {
            limit: MAX_IMAGE_PIXELS,
            requested: pixels,
        });
    }
    let expected_bytes = pixels.checked_mul(4).ok_or(VuxError::InvalidDimension)?;
    if rgba.len() != expected_bytes {
        return Err(VuxError::InvalidDimension);
    }

    let mut target_lin = Vec::with_capacity(pixels);
    let mut target_srgb = Vec::with_capacity(pixels);
    let mut min_lin = [1.0f64; 3];
    for i in 0..pixels {
        let off = i * 4;
        let px = Srgb8::new(rgba[off], rgba[off + 1], rgba[off + 2], rgba[off + 3]);
        let lin = srgb8_to_linear_srgb(px);
        let l_arr = [lin.r, lin.g, lin.b];
        for ch in 0..3 {
            if l_arr[ch] < min_lin[ch] {
                min_lin[ch] = l_arr[ch];
            }
        }
        target_lin.push(l_arr);
        target_srgb.push([
            (px.r as f64) / 255.0,
            (px.g as f64) / 255.0,
            (px.b as f64) / 255.0,
        ]);
    }

    let mut bg_linear = [
        min_lin[0].clamp(0.0, 0.95),
        min_lin[1].clamp(0.0, 0.95),
        min_lin[2].clamp(0.0, 0.95),
    ];

    // Check if image is already constant.
    let mut max_diff = 0.0f64;
    for t in &target_lin {
        for ch in 0..3 {
            let d = abs_f64(t[ch] - bg_linear[ch]);
            if d > max_diff {
                max_diff = d;
            }
        }
    }
    if max_diff <= 1.0e-7 {
        return Ok(VuxGs2dAsset {
            width,
            height,
            bg_linear,
            splats: Vec::new(),
        });
    }

    let k_target = max_splats;
    // Stage schedule: 3 progressive stages if iters >= 30 and k_target >= 8.
    let (k_init, stage_iters) = if iters >= 30 && k_target >= 8 {
        let k0 = ((k_target * 5) / 8).max(4).min(k_target);
        let s1 = (iters * 30) / 100;
        let s2 = (iters * 30) / 100;
        let s3 = iters.saturating_sub(s1 + s2);
        (k0, [s1.max(1), s2.max(1), s3.max(1)])
    } else {
        (k_target, [iters, 0, 0])
    };

    let mut opt = OptState::new(w, h, bg_linear, k_target);
    opt.seed_stratified_grid(&target_lin, k_init);

    let mut pred_lin = vec![[0.0f64; 3]; pixels];
    let mut grad_lin = vec![[0.0f64; 3]; pixels];

    let total_iters = stage_iters[0] + stage_iters[1] + stage_iters[2];
    let mut global_step = 0usize;

    // Stage 1
    for _ in 0..stage_iters[0] {
        global_step += 1;
        opt.step_adam(
            &target_srgb,
            &mut pred_lin,
            &mut grad_lin,
            global_step,
            total_iters.max(1),
        );
    }

    // Stage 2: seed half of remaining splat budget at highest positive-residual pixels.
    if stage_iters[1] > 0 && opt.params.len() < k_target {
        let add_1 = ((k_target - opt.params.len()) / 2).max(1);
        opt.seed_residual_peaks(&target_lin, &mut pred_lin, add_1);
        for _ in 0..stage_iters[1] {
            global_step += 1;
            opt.step_adam(
                &target_srgb,
                &mut pred_lin,
                &mut grad_lin,
                global_step,
                total_iters.max(1),
            );
        }
    }

    // Stage 3: fill remaining splat budget at highest positive-residual pixels.
    if stage_iters[2] > 0 && opt.params.len() < k_target {
        let add_2 = k_target - opt.params.len();
        opt.seed_residual_peaks(&target_lin, &mut pred_lin, add_2);
        for _ in 0..stage_iters[2] {
            global_step += 1;
            opt.step_adam(
                &target_srgb,
                &mut pred_lin,
                &mut grad_lin,
                global_step,
                total_iters.max(1),
            );
        }
    }

    bg_linear = opt.bg_linear;
    let mut splats = Vec::with_capacity(opt.params.len());
    for p in &opt.params {
        let [ar, ag, ab] = p.amp;
        let max_c = ar.max(ag).max(ab);
        if max_c <= 1.0e-7 {
            continue;
        }
        let opacity = max_c.clamp(0.0, 1.0);
        let inv_op = 1.0 / opacity;
        let rgb = vux_math::LinearRgb::new(
            (ar * inv_op).clamp(0.0, 1.0),
            (ag * inv_op).clamp(0.0, 1.0),
            (ab * inv_op).clamp(0.0, 1.0),
        );
        let color = linear_rgb_to_oklch(rgb, 1.0)?;
        let (cxx, cxy, cyy) = p.inv_cov();
        let splat = GaussianSplat2D::new_checked(
            Vec2::new(p.cx, p.cy),
            [cxx, cxy, cyy],
            opacity,
            color,
        )?;
        splats.push(splat);
    }

    Ok(VuxGs2dAsset {
        width,
        height,
        bg_linear,
        splats,
    })
}

/// Evaluates an analytical `VuxGs2dAsset` into an RGBA8 pixel buffer via order-independent
/// accumulated 2D Gaussian summation.
pub fn decode_vux_gs2d_rgba8(asset: &VuxGs2dAsset) -> Result<Vec<u8>, VuxError> {
    let w = asset.width as usize;
    let h = asset.height as usize;
    if w == 0 || h == 0 {
        return Err(VuxError::InvalidDimension);
    }
    let pixels = w
        .checked_mul(h)
        .ok_or(VuxError::ResourceLimitExceeded {
            limit: MAX_IMAGE_PIXELS,
            requested: usize::MAX,
        })?;
    if pixels > MAX_IMAGE_PIXELS {
        return Err(VuxError::ResourceLimitExceeded {
            limit: MAX_IMAGE_PIXELS,
            requested: pixels,
        });
    }
    for &b in &asset.bg_linear {
        if !b.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
    }

    let mut accum = vec![asset.bg_linear; pixels];
    for s in &asset.splats {
        let [cxx, cxy, cyy] = s.inv_cov_upper;
        let det = cxx * cyy - cxy * cxy;
        if !det.is_finite() || cxx <= 0.0 || cyy <= 0.0 || det <= 0.0 {
            return Err(VuxError::SingularTransform);
        }
        if !s.opacity.is_finite() || !(0.0..=1.0).contains(&s.opacity) {
            return Err(VuxError::InvalidDimension);
        }
        let rgb = oklch_to_linear_rgb(s.color)?;

        let inv_det = 1.0 / det;
        let rx = 3.0 * sqrt_f64((cyy * inv_det).max(0.0));
        let ry = 3.0 * sqrt_f64((cxx * inv_det).max(0.0));
        let x0 = (floor_f64(s.center.x - rx - 0.5) as isize).clamp(0, w as isize) as usize;
        let x1 = (ceil_f64(s.center.x + rx - 0.5) as isize + 1).clamp(0, w as isize) as usize;
        let y0 = (floor_f64(s.center.y - ry - 0.5) as isize).clamp(0, h as isize) as usize;
        let y1 = (ceil_f64(s.center.y + ry - 0.5) as isize + 1).clamp(0, h as isize) as usize;

        for py in y0..y1 {
            let fy = (py as f64) + 0.5;
            for px in x0..x1 {
                let fx = (px as f64) + 0.5;
                let w_val = s.eval_weight(Vec2::new(fx, fy));
                if w_val > 0.0 {
                    let slot = &mut accum[py * w + px];
                    slot[0] += w_val * rgb.r;
                    slot[1] += w_val * rgb.g;
                    slot[2] += w_val * rgb.b;
                }
            }
        }
    }

    let mut rgba = Vec::with_capacity(pixels * 4);
    for lin in accum {
        let srgb = linear_srgb_to_srgb8(LinearRgba::new(
            lin[0].clamp(0.0, 1.0),
            lin[1].clamp(0.0, 1.0),
            lin[2].clamp(0.0, 1.0),
            1.0,
        ));
        rgba.push(srgb.r);
        rgba.push(srgb.g);
        rgba.push(srgb.b);
        rgba.push(255);
    }
    Ok(rgba)
}

/// Serializes `VuxGs2dAsset` into `.vux-gs2d` (`"VUXG\x01\x00"`) checksummed binary format.
pub fn serialize_vux_gs2d(asset: &VuxGs2dAsset) -> Result<Vec<u8>, VuxError> {
    if asset.width == 0 || asset.height == 0 {
        return Err(VuxError::InvalidDimension);
    }
    for &b in &asset.bg_linear {
        if !b.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
    }
    let count = u32::try_from(asset.splats.len()).map_err(|_| VuxError::ResourceLimitExceeded {
        limit: u32::MAX as usize,
        requested: asset.splats.len(),
    })?;

    let total_len = VUX_GS2D_HEADER_BYTES + asset.splats.len() * VUX_GS2D_RECORD_BYTES + 4;
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&VUX_GS2D_MAGIC_VERSION);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&asset.width.to_le_bytes());
    out.extend_from_slice(&asset.height.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    for &b in &asset.bg_linear {
        out.extend_from_slice(&b.to_le_bytes());
    }
    let hcrc = crc32_ieee(&out[0..44]);
    out.extend_from_slice(&hcrc.to_le_bytes());

    for s in &asset.splats {
        s.center.require_finite()?;
        let [cxx, cxy, cyy] = s.inv_cov_upper;
        if !cxx.is_finite()
            || !cxy.is_finite()
            || !cyy.is_finite()
            || !s.opacity.is_finite()
        {
            return Err(VuxError::NonFiniteInput);
        }
        if cxx <= 0.0 || cyy <= 0.0 || cxx * cyy <= cxy * cxy {
            return Err(VuxError::SingularTransform);
        }
        if !(0.0..=1.0).contains(&s.opacity) {
            return Err(VuxError::InvalidDimension);
        }
        s.color.require_finite()?;
        for v in [
            s.center.x,
            s.center.y,
            cxx,
            cxy,
            cyy,
            s.opacity,
            s.color.l,
            s.color.c,
            s.color.h,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }

    let pcrc = crc32_ieee(&out);
    out.extend_from_slice(&pcrc.to_le_bytes());
    Ok(out)
}

/// Deserializes `.vux-gs2d` (`"VUXG\x01\x00"`) validating CRCs, finiteness, SPD, and `DecodeBudget`.
pub fn deserialize_vux_gs2d(bytes: &[u8], budget: DecodeBudget) -> Result<VuxGs2dAsset, VuxError> {
    if bytes.len() < VUX_GS2D_HEADER_BYTES + 4 {
        return Err(VuxError::InvalidFormat);
    }
    if bytes[0..6] != VUX_GS2D_MAGIC_VERSION {
        return Err(VuxError::InvalidFormat);
    }
    let hcrc = u32::from_le_bytes([bytes[44], bytes[45], bytes[46], bytes[47]]);
    if crc32_ieee(&bytes[0..44]) != hcrc {
        return Err(VuxError::ChecksumMismatch);
    }

    let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
    if flags != 0 {
        return Err(VuxError::UnsupportedFlags(flags));
    }
    let width = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let height = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    let count = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
    if width == 0 || height == 0 {
        return Err(VuxError::InvalidDimension);
    }
    if count > budget.max_records {
        return Err(VuxError::ResourceLimitExceeded {
            limit: budget.max_records,
            requested: count,
        });
    }
    let est_alloc = count
        .checked_mul(core::mem::size_of::<GaussianSplat2D>())
        .ok_or(VuxError::ResourceLimitExceeded {
            limit: budget.max_alloc_bytes,
            requested: usize::MAX,
        })?;
    if est_alloc > budget.max_alloc_bytes {
        return Err(VuxError::ResourceLimitExceeded {
            limit: budget.max_alloc_bytes,
            requested: est_alloc,
        });
    }

    let expected_len = VUX_GS2D_HEADER_BYTES
        .checked_add(
            count
                .checked_mul(VUX_GS2D_RECORD_BYTES)
                .ok_or(VuxError::CorruptStream)?,
        )
        .and_then(|v| v.checked_add(4))
        .ok_or(VuxError::CorruptStream)?;
    if bytes.len() != expected_len {
        return Err(VuxError::CorruptStream);
    }

    let payload_end = bytes.len() - 4;
    let pcrc = u32::from_le_bytes([
        bytes[payload_end],
        bytes[payload_end + 1],
        bytes[payload_end + 2],
        bytes[payload_end + 3],
    ]);
    if crc32_ieee(&bytes[0..payload_end]) != pcrc {
        return Err(VuxError::ChecksumMismatch);
    }

    let read_f64 = |off: usize| -> f64 {
        f64::from_le_bytes([
            bytes[off],
            bytes[off + 1],
            bytes[off + 2],
            bytes[off + 3],
            bytes[off + 4],
            bytes[off + 5],
            bytes[off + 6],
            bytes[off + 7],
        ])
    };

    let bg_linear = [read_f64(20), read_f64(28), read_f64(36)];
    for &b in &bg_linear {
        if !b.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
    }

    let mut splats = Vec::with_capacity(count);
    for i in 0..count {
        let base = VUX_GS2D_HEADER_BYTES + i * VUX_GS2D_RECORD_BYTES;
        let cx = read_f64(base);
        let cy = read_f64(base + 8);
        let cxx = read_f64(base + 16);
        let cxy = read_f64(base + 24);
        let cyy = read_f64(base + 32);
        let opacity = read_f64(base + 40);
        let l = read_f64(base + 48);
        let c = read_f64(base + 56);
        let h = read_f64(base + 64);
        let splat = GaussianSplat2D::new_checked(
            Vec2::new(cx, cy),
            [cxx, cxy, cyy],
            opacity,
            vux_math::OklchColor::new(l, c, h, 1.0),
        )?;
        splats.push(splat);
    }

    Ok(VuxGs2dAsset {
        width,
        height,
        bg_linear,
        splats,
    })
}

// ============================================================================
// Deterministic Cholesky-2DGS Optimizer
// ============================================================================

#[derive(Clone, Copy)]
struct SplatParam {
    cx: f64,
    cy: f64,
    /// Log Cholesky diagonal `l00 = exp(a0)`.
    a0: f64,
    /// Off-diagonal Cholesky `l10 = a1`.
    a1: f64,
    /// Log Cholesky diagonal `l11 = exp(a2)`.
    a2: f64,
    /// Premultiplied linear RGB amplitude in `[0, 1]^3`.
    amp: [f64; 3],
}

impl SplatParam {
    #[inline]
    fn inv_cov(&self) -> (f64, f64, f64) {
        let l00 = exp_f64(self.a0);
        let l11 = exp_f64(self.a2);
        let l10 = self.a1;
        let cxx = l00 * l00;
        let cxy = l00 * l10;
        let cyy = l10 * l10 + l11 * l11;
        (cxx, cxy, cyy)
    }
}

#[derive(Clone, Copy, Default)]
struct AdamMoment {
    m: [f64; 8],
    v: [f64; 8],
}

struct OptState {
    w: usize,
    h: usize,
    bg_linear: [f64; 3],
    bg_m: [f64; 3],
    bg_v: [f64; 3],
    params: Vec<SplatParam>,
    moments: Vec<AdamMoment>,
}

impl OptState {
    fn new(w: usize, h: usize, bg_linear: [f64; 3], max_splats: usize) -> Self {
        Self {
            w,
            h,
            bg_linear,
            bg_m: [0.0; 3],
            bg_v: [0.0; 3],
            params: Vec::with_capacity(max_splats),
            moments: Vec::with_capacity(max_splats),
        }
    }

    fn seed_stratified_grid(&mut self, target_lin: &[[f64; 3]], count: usize) {
        let wf = self.w as f64;
        let hf = self.h as f64;
        let aspect = wf / hf;
        let cols = (round_ties_even_f64(sqrt_f64((count as f64) * aspect)) as usize)
            .clamp(1, count);
        let rows = count.div_ceil(cols).max(1);

        let dx = wf / (cols as f64);
        let dy = hf / (rows as f64);
        let sigma_x = (0.72 * dx).clamp(0.38, wf * 0.5);
        let sigma_y = (0.72 * dy).clamp(0.38, hf * 0.5);
        let a0 = ln_f64(1.0 / sigma_x).clamp(-4.0, 1.5);
        let a2 = ln_f64(1.0 / sigma_y).clamp(-4.0, 1.5);

        let mut seeded = 0usize;
        for gy in 0..rows {
            for gx in 0..cols {
                if seeded >= count {
                    break;
                }
                // Stagger alternating rows slightly for isotropic hexagonal coverage.
                let stagger = if (gy & 1) == 1 && cols > 2 { 0.25 * dx } else { 0.0 };
                let cx = (((gx as f64) + 0.5) * dx + stagger).clamp(0.5, wf - 0.5);
                let cy = (((gy as f64) + 0.5) * dy).clamp(0.5, hf - 0.5);
                let px = (floor_f64(cx) as usize).min(self.w - 1);
                let py = (floor_f64(cy) as usize).min(self.h - 1);
                let tgt = target_lin[py * self.w + px];
                self.params.push(SplatParam {
                    cx,
                    cy,
                    a0,
                    a1: 0.0,
                    a2,
                    amp: [
                        (tgt[0] - self.bg_linear[0]).clamp(0.0, 1.0),
                        (tgt[1] - self.bg_linear[1]).clamp(0.0, 1.0),
                        (tgt[2] - self.bg_linear[2]).clamp(0.0, 1.0),
                    ],
                });
                self.moments.push(AdamMoment::default());
                seeded += 1;
            }
        }

        // Normalize initial amplitudes by local Gaussian overlap sum so initial brightness matches target.
        let mut w_sum = vec![0.0f64; self.w * self.h];
        for p in &self.params {
            let l00 = exp_f64(p.a0);
            let l11 = exp_f64(p.a2);
            let rx = 3.0 / l00;
            let ry = 3.0 / l11;
            let x0 = (floor_f64(p.cx - rx - 0.5) as isize).clamp(0, self.w as isize) as usize;
            let x1 = (ceil_f64(p.cx + rx - 0.5) as isize + 1).clamp(0, self.w as isize) as usize;
            let y0 = (floor_f64(p.cy - ry - 0.5) as isize).clamp(0, self.h as isize) as usize;
            let y1 = (ceil_f64(p.cy + ry - 0.5) as isize + 1).clamp(0, self.h as isize) as usize;
            for py in y0..y1 {
                let fy = (py as f64) + 0.5;
                let dy_p = fy - p.cy;
                let v = l11 * dy_p;
                for px in x0..x1 {
                    let fx = (px as f64) + 0.5;
                    let dx_p = fx - p.cx;
                    let u = l00 * dx_p + p.a1 * dy_p;
                    let q = 0.5 * (u * u + v * v);
                    if q <= 4.5 {
                        w_sum[py * self.w + px] += exp_f64(-q);
                    }
                }
            }
        }
        for p in &mut self.params {
            let px = (floor_f64(p.cx) as usize).min(self.w - 1);
            let py = (floor_f64(p.cy) as usize).min(self.h - 1);
            let div = w_sum[py * self.w + px].max(1.0);
            for ch in 0..3 {
                p.amp[ch] = (p.amp[ch] / div).clamp(0.0, 1.0);
            }
        }
    }

    fn seed_residual_peaks(
        &mut self,
        target_lin: &[[f64; 3]],
        pred_lin: &mut [[f64; 3]],
        add_count: usize,
    ) {
        if add_count == 0 {
            return;
        }
        self.eval_forward(pred_lin);

        let pixels = self.w * self.h;
        let mut ranked: Vec<(f64, usize)> = Vec::with_capacity(pixels);
        for (idx, (&tgt, &pred)) in target_lin.iter().zip(pred_lin.iter()).enumerate() {
            let mut pos_err = 0.0f64;
            let mut abs_err = 0.0f64;
            for ch in 0..3 {
                let diff = tgt[ch] - pred[ch];
                if diff > 0.0 {
                    pos_err += diff * diff;
                }
                abs_err += diff * diff;
            }
            // Prefer positive residual pixels first so additive Gaussians reduce error immediately.
            let score = pos_err + 0.1 * abs_err;
            ranked.push((score, idx));
        }
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let sigma_new = if pixels <= 4096 {
            0.46
        } else {
            let spacing = sqrt_f64((pixels as f64) / ((self.params.len() + add_count).max(1) as f64));
            (0.55 * spacing).clamp(0.46, 3.0)
        };
        let a_new = ln_f64(1.0 / sigma_new).clamp(-4.0, 1.5);

        for &(_, pix_idx) in ranked.iter().take(add_count) {
            let py = pix_idx / self.w;
            let px = pix_idx % self.w;
            let tgt = target_lin[pix_idx];
            let pred = pred_lin[pix_idx];
            let amp = [
                (tgt[0] - pred[0]).clamp(0.02, 1.0),
                (tgt[1] - pred[1]).clamp(0.02, 1.0),
                (tgt[2] - pred[2]).clamp(0.02, 1.0),
            ];
            self.params.push(SplatParam {
                cx: (px as f64) + 0.5,
                cy: (py as f64) + 0.5,
                a0: a_new,
                a1: 0.0,
                a2: a_new,
                amp,
            });
            self.moments.push(AdamMoment::default());
        }
    }

    fn eval_forward(&self, pred_lin: &mut [[f64; 3]]) {
        for slot in pred_lin.iter_mut() {
            *slot = self.bg_linear;
        }
        for p in &self.params {
            let l00 = exp_f64(p.a0);
            let l11 = exp_f64(p.a2);
            let l10 = p.a1;
            let cxx = l00 * l00;
            let cyy = l10 * l10 + l11 * l11;
            let inv_det = 1.0 / (cxx * l11 * l11);
            let rx = 3.0 * sqrt_f64((cyy * inv_det).max(0.0));
            let ry = 3.0 * sqrt_f64((cxx * inv_det).max(0.0));

            let x0 = (floor_f64(p.cx - rx - 0.5) as isize).clamp(0, self.w as isize) as usize;
            let x1 = (ceil_f64(p.cx + rx - 0.5) as isize + 1).clamp(0, self.w as isize) as usize;
            let y0 = (floor_f64(p.cy - ry - 0.5) as isize).clamp(0, self.h as isize) as usize;
            let y1 = (ceil_f64(p.cy + ry - 0.5) as isize + 1).clamp(0, self.h as isize) as usize;

            for py in y0..y1 {
                let fy = (py as f64) + 0.5;
                let dy = fy - p.cy;
                let v = l11 * dy;
                for px in x0..x1 {
                    let fx = (px as f64) + 0.5;
                    let dx = fx - p.cx;
                    let u = l00 * dx + l10 * dy;
                    let q = 0.5 * (u * u + v * v);
                    if q <= 4.5 {
                        let g = exp_f64(-q);
                        let slot = &mut pred_lin[py * self.w + px];
                        slot[0] += g * p.amp[0];
                        slot[1] += g * p.amp[1];
                        slot[2] += g * p.amp[2];
                    }
                }
            }
        }
    }

    fn step_adam(
        &mut self,
        target_srgb: &[[f64; 3]],
        pred_lin: &mut [[f64; 3]],
        grad_lin: &mut [[f64; 3]],
        step: usize,
        total_steps: usize,
    ) {
        self.eval_forward(pred_lin);

        let pixels = self.w * self.h;
        let mut grad_bg = [0.0f64; 3];
        for i in 0..pixels {
            let pred = pred_lin[i];
            let tgt = target_srgb[i];
            let mut gl = [0.0f64; 3];
            for ch in 0..3 {
                let (s_val, ds_du) = linear_to_srgb_with_deriv(pred[ch]);
                let err = s_val - tgt[ch];
                let g = err * ds_du;
                gl[ch] = g;
                grad_bg[ch] += g;
            }
            grad_lin[i] = gl;
        }

        // Cosine decay schedule from 1.0 -> 0.15
        let t_frac = (step as f64) / (total_steps.max(1) as f64);
        let lr_scale = 0.15 + 0.85 * 0.5 * (1.0 + vux_math::det_f64::cos_f64(vux_math::PI * t_frac));

        const BETA1: f64 = 0.9;
        const BETA2: f64 = 0.999;
        const EPS: f64 = 1.0e-8;
        let bc1 = 1.0 - pow_f64(BETA1, step as f64);
        let bc2 = 1.0 - pow_f64(BETA2, step as f64);

        // Update background color
        let inv_pix = 1.0 / (pixels as f64);
        let lr_bg = 0.015 * lr_scale;
        for (ch, &g_raw) in grad_bg.iter().enumerate() {
            let g = g_raw * inv_pix;
            self.bg_m[ch] = BETA1 * self.bg_m[ch] + (1.0 - BETA1) * g;
            self.bg_v[ch] = BETA2 * self.bg_v[ch] + (1.0 - BETA2) * g * g;
            let m_hat = self.bg_m[ch] / bc1;
            let v_hat = self.bg_v[ch] / bc2;
            self.bg_linear[ch] =
                (self.bg_linear[ch] - lr_bg * m_hat / (sqrt_f64(v_hat) + EPS)).clamp(0.0, 1.0);
        }

        let wf = self.w as f64;
        let hf = self.h as f64;
        let lrs = [
            0.09 * lr_scale, // cx
            0.09 * lr_scale, // cy
            0.07 * lr_scale, // a0
            0.07 * lr_scale, // a1
            0.07 * lr_scale, // a2
            0.06 * lr_scale, // amp[0]
            0.06 * lr_scale, // amp[1]
            0.06 * lr_scale, // amp[2]
        ];

        for (p, mom) in self.params.iter_mut().zip(self.moments.iter_mut()) {
            let l00 = exp_f64(p.a0);
            let l11 = exp_f64(p.a2);
            let l10 = p.a1;
            let cxx = l00 * l00;
            let cyy = l10 * l10 + l11 * l11;
            let inv_det = 1.0 / (cxx * l11 * l11);
            let rx = 3.0 * sqrt_f64((cyy * inv_det).max(0.0));
            let ry = 3.0 * sqrt_f64((cxx * inv_det).max(0.0));

            let x0 = (floor_f64(p.cx - rx - 0.5) as isize).clamp(0, self.w as isize) as usize;
            let x1 = (ceil_f64(p.cx + rx - 0.5) as isize + 1).clamp(0, self.w as isize) as usize;
            let y0 = (floor_f64(p.cy - ry - 0.5) as isize).clamp(0, self.h as isize) as usize;
            let y1 = (ceil_f64(p.cy + ry - 0.5) as isize + 1).clamp(0, self.h as isize) as usize;

            let mut grad = [0.0f64; 8];
            for py in y0..y1 {
                let fy = (py as f64) + 0.5;
                let dy = fy - p.cy;
                let v = l11 * dy;
                for px in x0..x1 {
                    let fx = (px as f64) + 0.5;
                    let dx = fx - p.cx;
                    let u = l00 * dx + l10 * dy;
                    let q = 0.5 * (u * u + v * v);
                    if q <= 4.5 {
                        let g = exp_f64(-q);
                        let gl = grad_lin[py * self.w + px];
                        grad[5] += g * gl[0];
                        grad[6] += g * gl[1];
                        grad[7] += g * gl[2];

                        let dl_dg = p.amp[0] * gl[0] + p.amp[1] * gl[1] + p.amp[2] * gl[2];
                        let dl_dq = -g * dl_dg;
                        grad[0] += dl_dq * (-u * l00);
                        grad[1] += dl_dq * (-(u * l10 + v * l11));
                        grad[2] += dl_dq * (u * l00 * dx);
                        grad[3] += dl_dq * (u * dy);
                        grad[4] += dl_dq * (v * v);
                    }
                }
            }

            let mut vals = [
                p.cx, p.cy, p.a0, p.a1, p.a2, p.amp[0], p.amp[1], p.amp[2],
            ];
            for j in 0..8 {
                let g = grad[j];
                mom.m[j] = BETA1 * mom.m[j] + (1.0 - BETA1) * g;
                mom.v[j] = BETA2 * mom.v[j] + (1.0 - BETA2) * g * g;
                let m_hat = mom.m[j] / bc1;
                let v_hat = mom.v[j] / bc2;
                vals[j] -= lrs[j] * m_hat / (sqrt_f64(v_hat) + EPS);
            }

            p.cx = vals[0].clamp(0.0, wf);
            p.cy = vals[1].clamp(0.0, hf);
            p.a0 = vals[2].clamp(-4.0, 1.65);
            p.a1 = vals[3].clamp(-5.0, 5.0);
            p.a2 = vals[4].clamp(-4.0, 1.65);
            p.amp[0] = vals[5].clamp(0.0, 1.0);
            p.amp[1] = vals[6].clamp(0.0, 1.0);
            p.amp[2] = vals[7].clamp(0.0, 1.0);
        }
    }
}

#[inline]
fn linear_to_srgb_with_deriv(u: f64) -> (f64, f64) {
    if u <= 0.003_130_8 {
        (12.92 * u, 12.92)
    } else if u >= 1.0 {
        (1.0 + 0.5 * (u - 1.0), 0.5)
    } else {
        let s = linear_to_srgb_channel(u);
        let ds = (1.055 / 2.4) * pow_f64(u, (1.0 / 2.4) - 1.0);
        (s, ds.min(12.92))
    }
}
