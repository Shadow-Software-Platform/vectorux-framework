//! Tier-0 `#![no_std]` Fixed-Capacity Dirty-Rectangle Partial Flush Tracker (`VUX-SPEC-14` §5.1.1).
//!
//! Architectural guarantees (`DIR-02`, `DIR-03`, `G-03`, `R-14-05`):
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - ZERO floating-point (`f32`/`f64`) types or instructions (pure `i32`/`u16`/`Q16` integer math).
//! - ZERO heap allocations (`0` `alloc`, fixed stack arrays `const MAX_RECTS`).
//! - Coalesces overlapping/adjacent dirty regions into `<= MAX_RECTS` pairwise-disjoint flush tiles.

use vux_math::{PrimitiveGeomQ16, Q16, RenderPrimitiveQ16, Vec3Q16, q16_add, q16_sub};

/// Maximum primitives tracked individually on the stack (`64 * 24 B = 1,536 B`).
pub const MAX_TRACKED_PRIMS: usize = 64;

/// Integer pixel-space half-open rectangle `[x0, x1) x [y0, y1)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DirtyRectI32 {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl DirtyRectI32 {
    #[inline]
    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    #[inline]
    pub const fn full_viewport(width: u16, height: u16) -> Self {
        Self {
            x0: 0,
            y0: 0,
            x1: width as i32,
            y1: height as i32,
        }
    }

    #[inline]
    pub const fn empty() -> Self {
        Self {
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        }
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    #[inline]
    pub const fn width(self) -> i32 {
        if self.x1 > self.x0 {
            self.x1 - self.x0
        } else {
            0
        }
    }

    #[inline]
    pub const fn height(self) -> i32 {
        if self.y1 > self.y0 {
            self.y1 - self.y0
        } else {
            0
        }
    }

    #[inline]
    pub const fn area(self) -> u64 {
        (self.width() as u64) * (self.height() as u64)
    }

    #[inline]
    pub const fn clamp_to_viewport(self, width: u16, height: u16) -> Self {
        let w = width as i32;
        let h = height as i32;
        let x0 = if self.x0 < 0 {
            0
        } else if self.x0 > w {
            w
        } else {
            self.x0
        };
        let y0 = if self.y0 < 0 {
            0
        } else if self.y0 > h {
            h
        } else {
            self.y0
        };
        let x1 = if self.x1 < x0 {
            x0
        } else if self.x1 > w {
            w
        } else {
            self.x1
        };
        let y1 = if self.y1 < y0 {
            y0
        } else if self.y1 > h {
            h
        } else {
            self.y1
        };
        Self { x0, y0, x1, y1 }
    }

    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.x0 < other.x1
            && other.x0 < self.x1
            && self.y0 < other.y1
            && other.y0 < self.y1
    }

    #[inline]
    pub const fn touches_or_overlaps(self, other: Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.x0 <= other.x1
            && other.x0 <= self.x1
            && self.y0 <= other.y1
            && other.y0 <= self.y1
    }

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            x0: if self.x0 < other.x0 { self.x0 } else { other.x0 },
            y0: if self.y0 < other.y0 { self.y0 } else { other.y0 },
            x1: if self.x1 > other.x1 { self.x1 } else { other.x1 },
            y1: if self.y1 > other.y1 { self.y1 } else { other.y1 },
        }
    }
}

/// Fixed-capacity stack-allocated list of coalesced disjoint dirty flush rectangles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRegionList<const MAX_RECTS: usize = 16> {
    rects: [DirtyRectI32; MAX_RECTS],
    len: usize,
}

impl<const MAX_RECTS: usize> Default for DirtyRegionList<MAX_RECTS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const MAX_RECTS: usize> DirtyRegionList<MAX_RECTS> {
    #[inline]
    pub const fn new() -> Self {
        Self {
            rects: [DirtyRectI32::empty(); MAX_RECTS],
            len: 0,
        }
    }

