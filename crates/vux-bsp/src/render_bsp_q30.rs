//! Unconditional `#![no_std]`, zero-`f64`, zero-`alloc` Tier 2 3D Render BSP (`Q2.30` / `Q16.16`).
//!
//! Designed for Class 0 (Braille TTY) and Class 1A (FPU-less ARMv6-M Cortex-M0+) hardware:
//! - Compiles cleanly on `thumbv6m-none-eabi --no-default-features` with zero `__aeabi_d*` /
//!   `__aeabi_f*` libcalls and zero heap allocations.
//! - Uses strictly iterative explicit-stack traversal capped at `MAX_RENDER_BSP_DEPTH = 64`
//!   (`<= 512 B` SRAM exact stack frame array).
//! - Enforces Theorem 4.4 coplanar emission at `s_v(eye) == 0` so 3D UI slabs, borders, and
//!   curved SDF portal bounds are never silently dropped on edge-on camera poses.

pub use vux_math::Plane3DQ30;
use vux_math::Vec3Q16;

/// Hard stack depth bound for both Q30 and `f64` Tier 2 Render BSP traversal (`<= 512 B` SRAM).
pub const MAX_RENDER_BSP_DEPTH: usize = 64;

/// Sentinel child index representing an absent subtree in `RenderBspNodeQ30`.
pub const INVALID_NODE_U16: u16 = u16::MAX;

/// Sentinel child index representing an absent subtree in host `f64` `RenderBspNode`.
pub const INVALID_NODE_IDX: u32 = u32::MAX;

/// Canonical Tier 2 BSP visibility traversal order (Theorem 4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BspTraverseOrder {
    /// Painter's Algorithm (farthest to nearest; Class 0, 1A, 1B, 2 SVG/Canvas2D, 3 OIT).
    BackToFront,
    /// Nearest to farthest (Class 2 HPGL-2 / XY-DAC analytical hidden-line clipping).
    FrontToBack,
}

/// Compact pure-integer Tier 2 Render BSP node (`Plane3DQ30` = 16 B, total = 28 B).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderBspNodeQ30 {
    pub plane: Plane3DQ30,
    pub neg_child: u16,
    pub pos_child: u16,
    pub coplanar_start: u16,
    pub coplanar_count: u16,
    pub leaf_id: u16,
}

impl RenderBspNodeQ30 {
    /// Creates a new pure-integer BSP node.
    #[inline]
    pub const fn new(
        plane: Plane3DQ30,
        neg_child: u16,
        pos_child: u16,
        coplanar_start: u16,
        coplanar_count: u16,
        leaf_id: u16,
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

/// Explicit iterative traversal frame (6 bytes -> 64 frames = 384 B <= 512 B SRAM).
#[derive(Clone, Copy)]
struct StackFrameQ30 {
    node_idx: u16,
    second_child: u16,
    depth: u8,
    _pad: u8,
}

impl StackFrameQ30 {
    const EMPTY: Self = Self {
        node_idx: INVALID_NODE_U16,
        second_child: INVALID_NODE_U16,
        depth: 0,
        _pad: 0,
    };
}

// Compile-time proof that the iterative traversal stack consumes <= 512 bytes of SRAM.
const _: () = assert!(core::mem::size_of::<[StackFrameQ30; MAX_RENDER_BSP_DEPTH]>() <= 512);

/// Zero-copy borrowed slice view over a pure-integer Q2.30 Tier 2 Render BSP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderBspSliceQ30<'a> {
    pub nodes: &'a [RenderBspNodeQ30],
    pub coplanar_prim_refs: &'a [u16],
    pub root: u16,
    /// Recorded tree height (strictly bounded by `<= 64`).
    pub max_depth: u8,
}

impl<'a> RenderBspSliceQ30<'a> {
    /// Empty BSP slice (safe zero-primitive no-op).
    pub const EMPTY: Self = Self {
        nodes: &[],
        coplanar_prim_refs: &[],
        root: INVALID_NODE_U16,
        max_depth: 0,
    };

