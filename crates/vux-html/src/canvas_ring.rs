//! Watermark-compacted bounded Command-Ring `<canvas>` (`VuxEquationCanvas`, `VUX-SPEC-03` §3.4.1,
//! `DEF-P2-07` & `DEF-P3-06`).
//!
//! Guarantees:
//! - Hard command ceiling `C_MAX = 65_536` pre-allocated once (`Delta RAM == 0` over 10,000+ frames).
//! - `O(1)` full-viewport `clear_rect(...) -> Result<(), VuxError>` (zero reallocation, zero shrink).
//! - 2-stage ring compaction on saturation: (1) opaque spatial occlusion culling, followed by
//!   (2) `<= 0.75 * C_MAX` FIFO watermark compaction emitting `VuxWarningCode::CanvasRingEviction`.
//! - Zero persistent raster pixel buffers: `get_image_data_analytical` evaluates primitives on demand;
//!   raw pixel mutations are rejected deterministically via `VuxWarningCode::PixelMutationRejected`.

use alloc::vec;
use alloc::vec::Vec;

use vux_math::{
    Aabb3D, OklchColor, PaintStyle, PrimitiveGeom, RenderPrimitive, Srgb8, Transform3D, Vec2,
    VuxDiagnostic, VuxError, VuxWarningCode, abs_f64, linear_srgb_to_srgb8,
    oklch_to_linear_srgb_clamped, require_finite, sdf_rounded_rect_2d_f64,
};

/// Default bounded `<canvas>` command ring capacity (`C_MAX = 65,536`).
pub const CANVAS_RING_DEFAULT_CAP: usize = 65_536;

/// Watermark compaction numerator (`0.75 = 3 / 4`).
pub const CANVAS_RING_WATERMARK_NUM: usize = 3;

/// Watermark compaction denominator (`0.75 = 3 / 4`).
pub const CANVAS_RING_WATERMARK_DEN: usize = 4;

/// Maximum analytical `get_image_data_analytical` output buffer budget (64 MiB).
const MAX_ANALYTICAL_READBACK_BYTES: usize = 64 * 1024 * 1024;

/// Bounded Command-Ring `<canvas>` equation accumulator (`VUX-SPEC-03` §3.4.1).
#[derive(Debug, Clone, PartialEq)]
pub struct VuxEquationCanvas {
    pub cap: usize,
    pub viewport: [f64; 2],
    pub commands: Vec<RenderPrimitive>,
    pub eviction_count: u64,
    pub compaction_count: u64,
    pub node_id: u32,
}

impl VuxEquationCanvas {
    /// Creates a new `VuxEquationCanvas` with default cap `C_MAX = 65_536`,
    /// pre-allocating its exact command ring so steady-state drawing incurs `Delta RAM == 0`.
    pub fn new(width: f64, height: f64) -> Result<Self, VuxError> {
        Self::with_capacity(width, height, CANVAS_RING_DEFAULT_CAP, 0)
    }

    /// Creates a `VuxEquationCanvas` with an explicit positive ring capacity `cap` and `node_id`.
    pub fn with_capacity(
        width: f64,
        height: f64,
        cap: usize,
        node_id: u32,
    ) -> Result<Self, VuxError> {
        require_finite(width)?;
        require_finite(height)?;
        if width < 0.0 || height < 0.0 || cap == 0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(Self {
            cap,
            viewport: [width, height],
            commands: Vec::with_capacity(cap),
            eviction_count: 0,
            compaction_count: 0,
            node_id,
        })
    }