    #[inline]
    pub fn as_slice(&self) -> &[DirtyRectI32] {
        &self.rects[..self.len]
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn total_pixels(&self) -> u64 {
        let mut total = 0u64;
        let mut i = 0usize;
        while i < self.len {
            total = total.saturating_add(self.rects[i].area());
            i += 1;
        }
        total
    }

    /// Returns `true` iff every pair of rectangles in this list is strictly non-overlapping.
    pub fn is_pairwise_disjoint(&self) -> bool {
        let mut i = 0usize;
        while i < self.len {
            let mut j = i + 1;
            while j < self.len {
                if self.rects[i].intersects(self.rects[j]) {
                    return false;
                }
                j += 1;
            }
            i += 1;
        }
        true
    }

    /// Inserts `rect`, coalescing any overlapping/touching rectangles and enforcing `<= MAX_RECTS`.
    pub fn push_coalesced(&mut self, rect: DirtyRectI32) {
        if rect.is_empty() || MAX_RECTS == 0 {
            return;
        }
        let mut cur = rect;
        loop {
            let mut merged_any = false;
            let mut i = 0usize;
            while i < self.len {
                if cur.touches_or_overlaps(self.rects[i]) {
                    cur = cur.union(self.rects[i]);
                    self.len -= 1;
                    self.rects[i] = self.rects[self.len];
                    self.rects[self.len] = DirtyRectI32::empty();
                    merged_any = true;
                } else {
                    i += 1;
                }
            }
            if !merged_any {
                break;
            }
        }

        if self.len < MAX_RECTS {
            self.rects[self.len] = cur;
            self.len += 1;
            return;
        }

        // Capacity reached: merge `cur` with the existing rect yielding the smallest area waste,
        // then re-coalesce so pairwise disjointness holds strictly.
        let mut best_idx = 0usize;
        let mut best_cost = u64::MAX;
        let mut i = 0usize;
        while i < self.len {
            let u = self.rects[i].union(cur);
            let cost = u.area().saturating_sub(self.rects[i].area());
            if cost < best_cost {
                best_cost = cost;
                best_idx = i;
            }
            i += 1;
        }
        let merged = self.rects[best_idx].union(cur);
        self.len -= 1;
        self.rects[best_idx] = self.rects[self.len];
        self.rects[self.len] = DirtyRectI32::empty();
        self.push_coalesced(merged);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct TrackedPrimState {
    id: u16,
    bounds: DirtyRectI32,
    style_hash: u32,
}

/// Pure `#![no_std]` stack-allocated dirty-region tracker (`VUX-SPEC-14` §5.1.1).
#[derive(Debug, Clone, Copy)]
pub struct DirtyRectTracker<const MAX_RECTS: usize = 16> {
    prev_prims: [TrackedPrimState; MAX_TRACKED_PRIMS],
    prev_len: usize,
    prev_w: u16,
    prev_h: u16,
    has_prev_frame: bool,
}

impl<const MAX_RECTS: usize> Default for DirtyRectTracker<MAX_RECTS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const MAX_RECTS: usize> DirtyRectTracker<MAX_RECTS> {
    #[inline]
    pub const fn new() -> Self {
        Self {
            prev_prims: [TrackedPrimState {
                id: 0,
                bounds: DirtyRectI32::empty(),
                style_hash: 0,
            }; MAX_TRACKED_PRIMS],
            prev_len: 0,
            prev_w: 0,
            prev_h: 0,
            has_prev_frame: false,
        }
    }

    /// Resets frame history so the next diff flushes the entire viewport.
    #[inline]
    pub fn reset(&mut self) {
        self.prev_len = 0;
        self.has_prev_frame = false;
    }

    /// Diffs consecutive `Q16` primitive slices (`id`, `aabb`, `style_hash`) and returns
    /// `<= MAX_RECTS` pairwise-disjoint coalesced dirty rectangles clamped to `(viewport_w, viewport_h)`.
    pub fn diff_primitives(
        &mut self,
        primitives: &[RenderPrimitiveQ16],
        viewport_w: u16,
        viewport_h: u16,
    ) -> DirtyRegionList<MAX_RECTS> {
        let mut dirty = DirtyRegionList::<MAX_RECTS>::new();
        if viewport_w == 0 || viewport_h == 0 {
            self.reset();
            return dirty;
        }

        let overflow = primitives.len() > MAX_TRACKED_PRIMS;
        let viewport_changed =
            !self.has_prev_frame || self.prev_w != viewport_w || self.prev_h != viewport_h;

        let mut curr = [TrackedPrimState {
            id: 0,
            bounds: DirtyRectI32::empty(),
            style_hash: 0,
        }; MAX_TRACKED_PRIMS];
        let curr_len = if overflow {
            MAX_TRACKED_PRIMS
        } else {
            primitives.len()
        };
        let mut i = 0usize;
        while i < curr_len {
            let p = &primitives[i];
            curr[i] = TrackedPrimState {
                id: p.id,
                bounds: compute_prim_aabb_q16(p, viewport_w, viewport_h),
                style_hash: prim_style_hash_q16(p),
            };
            i += 1;
        }

        if viewport_changed || overflow {
            dirty.push_coalesced(DirtyRectI32::full_viewport(viewport_w, viewport_h));
        } else {
            // Check added or changed primitives
            let mut ci = 0usize;
            while ci < curr_len {
                let c = curr[ci];
                let mut found_prev: Option<TrackedPrimState> = None;
                let mut pi = 0usize;
                while pi < self.prev_len {
                    if self.prev_prims[pi].id == c.id {
                        found_prev = Some(self.prev_prims[pi]);
                        break;
                    }
                    pi += 1;
                }
                match found_prev {
                    None => dirty.push_coalesced(c.bounds),
                    Some(prev) => {
                        if prev.bounds != c.bounds || prev.style_hash != c.style_hash {
                            dirty.push_coalesced(prev.bounds);
                            dirty.push_coalesced(c.bounds);
                        }
                    }
                }
                ci += 1;
            }
            // Check removed primitives
            let mut pi = 0usize;
            while pi < self.prev_len {
                let prev = self.prev_prims[pi];
                let mut still_present = false;
                let mut ci2 = 0usize;
                while ci2 < curr_len {
                    if curr[ci2].id == prev.id {
                        still_present = true;
                        break;
                    }
                    ci2 += 1;
                }
                if !still_present {
                    dirty.push_coalesced(prev.bounds);
                }
                pi += 1;
            }
        }

        self.prev_prims = curr;
        self.prev_len = curr_len;
        self.prev_w = viewport_w;
        self.prev_h = viewport_h;
        self.has_prev_frame = !overflow;
        dirty
    }
}

#[inline]
const fn q16_floor_px(v: Q16) -> i32 {
    v.0 >> 16
}

#[inline]
const fn q16_ceil_px(v: Q16) -> i32 {
    let raw = v.0 as i64;
    ((raw + 65_535) >> 16) as i32
}

#[inline]
fn apply_translation_xy(p: Vec3Q16, tx: Q16, ty: Q16) -> (Q16, Q16) {
    (q16_add(p.x, tx), q16_add(p.y, ty))
}

/// Computes exact integer pixel AABB `[x0, x1) x [y0, y1)` for a `RenderPrimitiveQ16` in 2D screen
/// coordinates (`Q16.16`), clamped to `(viewport_w, viewport_h)` with zero floating-point math.
pub fn compute_prim_aabb_q16(
    prim: &RenderPrimitiveQ16,
    viewport_w: u16,
    viewport_h: u16,
) -> DirtyRectI32 {
    let tx = prim.transform.translation.x;
    let ty = prim.transform.translation.y;
    let stroke_pad = q16_ceil_px(prim.material.stroke_width_q16).max(0) + 1;

    let (min_x, min_y, max_x, max_y) = match prim.geom {
        PrimitiveGeomQ16::RoundedBox {
            center,
            half_extents,
            ..
        } => {
            let (cx, cy) = apply_translation_xy(center, tx, ty);
            (
                q16_floor_px(q16_sub(cx, half_extents.x)),
                q16_floor_px(q16_sub(cy, half_extents.y)),
                q16_ceil_px(q16_add(cx, half_extents.x)),
                q16_ceil_px(q16_add(cy, half_extents.y)),
            )
        }
        PrimitiveGeomQ16::Sphere { center, radius } => {
            let (cx, cy) = apply_translation_xy(center, tx, ty);
            let r = Q16(radius.0.saturating_abs());
            (
                q16_floor_px(q16_sub(cx, r)),
                q16_floor_px(q16_sub(cy, r)),
                q16_ceil_px(q16_add(cx, r)),
                q16_ceil_px(q16_add(cy, r)),
            )
        }
        PrimitiveGeomQ16::Capsule { a, b, radius } => {
            let (ax, ay) = apply_translation_xy(a, tx, ty);
            let (bx, by) = apply_translation_xy(b, tx, ty);
            let r = Q16(radius.0.saturating_abs());
            let lx = if ax.0 < bx.0 { ax } else { bx };
            let rx = if ax.0 > bx.0 { ax } else { bx };
            let ly = if ay.0 < by.0 { ay } else { by };
            let ry = if ay.0 > by.0 { ay } else { by };
            (
                q16_floor_px(q16_sub(lx, r)),
                q16_floor_px(q16_sub(ly, r)),
                q16_ceil_px(q16_add(rx, r)),
                q16_ceil_px(q16_add(ry, r)),
            )
        }
        PrimitiveGeomQ16::Torus {
            center,
            major_r,
            minor_r,
        } => {
            let (cx, cy) = apply_translation_xy(center, tx, ty);
            let r = q16_add(Q16(major_r.0.saturating_abs()), Q16(minor_r.0.saturating_abs()));
            (
                q16_floor_px(q16_sub(cx, r)),
                q16_floor_px(q16_sub(cy, r)),
                q16_ceil_px(q16_add(cx, r)),
                q16_ceil_px(q16_add(cy, r)),
            )
        }
        PrimitiveGeomQ16::Line { p0, p1 } => {
            let (x0, y0) = apply_translation_xy(p0, tx, ty);
            let (x1, y1) = apply_translation_xy(p1, tx, ty);
            let lx = if x0.0 < x1.0 { x0 } else { x1 };
            let rx = if x0.0 > x1.0 { x0 } else { x1 };
            let ly = if y0.0 < y1.0 { y0 } else { y1 };
            let ry = if y0.0 > y1.0 { y0 } else { y1 };
            (
                q16_floor_px(lx) - stroke_pad,
                q16_floor_px(ly) - stroke_pad,
                q16_ceil_px(rx) + stroke_pad,
                q16_ceil_px(ry) + stroke_pad,
            )
        }
        PrimitiveGeomQ16::QuadBezier { p0, p1, p2 } => {
            let pts = [p0, p1, p2];
            let mut lx = i32::MAX;
            let mut ly = i32::MAX;
            let mut rx = i32::MIN;
            let mut ry = i32::MIN;
            let mut k = 0usize;
            while k < 3 {
                let (px, py) = apply_translation_xy(pts[k], tx, ty);
                if px.0 < lx {
                    lx = px.0;
                }
                if px.0 > rx {
                    rx = px.0;
                }
                if py.0 < ly {
                    ly = py.0;
                }
                if py.0 > ry {
                    ry = py.0;
                }
                k += 1;
            }
            (
                q16_floor_px(Q16(lx)) - stroke_pad,
                q16_floor_px(Q16(ly)) - stroke_pad,
                q16_ceil_px(Q16(rx)) + stroke_pad,
                q16_ceil_px(Q16(ry)) + stroke_pad,
            )
        }
        PrimitiveGeomQ16::CubicBezier { p0, p1, p2, p3 } => {
            let pts = [p0, p1, p2, p3];
            let mut lx = i32::MAX;
            let mut ly = i32::MAX;
            let mut rx = i32::MIN;
            let mut ry = i32::MIN;
            let mut k = 0usize;
            while k < 4 {
                let (px, py) = apply_translation_xy(pts[k], tx, ty);
                if px.0 < lx {
                    lx = px.0;
                }
                if px.0 > rx {
                    rx = px.0;
                }
                if py.0 < ly {
                    ly = py.0;
                }
                if py.0 > ry {
                    ry = py.0;
                }
                k += 1;
            }
            (
                q16_floor_px(Q16(lx)) - stroke_pad,
                q16_floor_px(Q16(ly)) - stroke_pad,
                q16_ceil_px(Q16(rx)) + stroke_pad,
                q16_ceil_px(Q16(ry)) + stroke_pad,
            )
        }
        PrimitiveGeomQ16::QuadPanel { corners, .. } => {
            let mut lx = i32::MAX;
            let mut ly = i32::MAX;
            let mut rx = i32::MIN;
            let mut ry = i32::MIN;
            let mut k = 0usize;
            while k < 4 {
                let (px, py) = apply_translation_xy(corners[k], tx, ty);
                if px.0 < lx {
                    lx = px.0;
                }
                if px.0 > rx {
                    rx = px.0;
                }
                if py.0 < ly {
                    ly = py.0;
                }
                if py.0 > ry {
                    ry = py.0;
                }
                k += 1;
            }
            (
                q16_floor_px(Q16(lx)),
                q16_floor_px(Q16(ly)),
                q16_ceil_px(Q16(rx)),
                q16_ceil_px(Q16(ry)),
            )
        }
    };

    DirtyRectI32::new(min_x, min_y, max_x, max_y).clamp_to_viewport(viewport_w, viewport_h)
}

#[inline]
const fn fnv32_word(mut h: u32, w: u32) -> u32 {
    h ^= w & 0xFF;
    h = h.wrapping_mul(16_777_619);
    h ^= (w >> 8) & 0xFF;
    h = h.wrapping_mul(16_777_619);
    h ^= (w >> 16) & 0xFF;
    h = h.wrapping_mul(16_777_619);
    h ^= (w >> 24) & 0xFF;
    h.wrapping_mul(16_777_619)
}

/// Deterministic zero-float FNV-1a 32-bit fingerprint of primitive style & internal shape parameters.
pub const fn prim_style_hash_q16(prim: &RenderPrimitiveQ16) -> u32 {
    let mut h = 2_166_136_261u32;
    h = fnv32_word(h, prim.id as u32);
    h = fnv32_word(h, prim.dom_node_id as u32);
    h = fnv32_word(
        h,
        (prim.material.fill_luma_u16 as u32) | ((prim.material.stroke_luma_u16 as u32) << 16),
    );
    h = fnv32_word(h, prim.material.stroke_width_q16.0 as u32);
    h = fnv32_word(h, prim.material.flags as u32);
    h = fnv32_word(h, prim.transform.translation.x.0 as u32);
    h = fnv32_word(h, prim.transform.translation.y.0 as u32);
    h = fnv32_word(h, prim.transform.translation.z.0 as u32);
    match prim.geom {
        PrimitiveGeomQ16::RoundedBox {
            center,
            half_extents,
            radius,
        } => {
            h = fnv32_word(h, 1);
            h = fnv32_word(h, center.x.0 as u32);
            h = fnv32_word(h, center.y.0 as u32);
            h = fnv32_word(h, half_extents.x.0 as u32);
            h = fnv32_word(h, half_extents.y.0 as u32);
            fnv32_word(h, radius.0 as u32)
        }
        PrimitiveGeomQ16::Sphere { center, radius } => {
            h = fnv32_word(h, 2);
            h = fnv32_word(h, center.x.0 as u32);
            h = fnv32_word(h, center.y.0 as u32);
            fnv32_word(h, radius.0 as u32)
        }
        PrimitiveGeomQ16::Capsule { a, b, radius } => {
            h = fnv32_word(h, 3);
            h = fnv32_word(h, a.x.0 as u32);
            h = fnv32_word(h, a.y.0 as u32);
            h = fnv32_word(h, b.x.0 as u32);
            h = fnv32_word(h, b.y.0 as u32);
            fnv32_word(h, radius.0 as u32)
        }
        PrimitiveGeomQ16::Torus {
            center,
            major_r,
            minor_r,
        } => {
            h = fnv32_word(h, 4);
            h = fnv32_word(h, center.x.0 as u32);
            h = fnv32_word(h, center.y.0 as u32);
            h = fnv32_word(h, major_r.0 as u32);
            fnv32_word(h, minor_r.0 as u32)
        }
        PrimitiveGeomQ16::Line { p0, p1 } => {
            h = fnv32_word(h, 5);
            h = fnv32_word(h, p0.x.0 as u32);
            h = fnv32_word(h, p0.y.0 as u32);
            h = fnv32_word(h, p1.x.0 as u32);
            fnv32_word(h, p1.y.0 as u32)
        }
        PrimitiveGeomQ16::QuadBezier { p0, p1, p2 } => {
            h = fnv32_word(h, 6);
            h = fnv32_word(h, p0.x.0 as u32);
            h = fnv32_word(h, p1.x.0 as u32);
            fnv32_word(h, p2.x.0 as u32)
        }
        PrimitiveGeomQ16::CubicBezier { p0, p1, p2, p3 } => {
            h = fnv32_word(h, 7);
            h = fnv32_word(h, p0.x.0 as u32);
            h = fnv32_word(h, p1.x.0 as u32);
            h = fnv32_word(h, p2.x.0 as u32);
            fnv32_word(h, p3.x.0 as u32)
        }
        PrimitiveGeomQ16::QuadPanel {
            corners,
            corner_radius,
        } => {
            h = fnv32_word(h, 8);
            h = fnv32_word(h, corners[0].x.0 as u32);
            h = fnv32_word(h, corners[2].x.0 as u32);
            fnv32_word(h, corner_radius.0 as u32)
        }
    }
}