    /// Constructs a slice view over pre-built Q30 BSP buffers.
    #[inline]
    pub const fn new(
        nodes: &'a [RenderBspNodeQ30],
        coplanar_prim_refs: &'a [u16],
        root: u16,
        max_depth: u8,
    ) -> Self {
        Self {
            nodes,
            coplanar_prim_refs,
            root,
            max_depth,
        }
    }

    /// Emits all coplanar primitive indices referenced by `node`, guarding slice bounds cleanly.
    /// In `FrontToBack` mode emits in reverse painter's order so topmost occluders emit first.
    #[inline]
    fn emit_coplanar<F: FnMut(u16)>(
        &self,
        node: &RenderBspNodeQ30,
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
                let mut i = end;
                while i > start {
                    i -= 1;
                    emit(self.coplanar_prim_refs[i]);
                }
            }
        }
    }

    /// Strictly iterative explicit-stack pure-integer Q2.30 traversal (`0` floats, `0` heap, `<= 512 B` SRAM).
    ///
    /// - Guards OOB node/coplanar indices and cyclic graphs (`visited <= 2 * nodes.len() + 1`).
    /// - Explicitly emits coplanar primitives even when `s_v(eye) == 0` (Theorem 4.4).
    /// - Returns the maximum tree depth visited (`0..=64`).
    pub fn traverse_q16_with_stats<F: FnMut(u16)>(
        &self,
        eye: Vec3Q16,
        order: BspTraverseOrder,
        mut emit: F,
    ) -> u8 {
        if self.nodes.is_empty() || self.root == INVALID_NODE_U16 {
            return 0;
        }

        let mut stack = [StackFrameQ30::EMPTY; MAX_RENDER_BSP_DEPTH];
        let mut sp: usize = 0;
        let mut cur: u16 = self.root;
        let mut cur_depth: u8 = 0;
        let mut max_depth_visited: u8 = 0;
        let mut visited: usize = 0;
        let max_visits = self.nodes.len().saturating_mul(2).saturating_add(1);

        loop {
            while cur != INVALID_NODE_U16 {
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
                let s = node.plane.eval_q46(eye);

                // Theorem 4.4:
                // BackToFront: s > 0 => (neg, coplanar, pos); s < 0 => (pos, coplanar, neg);
                //              s == 0 => (neg, EXPLICIT coplanar, pos).
                // FrontToBack: exact reverse child order, ALWAYS emitting coplanar at s == 0.
                let (first, second) = match order {
                    BspTraverseOrder::BackToFront => {
                        if s >= 0 {
                            (node.neg_child, node.pos_child)
                        } else {
                            (node.pos_child, node.neg_child)
                        }
                    }
                    BspTraverseOrder::FrontToBack => {
                        if s >= 0 {
                            (node.pos_child, node.neg_child)
                        } else {
                            (node.neg_child, node.pos_child)
                        }
                    }
                };

                let next_depth = cur_depth.saturating_add(1);
                if first != INVALID_NODE_U16
                    && (next_depth as usize) < MAX_RENDER_BSP_DEPTH
                    && sp < MAX_RENDER_BSP_DEPTH
                {
                    stack[sp] = StackFrameQ30 {
                        node_idx: cur,
                        second_child: second,
                        depth: cur_depth,
                        _pad: 0,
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
                // Drain remaining pending coplanar emissions without re-descending cycles.
                cur = INVALID_NODE_U16;
            } else {
                cur = frame.second_child;
                cur_depth = frame.depth.saturating_add(1);
            }
        }

        max_depth_visited
    }

    /// Frozen Class 0/1A pure-integer traversal entrypoint (`VUX-SPEC-03` §3.3.3).
    #[inline]
    pub fn traverse_q16<F: FnMut(u16)>(&self, eye: Vec3Q16, order: BspTraverseOrder, emit: F) {
        let _ = self.traverse_q16_with_stats(eye, order, emit);
    }

    /// Back-to-Front Painter's Algorithm traversal (always emits coplanar at `s_v(eye) == 0`).
    #[inline]
    pub fn traverse_btf<F: FnMut(u16)>(&self, eye: Vec3Q16, emit: F) {
        let _ = self.traverse_q16_with_stats(eye, BspTraverseOrder::BackToFront, emit);
    }

    /// Front-to-Back visibility traversal for Class 2 HPGL clipping (always emits coplanar at `s_v(eye) == 0`).
    #[inline]
    pub fn traverse_ftb<F: FnMut(u16)>(&self, eye: Vec3Q16, emit: F) {
        let _ = self.traverse_q16_with_stats(eye, BspTraverseOrder::FrontToBack, emit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vux_math::{Q16, Q16_ZERO, Q30_ONE, Q30_ZERO};

    #[test]
    fn q30_btf_ftb_and_coplanar_emission_at_s_zero() {
        // Three parallel Z-planes: prim 0 at z=-2, prim 1 at z=0, prim 2 at z=+2.
        let nodes = [
            RenderBspNodeQ30::new(
                Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16_ZERO),
                1,
                2,
                0,
                1,
                0,
            ),
            RenderBspNodeQ30::new(
                Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16::from_int(-2)),
                INVALID_NODE_U16,
                INVALID_NODE_U16,
                1,
                1,
                1,
            ),
            RenderBspNodeQ30::new(
                Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16::from_int(2)),
                INVALID_NODE_U16,
                INVALID_NODE_U16,
                2,
                1,
                2,
            ),
        ];
        let refs = [1u16, 0u16, 2u16];
        let bsp = RenderBspSliceQ30::new(&nodes, &refs, 0, 2);

        // Eye at +Z (+5): BTF must emit 0 (z=-2), 1 (z=0), 2 (z=+2).
        let mut out = [0u16; 8];
        let mut len = 0usize;
        let eye_pos = Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16::from_int(5));
        let depth = bsp.traverse_q16_with_stats(eye_pos, BspTraverseOrder::BackToFront, |id| {
            out[len] = id;
            len += 1;
        });
        assert_eq!(depth, 2);
        assert_eq!(&out[..len], &[0, 1, 2]);

        // Eye at +Z (+5): FTB must emit exact reverse: 2, 1, 0.
        len = 0;
        bsp.traverse_ftb(eye_pos, |id| {
            out[len] = id;
            len += 1;
        });
        assert_eq!(&out[..len], &[2, 1, 0]);

        // Eye at -Z (-5): BTF must emit 2, 1, 0.
        len = 0;
        let eye_neg = Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16::from_int(-5));
        bsp.traverse_btf(eye_neg, |id| {
            out[len] = id;
            len += 1;
        });
        assert_eq!(&out[..len], &[2, 1, 0]);

        // Eye EXACTLY on root plane z == 0 (s_v(eye) == 0): coplanar prim 1 MUST be emitted!
        len = 0;
        let eye_zero = Vec3Q16::new(Q16::from_int(3), Q16::from_int(-4), Q16_ZERO);
        bsp.traverse_btf(eye_zero, |id| {
            out[len] = id;
            len += 1;
        });
        assert_eq!(&out[..len], &[0, 1, 2]);
    }

    #[test]
    fn q30_cycle_and_oob_guards_terminate_cleanly() {
        // Malformed cyclic graph: node 0 points back to node 0 on both sides.
        let nodes = [RenderBspNodeQ30::new(
            Plane3DQ30::new([Q30_ONE, Q30_ZERO, Q30_ZERO], Q16_ZERO),
            0,
            0,
            0,
            10, // intentionally out-of-bounds count
            0,
        )];
        let refs = [42u16];
        let bsp = RenderBspSliceQ30::new(&nodes, &refs, 0, 1);
        let mut count = 0usize;
        bsp.traverse_btf(Vec3Q16::zero(), |id| {
            assert_eq!(id, 42);
            count += 1;
        });
        assert!(count > 0 && count <= 8);
    }
}