    /// Target occupancy ceiling after watermark compaction (`<= 0.75 * cap`, at most `cap - 1`).
    ///
    /// Uses exact overflow-free quotient/remainder arithmetic (`DEF-RT-2A-12`) so large capacities
    /// never overflow `usize`.
    #[inline]
    pub const fn watermark_target(&self) -> usize {
        let q = self.cap / CANVAS_RING_WATERMARK_DEN;
        let r = self.cap % CANVAS_RING_WATERMARK_DEN;
        let target = q
            .saturating_mul(CANVAS_RING_WATERMARK_NUM)
            .saturating_add((r * CANVAS_RING_WATERMARK_NUM) / CANVAS_RING_WATERMARK_DEN);
        if target >= self.cap {
            self.cap.saturating_sub(1)
        } else {
            target
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.commands.capacity()
    }

    /// Clears commands inside `[x, x + w] x [y, y + h]`.
    ///
    /// Full-viewport clears execute in exact `O(1)` time (`commands.clear()`) with zero heap
    /// reallocation (`Delta RAM == 0`). Rejects non-finite inputs or negative extents cleanly.
    pub fn clear_rect(&mut self, x: f64, y: f64, w: f64, h: f64) -> Result<(), VuxError> {
        require_finite(x)?;
        require_finite(y)?;
        require_finite(w)?;
        require_finite(h)?;
        if w < 0.0 || h < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        if w == 0.0 || h == 0.0 {
            return Ok(());
        }

        let x1 = x + w;
        let y1 = y + h;
        require_finite(x1)?;
        require_finite(y1)?;

        // Fast O(1) full-viewport ring reset (zero reallocation!)
        if x <= 0.0 && y <= 0.0 && x1 >= self.viewport[0] && y1 >= self.viewport[1] {
            self.commands.clear();
            return Ok(());
        }

        // Partial clear: remove primitives whose 2D AABB is strictly enclosed by the clear rect
        self.commands.retain(|prim| {
            !(prim.aabb.min.x >= x
                && prim.aabb.max.x <= x1
                && prim.aabb.min.y >= y
                && prim.aabb.max.y <= y1)
        });
        Ok(())
    }

    /// Appends a vector primitive into the bounded command ring.
    ///
    /// If the ring is at capacity (`len >= cap`), automatically triggers `compact(diag)` first
    /// so `commands.capacity()` never grows beyond `cap`.
    pub fn push_primitive(&mut self, prim: RenderPrimitive, diag: &mut Vec<VuxDiagnostic>) {
        if self.commands.len() >= self.cap {
            self.compact(diag);
        }
        // Guard for cap == 1 degenerate ring where watermark_target == 0
        if self.commands.len() < self.cap {
            self.commands.push(prim);
        }
    }

    /// Executes 2-stage bounded ring compaction (`DEF-P2-07`):
    /// 1. Stage 1: Back-to-front opaque spatial occlusion culling (discards earlier primitives
    ///    strictly enclosed by a later opaque solid rectangle/slab).
    /// 2. Stage 2: If post-cull occupancy remains `> 0.75 * cap`, evicts the oldest FIFO commands
    ///    down to `watermark_target()` in place and emits `VuxWarningCode::CanvasRingEviction`.
    pub fn compact(&mut self, diag: &mut Vec<VuxDiagnostic>) {
        self.compaction_count = self.compaction_count.saturating_add(1);

        // Stage 1: Opaque spatial occlusion culling (bounded occluder list avoids O(N^2) blowup).
        const MAX_TRACKED_OCCLUDERS: usize = 32;
        let mut occluders: [Aabb3D; MAX_TRACKED_OCCLUDERS] = [Aabb3D {
            min: vux_math::Vec3::ZERO,
            max: vux_math::Vec3::ZERO,
        }; MAX_TRACKED_OCCLUDERS];
        let mut occ_len = 0usize;

        let n = self.commands.len();
        let mut keep = vec![true; n];
        let mut culled_count = 0usize;

        for idx in (0..n).rev() {
            let prim = &self.commands[idx];
            let mut occluded = false;
            for occ in &occluders[..occ_len] {
                if prim.aabb.min.x >= occ.min.x
                    && prim.aabb.max.x <= occ.max.x
                    && prim.aabb.min.y >= occ.min.y
                    && prim.aabb.max.y <= occ.max.y
                {
                    occluded = true;
                    break;
                }
            }
            if occluded {
                keep[idx] = false;
                culled_count += 1;
                continue;
            }
            if is_opaque_rect_occluder(prim) && occ_len < MAX_TRACKED_OCCLUDERS {
                occluders[occ_len] = prim.aabb;
                occ_len += 1;
            }
        }

        if culled_count > 0 {
            let mut write_idx = 0usize;
            for (read_idx, &kept) in keep.iter().enumerate() {
                if kept {
                    if write_idx != read_idx {
                        self.commands[write_idx] = self.commands[read_idx];
                    }
                    write_idx += 1;
                }
            }
            self.commands.truncate(write_idx);
        }

        // Stage 2: Mandatory <= 0.75 * C_MAX FIFO watermark compaction
        let target = self.watermark_target();
        if self.commands.len() > target {
            let excess = self.commands.len() - target;
            self.commands.drain(0..excess);
            self.eviction_count = self.eviction_count.saturating_add(excess as u64);
            diag.push(VuxDiagnostic {
                code: VuxWarningCode::CanvasRingEviction,
                node_id: self.node_id,
                metric_a: excess as f64,
                metric_b: self.commands.len() as f64,
            });
        }
    }

    /// Evaluates stored vector commands analytically on demand over `[x, x+w) x [y, y+h)` into
    /// RGBA8 bytes (zero persistent pixel framebuffer retained on `VuxEquationCanvas`).
    pub fn get_image_data_analytical(
        &self,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    ) -> Result<Vec<u8>, VuxError> {
        let pixels = (w as usize)
            .checked_mul(h as usize)
            .ok_or(VuxError::ResourceLimitExceeded {
                limit: MAX_ANALYTICAL_READBACK_BYTES,
                requested: usize::MAX,
            })?;
        let byte_len = pixels
            .checked_mul(4)
            .ok_or(VuxError::ResourceLimitExceeded {
                limit: MAX_ANALYTICAL_READBACK_BYTES,
                requested: usize::MAX,
            })?;
        if byte_len > MAX_ANALYTICAL_READBACK_BYTES {
            return Err(VuxError::ResourceLimitExceeded {
                limit: MAX_ANALYTICAL_READBACK_BYTES,
                requested: byte_len,
            });
        }

        let mut out = vec![0u8; byte_len];
        if byte_len == 0 || self.commands.is_empty() {
            return Ok(out);
        }

        // Pre-convert primitive solid fill colors once (widen u32 indices to f64 before adding to prevent u32 overflow)
        for py in 0..h {
            let wy = (y as f64) + (py as f64) + 0.5;
            for px in 0..w {
                let wx = (x as f64) + (px as f64) + 0.5;
                let mut acc_r = 0.0f64;
                let mut acc_g = 0.0f64;
                let mut acc_b = 0.0f64;
                let mut acc_a = 0.0f64;

                for prim in &self.commands {
                    if wx < prim.aabb.min.x
                        || wx > prim.aabb.max.x
                        || wy < prim.aabb.min.y
                        || wy > prim.aabb.max.y
                    {
                        continue;
                    }
                    if !point_in_primitive_2d(prim, Vec2::new(wx, wy)) {
                        continue;
                    }
                    let fill_col = match prim.material.fill {
                        PaintStyle::Solid(c) => c,
                        _ => OklchColor::new(0.5, 0.0, 0.0, 1.0),
                    };
                    let lin = oklch_to_linear_srgb_clamped(fill_col)?;
                    let sa = lin.a;
                    let inv = 1.0 - sa;
                    acc_r = lin.r * sa + acc_r * inv;
                    acc_g = lin.g * sa + acc_g * inv;
                    acc_b = lin.b * sa + acc_b * inv;
                    acc_a = sa + acc_a * inv;
                }

                let px_srgb: Srgb8 = if acc_a > 1.0e-9 {
                    linear_srgb_to_srgb8(vux_math::LinearRgba::new(
                        (acc_r / acc_a).clamp(0.0, 1.0),
                        (acc_g / acc_a).clamp(0.0, 1.0),
                        (acc_b / acc_a).clamp(0.0, 1.0),
                        acc_a.clamp(0.0, 1.0),
                    ))
                } else {
                    Srgb8::new(0, 0, 0, 0)
                };

                let off = ((py as usize) * (w as usize) + (px as usize)) * 4;
                out[off] = px_srgb.r;
                out[off + 1] = px_srgb.g;
                out[off + 2] = px_srgb.b;
                out[off + 3] = px_srgb.a;
            }
        }

        Ok(out)
    }

    /// Deterministically rejects disallowed raw pixel mutation calls (`putImageData`, pixel filters).
    pub fn reject_pixel_mutation(&self, diag: &mut Vec<VuxDiagnostic>) {
        diag.push(VuxDiagnostic {
            code: VuxWarningCode::PixelMutationRejected,
            node_id: self.node_id,
            metric_a: self.commands.len() as f64,
            metric_b: self.cap as f64,
        });
    }
}

fn is_axis_aligned_transform(tf: &Transform3D) -> bool {
    if !tf.is_finite() {
        return false;
    }
    const EPS: f64 = 1.0e-9;
    let m = &tf.m;
    let off_diag_zero = abs_f64(m[0][1]) <= EPS
        && abs_f64(m[0][2]) <= EPS
        && abs_f64(m[1][0]) <= EPS
        && abs_f64(m[1][2]) <= EPS
        && abs_f64(m[2][0]) <= EPS
        && abs_f64(m[2][1]) <= EPS;
    let affine_row = abs_f64(m[3][0]) <= EPS
        && abs_f64(m[3][1]) <= EPS
        && abs_f64(m[3][2]) <= EPS
        && abs_f64(m[3][3] - 1.0) <= EPS;
    let non_degenerate_xy = abs_f64(m[0][0]) > EPS && abs_f64(m[1][1]) > EPS;
    off_diag_zero && affine_row && non_degenerate_xy
}

fn is_opaque_rect_occluder(prim: &RenderPrimitive) -> bool {
    if !prim.material.opaque
        || prim.material.clip_id.is_some()
        || prim.material.mask_id.is_some()
        || prim.material.sdf_feather > 1.0e-9
    {
        return false;
    }
    // DEF-RT-2A-12: Rotated, sheared, tilted, or perspective-warped primitives do NOT fill
    // their world-space AABB corners and must never act as AABB opaque occluders.
    if !is_axis_aligned_transform(&prim.transform) {
        return false;
    }
    let solid_opaque = match prim.material.fill {
        PaintStyle::Solid(c) => c.a >= 1.0 - 1.0e-9,
        _ => false,
    };
    if !solid_opaque {
        return false;
    }
    match prim.geom {
        PrimitiveGeom::ExtrudedRoundedRect { corner_radius, .. } => corner_radius <= 1.0e-6,
        PrimitiveGeom::RoundedBox { radius, .. } => radius <= 1.0e-6,
        PrimitiveGeom::QuadPanel { corner_radius, .. } => corner_radius <= 1.0e-6,
        _ => false,
    }
}

fn point_in_primitive_2d(prim: &RenderPrimitive, p: Vec2) -> bool {
    match prim.geom {
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            ..
        } => {
            let local = Vec2::new(p.x - center.x, p.y - center.y);
            sdf_rounded_rect_2d_f64(
                local,
                Vec2::new(half_extents_xy[0], half_extents_xy[1]),
                corner_radius,
            )
            .is_ok_and(|d| d <= 0.0)
        }
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            radius,
        } => {
            let local = Vec2::new(p.x - center.x, p.y - center.y);
            sdf_rounded_rect_2d_f64(local, Vec2::new(half_extents.x, half_extents.y), radius)
                .is_ok_and(|d| d <= 0.0)
        }
        PrimitiveGeom::Sphere { center, radius } => {
            let dx = p.x - center.x;
            let dy = p.y - center.y;
            dx * dx + dy * dy <= radius * radius
        }
        _ => true,
    }
}
