//! Frozen pure-integer Class 0 / Class 1A scene primitive contracts.
//!
//! Compiles unconditionally in `#![no_std]` with zero heap allocations and zero
//! floating-point types or operations. `RenderPrimitiveQ16` is compact (`<= 128 B`)
//! so 64 primitives fit within the 8 KB bare-metal SRAM working set.

pub use crate::error::ViewportQ16;
use crate::fixed::{Mat3Q30, Q16, Q30, Transform3DQ30, Vec3Q16};

/// Pure-integer Q2.30 oriented plane (`n . p - d = 0`), 16 bytes exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plane3DQ30 {
    pub normal: [Q30; 3],
    pub dist: Q16,
}

impl Plane3DQ30 {
    #[inline]
    pub const fn new(normal: [Q30; 3], dist: Q16) -> Self {
        Self { normal, dist }
    }

    #[inline]
    pub const fn eval_q46(&self, p: Vec3Q16) -> i64 {
        crate::fixed::bsp_eval_q46(self.normal, self.dist, p)
    }
}

/// Pure-integer Class 0/1A material descriptor (10 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialStyleQ16 {
    /// `[0, 65535]` luminance fed directly into exact multi-level 4x4 Bayer dithering.
    pub fill_luma_u16: u16,
    /// `[0, 65535]` stroke luminance.
    pub stroke_luma_u16: u16,
    pub stroke_width_q16: Q16,
    /// Bit 0: opaque; bit 1: `zero_thickness_cull`; bit 2: `stroke_only`.
    pub flags: u8,
}

impl MaterialStyleQ16 {
    pub const FLAG_OPAQUE: u8 = 0x01;
    pub const FLAG_ZERO_THICKNESS_CULL: u8 = 0x02;
    pub const FLAG_STROKE_ONLY: u8 = 0x04;

    #[inline]
    pub const fn is_opaque(self) -> bool {
        (self.flags & Self::FLAG_OPAQUE) != 0
    }

    #[inline]
    pub const fn is_zero_thickness_cull(self) -> bool {
        (self.flags & Self::FLAG_ZERO_THICKNESS_CULL) != 0
    }

    #[inline]
    pub const fn is_stroke_only(self) -> bool {
        (self.flags & Self::FLAG_STROKE_ONLY) != 0
    }
}

/// Compact Class 0/1A pure-integer primitive geometry union.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimitiveGeomQ16 {
    Line {
        p0: Vec3Q16,
        p1: Vec3Q16,
    },
    QuadBezier {
        p0: Vec3Q16,
        p1: Vec3Q16,
        p2: Vec3Q16,
    },
    CubicBezier {
        p0: Vec3Q16,
        p1: Vec3Q16,
        p2: Vec3Q16,
        p3: Vec3Q16,
    },
    Sphere {
        center: Vec3Q16,
        radius: Q16,
    },
    RoundedBox {
        center: Vec3Q16,
        half_extents: Vec3Q16,
        radius: Q16,
    },
    Capsule {
        a: Vec3Q16,
        b: Vec3Q16,
        radius: Q16,
    },
    Torus {
        center: Vec3Q16,
        major_r: Q16,
        minor_r: Q16,
    },
    QuadPanel {
        corners: [Vec3Q16; 4],
        corner_radius: Q16,
    },
}

/// Compact Class 0/1A scene primitive (`<= 128 B` so 64 primitives fit in `<= 8 KB` SRAM).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderPrimitiveQ16 {
    pub id: u16,
    pub dom_node_id: u16,
    pub geom: PrimitiveGeomQ16,
    pub transform: Transform3DQ30,
    pub material: MaterialStyleQ16,
}

/// Pure-integer Class 0/1A camera descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraQ30 {
    pub eye: Vec3Q16,
    pub view_rot: Mat3Q30,
    pub focal_x: Q16,
    pub focal_y: Q16,
    /// Strictly positive near plane in Q16.16.
    pub z_near: Q16,
    pub orthographic: bool,
}

/// Pure-integer Class 0/1A positioned glyph (zero heap, zero lifetimes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PositionedGlyphQ16 {
    pub glyph_idx: u16,
    pub pen_x: Q16,
    pub pen_y: Q16,
    pub scale_q16: Q16,
    pub weight: u16,
    pub flags: u8,
}

/// Pure-integer Class 0/1A flat SoA glyph run span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphRunSpanQ16 {
    pub start: u16,
    pub len: u16,
    pub luma_u16: u16,
    pub weight: u16,
    pub size_q16: Q16,
}

/// Layer-0 zero-copy pure-integer Class 0/1A render input container.
#[derive(Debug, Clone, Copy)]
pub struct RenderInputQ16<'a> {
    pub primitives: &'a [RenderPrimitiveQ16],
    pub glyphs: &'a [PositionedGlyphQ16],
    pub glyph_runs: &'a [GlyphRunSpanQ16],
    pub bsp_planes: &'a [Plane3DQ30],
    pub camera: CameraQ30,
    pub viewport: ViewportQ16,
    pub bg_luma_u16: u16,
}
