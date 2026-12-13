//! Shared VectorUX display backend traits, zero-`f64` Class 0/1A contracts,
//! zero-copy host `f64` scene input, canonical 3D camera rig, analytical `PaintStyle`
//! evaluation, and `f64 -> Q16.16` quantization bridges (`VUX-SPEC-03` §3.5).

#[cfg(feature = "alloc")]
use alloc::vec::Vec;

#[cfg(all(feature = "f64", feature = "alloc"))]
use alloc::string::String;

use vux_bsp::RenderBspSliceQ30;
#[cfg(feature = "alloc")]
use vux_bsp::{INVALID_NODE_U16, RenderBspNodeQ30};

use vux_math::{
    AluCycleCounter, CameraQ30, DisplayClass, Q16, Q16_ONE, Transform3DQ30, Vec2Q16,
    Vec3Q16, VuxError, mat3_q30_vec, q16_add, q16_div, q16_mul, q16_neg, q16_sub,
    round_rne_shift_i64, sat_i32, sha256,
};

#[cfg(feature = "alloc")]
use vux_math::{
    GlyphRunSpanQ16, Plane3DQ30, PositionedGlyphQ16, RenderPrimitiveQ16, ViewportQ16,
};

/// Re-export Layer-0 zero-copy pure-integer Class 0/1A render input.
pub use vux_math::RenderInputQ16;

#[cfg(all(feature = "f64", feature = "alloc"))]
use vux_bsp::{BspTraverseOrder, DynamicSlab, PortalAperture, RenderBsp3D};
#[cfg(all(feature = "f64", feature = "alloc"))]
use vux_font::{GlyphRunSpan, PositionedGlyph};
#[cfg(all(feature = "f64", feature = "alloc"))]
use vux_math::{
    Aabb3D, Camera3D, ContourSeg2D, GradientStop, LinearRgba, OklchColor, PI, PaintStyle,
    PrimitiveGeom, Q16RebaseTransform, RenderPrimitive, Srgb8, TAU, Transform3D, Vec2, Vec3,
    Viewport, abs_f64, floor_f64, linear_srgb_to_srgb8, oklch_to_linear_srgb_clamped,
    q16_from_f64_checked, q30_from_f64_checked, quantize_primitive_to_q16,
    rebase_camera_to_q16_domain, rebase_primitive_to_q16_domain, require_finite, round_ties_even_f64,
    sqrt_f64, tan_f64, wcag_relative_luminance,
};

/// Canonical identifier for all 7 independent "Vector Law" display backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BackendId {
    /// Class 0: Unicode Braille (`U+2800..U+28FF`) & 7-bit ASCII terminal renderer.
    BrailleTty,
    /// Class 1A: Pure-integer Q16.16/Q30 packed 1-bit monochrome OLED/E-Ink framebuffer.
    Mono1Bit,
    /// Class 1B: Pure-Rust software RGBA8 analytical SDF + 3D shaded rasterizer + PNG export.
    RgbRaster,
    /// Class 2: Exact resolution-independent SVG 2.0 parametric path serializer.
    SvgPath,
    /// Class 2: HPGL-2 pen plotter & XY analog oscilloscope DAC with FTB hidden-line clipping.
    PlotterHpgl,
    /// Class 2/3: Deterministic Browser Canvas 2D analytical curve runtime (zero `fillText`).
    Canvas2dJs,
    /// Class 3: WebGL2 GLSL 300 es analytical SDF + Lengyel/Slug banded vector shader runtime.
    Webgl2Sdf,
}

impl BackendId {
    /// Canonical lowercase CLI/receipt identifier string.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BrailleTty => "braille_tty",
            Self::Mono1Bit => "mono_1bit",
            Self::RgbRaster => "rgb_raster",
            Self::SvgPath => "svg_path",
            Self::PlotterHpgl => "plotter_hpgl",
            Self::Canvas2dJs => "canvas2d_js",
            Self::Webgl2Sdf => "webgl2_sdf",
        }
    }

    /// Canonical display hardware class from the 5-tier Vector-Law taxonomy.
    #[inline]
    pub const fn display_class(self) -> DisplayClass {
        match self {
            Self::BrailleTty => DisplayClass::Class0BrailleTty,
            Self::Mono1Bit => DisplayClass::Class1AMono1Bit,
            Self::RgbRaster => DisplayClass::Class1BRgbRaster,
            Self::SvgPath | Self::PlotterHpgl | Self::Canvas2dJs => DisplayClass::Class2Vector,
            Self::Webgl2Sdf => DisplayClass::Class3GpuSdf,
        }
    }
}

/// Immutable deterministic verification receipt emitted by every backend (`VUX-SPEC-03` §3.5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderReceipt {
    pub backend: BackendId,
    pub display_class: DisplayClass,
    pub viewport_w: u32,
    pub viewport_h: u32,
    pub output_bytes: usize,
    pub sha256: [u8; 32],
    /// Structurally constant `0` across all 7 backends (no hardware Z-buffer!).
    pub z_buffer_bytes: usize,
    pub max_bsp_depth_visited: u8,
    pub alu_counter: Option<AluCycleCounter>,
}

/// Pure-integer `#![no_std]` zero-alloc execution report returned by `NoStdBackend::render_q16`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderReportQ16 {
    pub backend: BackendId,
    pub display_class: DisplayClass,
    pub viewport_w: u32,
    pub viewport_h: u32,
    pub bytes_written: usize,
    pub sha256: [u8; 32],
    /// Structurally constant `0` (Tier 2 BSP Painter's order, zero Z-buffer).
    pub z_buffer_bytes: usize,
    pub max_bsp_depth_visited: u8,
    /// Must remain strictly `0` inside `mono_1bit` DDA/scanline inner loops.
    pub inner_loop_64bit_ops: u64,
    /// Weighted ARMv6-M (Cortex-M0+) cycle count (`<= 2.0e6` cycles/frame on `128x64` OLED).
    pub alu_cycles: u64,
    pub alu_counter: AluCycleCounter,
    pub primitives_drawn: u32,
    pub glyphs_drawn: u32,
    /// `true` for degenerate (`0x0`) or semantic-only (`w < 2 || h < 2`) viewports.
    pub semantic_only: bool,
}

impl RenderReportQ16 {
    /// Builds a clean semantic-only/degenerate empty report (`0` bytes, `0` Z-buffer).
    #[inline]
    pub fn empty_semantic(backend: BackendId, viewport_w: u32, viewport_h: u32) -> Self {
        Self {
            backend,
            display_class: backend.display_class(),
            viewport_w,
            viewport_h,
            bytes_written: 0,
            sha256: sha256(&[]),
            z_buffer_bytes: 0,
            max_bsp_depth_visited: 0,
            inner_loop_64bit_ops: 0,
            alu_cycles: 0,
            alu_counter: AluCycleCounter::new(),
            primitives_drawn: 0,
            glyphs_drawn: 0,
            semantic_only: true,
        }
    }

    /// Projects this Class 0/1A report into the unified `RenderReceipt` schema.
    #[inline]
    pub const fn to_receipt(&self) -> RenderReceipt {
        RenderReceipt {
            backend: self.backend,
            display_class: self.display_class,
            viewport_w: self.viewport_w,
            viewport_h: self.viewport_h,
            output_bytes: self.bytes_written,
            sha256: self.sha256,
            z_buffer_bytes: 0,
            max_bsp_depth_visited: self.max_bsp_depth_visited,
            alu_counter: Some(self.alu_counter),
        }
    }
}

/// Zero-`f64`, zero-`alloc` `#![no_std]` display backend contract for Class 0 & Class 1A hardware.
pub trait NoStdBackend {
    fn backend_id(&self) -> BackendId;
    fn display_class(&self) -> DisplayClass;

    /// Renders a pure-integer Q16.16/Q30 scene into caller-provided `out_buf` with zero heap
    /// allocations, zero floating-point operations, and zero Z-buffer bytes.
    fn render_q16(
        &self,
        input: &RenderInputQ16<'_>,
        bsp: Option<&RenderBspSliceQ30<'_>>,
        out_buf: &mut [u8],
    ) -> Result<RenderReportQ16, VuxError>;
}

/// Owned pure-integer quantized scene container borrowing zero-copy into `RenderInputQ16<'_>`.
#[cfg(feature = "alloc")]
#[derive(Debug, Clone)]
pub struct OwnedRenderInputQ16 {
    pub primitives: Vec<RenderPrimitiveQ16>,
    pub glyphs: Vec<PositionedGlyphQ16>,
    pub glyph_runs: Vec<GlyphRunSpanQ16>,
    pub bsp_planes: Vec<Plane3DQ30>,
    pub bsp_nodes: Vec<RenderBspNodeQ30>,
    pub bsp_coplanar_refs: Vec<u16>,
    pub bsp_root: u16,
    pub bsp_max_depth: u8,
    pub camera: CameraQ30,
    pub viewport: ViewportQ16,
    pub bg_luma_u16: u16,
}

#[cfg(feature = "alloc")]
impl OwnedRenderInputQ16 {
    /// Borrows this owned container as a zero-copy `RenderInputQ16<'_>`.
    #[inline]
    pub fn as_ref(&self) -> RenderInputQ16<'_> {
        RenderInputQ16 {
            primitives: &self.primitives,
            glyphs: &self.glyphs,
            glyph_runs: &self.glyph_runs,
            bsp_planes: &self.bsp_planes,
            camera: self.camera,
            viewport: self.viewport,
            bg_luma_u16: self.bg_luma_u16,
        }
    }

    /// Borrows the quantized Tier 2 Q30 Render BSP slice if non-empty.
    #[inline]
    pub fn bsp_slice(&self) -> Option<RenderBspSliceQ30<'_>> {
        if self.bsp_nodes.is_empty() || self.bsp_root == INVALID_NODE_U16 {
            None
        } else {
            Some(RenderBspSliceQ30::new(
                &self.bsp_nodes,
                &self.bsp_coplanar_refs,
                self.bsp_root,
                self.bsp_max_depth,
            ))
        }
    }
}

// ============================================================================
// Pure-Integer Q16.16 / Q2.30 3D Camera Projection Helpers (ZERO f64, ZERO alloc)
// ============================================================================

/// Applies a Q2.30 affine transform (`linear * p + translation`) to `p`.
#[inline]
pub const fn transform_point_q16(xf: &Transform3DQ30, p: Vec3Q16) -> Vec3Q16 {
    mat3_q30_vec(&xf.linear, xf.translation, p)
}

/// Transforms a world-space Q16.16 point into right-handed camera space (`-z` is forward depth).
#[inline]
pub fn world_to_camera_q16(
    cam: &CameraQ30,
    p_world: Vec3Q16,
    counter: Option<&mut AluCycleCounter>,
) -> Vec3Q16 {
    let rel = Vec3Q16::new(
        q16_sub(p_world.x, cam.eye.x),
        q16_sub(p_world.y, cam.eye.y),
        q16_sub(p_world.z, cam.eye.z),
    );
    if let Some(c) = counter {
        c.alu_32 += 9;
        c.mul_64 += 9;
    }
    mat3_q30_vec(&cam.view_rot, Vec3Q16::zero(), rel)
}

/// Clips a camera-space 3D line segment `(a, b)` against the near plane `depth = -z >= z_near`.
///
/// Returns `None` if both endpoints lie behind the near plane.
#[inline]
pub fn clip_segment_near_q16(
    a: Vec3Q16,
    b: Vec3Q16,
    z_near: Q16,
    counter: Option<&mut AluCycleCounter>,
) -> Option<(Vec3Q16, Vec3Q16)> {
    let zn = if z_near.0 <= 0 { Q16(655) } else { z_near }; // >= ~0.01
    let da = q16_neg(a.z);
    let db = q16_neg(b.z);
    let a_in = da.0 >= zn.0;
    let b_in = db.0 >= zn.0;
    if !a_in && !b_in {
        return None;
    }
    if a_in && b_in {
        return Some((a, b));
    }
    let denom = q16_sub(db, da);
    if denom.0 == 0 {
        return None;
    }
    let t = q16_div(q16_sub(zn, da), denom);
    if let Some(c) = counter {
        c.alu_32 += 10;
        c.div_64 += 1;
        c.mul_64 += 2;
        c.branch += 3;
    }
    let ix = q16_add(a.x, q16_mul(t, q16_sub(b.x, a.x)));
    let iy = q16_add(a.y, q16_mul(t, q16_sub(b.y, a.y)));
    let iz = q16_neg(zn);
    let hit = Vec3Q16::new(ix, iy, iz);
    if a_in {
        Some((a, hit))
    } else {
        Some((hit, b))
    }
}

/// Projects a camera-space Q16.16 point into screen/dot `Vec2Q16` coordinates (`[0, w] x [0, h]`).
///
/// Returns `None` if in perspective mode and behind `z_near`.
#[inline]
pub fn project_cam_point_q16(
    cam: &CameraQ30,
    p_cam: Vec3Q16,
    w: i32,
    h: i32,
    counter: Option<&mut AluCycleCounter>,
) -> Option<Vec2Q16> {
    let (ndc_x, ndc_y) = if cam.orthographic {
        if let Some(c) = counter {
            c.mul_64 += 2;
            c.alu_32 += 8;
        }
        (q16_mul(p_cam.x, cam.focal_x), q16_mul(p_cam.y, cam.focal_y))
    } else {
        let zn = if cam.z_near.0 <= 0 { Q16(655) } else { cam.z_near };
        let depth = q16_neg(p_cam.z);
        if depth.0 < zn.0 {
            return None;
        }
        if let Some(c) = counter {
            c.mul_64 += 2;
            c.div_64 += 2;
            c.alu_32 += 8;
            c.branch += 1;
        }
        let nx = q16_div(q16_mul(p_cam.x, cam.focal_x), depth);
        let ny = q16_div(q16_mul(p_cam.y, cam.focal_y), depth);
        (nx, ny)
    };

    // sx = (ndc_x + 1) * w / 2, sy = (1 - ndc_y) * h / 2 in Q16.16.
    let ux = (ndc_x.0 as i64).saturating_add(Q16_ONE.0 as i64);
    let uy = (Q16_ONE.0 as i64).saturating_sub(ndc_y.0 as i64);
    let sx = Q16(sat_i32(round_rne_shift_i64(ux.saturating_mul(w as i64), 1)));
    let sy = Q16(sat_i32(round_rne_shift_i64(uy.saturating_mul(h as i64), 1)));
    Some(Vec2Q16::new(sx, sy))
}

/// Projects a world-space Q16.16 point into screen/dot `Vec2Q16` coordinates.
#[inline]
pub fn project_world_point_q16(
    cam: &CameraQ30,
    p_world: Vec3Q16,
    w: i32,
    h: i32,
    counter: Option<&mut AluCycleCounter>,
) -> Option<Vec2Q16> {
    let mut c_opt = counter;
    let p_cam = world_to_camera_q16(cam, p_world, c_opt.as_deref_mut());
    project_cam_point_q16(cam, p_cam, w, h, c_opt)
}

/// Converts a Q16.16 screen coordinate to nearest integer pixel coordinate via RNE rounding.
#[inline]
pub const fn q16_to_px_i32(v: Q16) -> i32 {
    sat_i32(round_rne_shift_i64(v.0 as i64, 16))
}

/// Clamps an `i32` pixel coordinate into a safe bounding box around `[0, max_dim]` so
/// offscreen projected geometry never overflows 32-bit Bresenham/DDA inner loops.
#[inline]
pub const fn clamp_screen_coord_i32(v: i32, max_dim: i32) -> i32 {
    let margin = 4096;
    let lo = -margin;
    let hi = max_dim.saturating_add(margin);
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

// ============================================================================
// Host `f64 + alloc` Zero-Copy RenderInput, DisplayBackend, CameraRig & Paint
// ============================================================================

/// Zero-copy host `f64` scene render input shared across all 7 display backends.
#[cfg(all(feature = "f64", feature = "alloc"))]
#[derive(Debug, Clone, Copy)]
pub struct RenderInput<'a> {
    pub primitives: &'a [RenderPrimitive],
    pub positioned_glyphs: &'a [PositionedGlyph],
    pub glyph_runs: &'a [GlyphRunSpan],
    pub gradient_stops: &'a [GradientStop],
    pub contour_segs: &'a [ContourSeg2D],
    pub pattern_prims: &'a [RenderPrimitive],
    pub clip_contours: &'a [PrimitiveGeom],
    pub dynamic_slabs: &'a [DynamicSlab],
    pub portals: &'a [PortalAperture],
    pub camera: Camera3D,
    pub viewport: Viewport,
    pub background: OklchColor,
    pub bsp: Option<&'a RenderBsp3D>,
    pub time_sec: f64,
}

#[cfg(all(feature = "f64", feature = "alloc"))]
impl<'a> RenderInput<'a> {
    /// Constructs a canonical `RenderInput` with empty optional resource tables and dark neutral background.
    #[inline]
    pub const fn new(
        primitives: &'a [RenderPrimitive],
        positioned_glyphs: &'a [PositionedGlyph],
        glyph_runs: &'a [GlyphRunSpan],
        camera: Camera3D,
        viewport: Viewport,
    ) -> Self {
        Self {
            primitives,
            positioned_glyphs,
            glyph_runs,
            gradient_stops: &[],
            contour_segs: &[],
            pattern_prims: &[],
            clip_contours: &[],
            dynamic_slabs: &[],
            portals: &[],
            camera,
            viewport,
            background: OklchColor::new(0.08, 0.0, 0.0, 1.0),
            bsp: None,
            time_sec: 0.0,
        }
    }
}

/// Deterministic render output artifact + SHA-256 verification metadata.
#[cfg(all(feature = "f64", feature = "alloc"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderOutput {
    pub backend: BackendId,
    pub display_class: DisplayClass,
    pub viewport_w: u32,
    pub viewport_h: u32,
    pub bytes: Vec<u8>,
    pub mime_type: &'static str,
    pub sha256: [u8; 32],
    pub primitives_drawn: u32,
    pub glyphs_drawn: u32,
    /// Structurally constant `0` across ALL 7 display backends.
    pub z_buffer_bytes: usize,
    pub max_bsp_depth_visited: u8,
    pub semantic_only: bool,
    pub alu_counter: Option<AluCycleCounter>,
}

#[cfg(all(feature = "f64", feature = "alloc"))]
impl RenderOutput {
    /// Constructs a clean empty semantic-only/degenerate output (`0` bytes, `0` Z-buffer).
    #[inline]
    pub fn empty_semantic(
        backend: BackendId,
        mime_type: &'static str,
        viewport: Viewport,
    ) -> Self {
        Self {
            backend,
            display_class: backend.display_class(),
            viewport_w: viewport.width,
            viewport_h: viewport.height,
            bytes: Vec::new(),
            mime_type,
            sha256: sha256(&[]),
            primitives_drawn: 0,
            glyphs_drawn: 0,
            z_buffer_bytes: 0,
            max_bsp_depth_visited: 0,
            semantic_only: true,
            alu_counter: None,
        }
    }

    /// Constructs a populated deterministic `RenderOutput` computing exact SHA-256 over `bytes`.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn from_bytes(
        backend: BackendId,
        mime_type: &'static str,
        viewport: Viewport,
        bytes: Vec<u8>,
        primitives_drawn: u32,
        glyphs_drawn: u32,
        max_bsp_depth_visited: u8,
        alu_counter: Option<AluCycleCounter>,
    ) -> Self {
        let digest = sha256(&bytes);
        Self {
            backend,
            display_class: backend.display_class(),
            viewport_w: viewport.width,
            viewport_h: viewport.height,
            bytes,
            mime_type,
            sha256: digest,
            primitives_drawn,
            glyphs_drawn,
            z_buffer_bytes: 0,
            max_bsp_depth_visited,
            semantic_only: false,
            alu_counter,
        }
    }

    /// Borrows `bytes` as a UTF-8 string slice (for Braille, SVG, HPGL, Canvas2D JS, WebGL2).
    #[inline]
    pub fn as_str(&self) -> Result<&str, VuxError> {
        core::str::from_utf8(&self.bytes).map_err(|_| VuxError::ParseFailure)
    }

    /// Projects this output into the canonical `RenderReceipt` verification struct.
    #[inline]
    pub const fn to_receipt(&self) -> RenderReceipt {
        RenderReceipt {
            backend: self.backend,
            display_class: self.display_class,
            viewport_w: self.viewport_w,
            viewport_h: self.viewport_h,
            output_bytes: self.bytes.len(),
            sha256: self.sha256,
            z_buffer_bytes: 0,
            max_bsp_depth_visited: self.max_bsp_depth_visited,
            alu_counter: self.alu_counter,
        }
    }

    /// Formats the 32-byte SHA-256 digest as lowercase 64-character hex.
    pub fn sha256_hex(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut s = String::with_capacity(64);
        for &b in &self.sha256 {
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 0x0F) as usize] as char);
        }
        s
    }
}

/// Unified host `f64 + alloc` display projection trait implemented by all 7 backends.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub trait DisplayBackend {
    fn backend_id(&self) -> BackendId;
    fn display_class(&self) -> DisplayClass;
    fn render(&self, input: &RenderInput<'_>) -> Result<RenderOutput, VuxError>;
}

// ============================================================================
// Canonical Full-Precision `f64` 3D Camera Rig (Exact Forward <-> Ray Inverse)
// ============================================================================

/// Precomputed camera-relative 3D projection rig guaranteeing algebraic exactness between
/// forward projection (SVG/HPGL/Canvas2D/WebGL2) and primary rays (Class 1B SDF rasterizer).
#[cfg(all(feature = "f64", feature = "alloc"))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraRig {
    pub eye: Vec3,
    pub target: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    pub half_w: f64,
    pub half_h: f64,
    pub ortho_w: f64,
    pub ortho_h: f64,
    pub z_near: f64,
    pub z_far: f64,
    pub zoom: f64,
    pub orthographic: bool,
    pub width: f64,
    pub height: f64,
}

#[cfg(all(feature = "f64", feature = "alloc"))]
impl CameraRig {
    /// Validates and builds a canonical `CameraRig` from `Camera3D` and admissible `Viewport`.
    pub fn from_camera(cam: Camera3D, viewport: Viewport) -> Result<Self, VuxError> {
        cam.eye.require_finite()?;
        cam.target.require_finite()?;
        cam.up.require_finite()?;
        require_finite(cam.fov_y_rad)?;
        require_finite(cam.z_near)?;
        require_finite(cam.z_far)?;
        require_finite(cam.zoom)?;
        require_finite(viewport.dpi_scale)?;

        if viewport.width < 2
            || viewport.height < 2
            || cam.fov_y_rad <= 0.0
            || cam.fov_y_rad >= PI
            || cam.z_near <= 0.0
            || cam.z_far <= cam.z_near
            || cam.zoom <= 0.0
        {
            return Err(VuxError::InvalidDimension);
        }

        let to_target = cam.target - cam.eye;
        let focus_dist = to_target.length();
        let forward = to_target.try_normalize()?;
        let right = forward.cross(cam.up).try_normalize()?;
        let up = right.cross(forward).try_normalize()?;

        let width = viewport.width as f64;
        let height = viewport.height as f64;
        let aspect = width / height;
        let half_h = tan_f64(0.5 * cam.fov_y_rad) / cam.zoom;
        let half_w = half_h * aspect;
        let ortho_h = focus_dist.max(1.0) * half_h;
        let ortho_w = ortho_h * aspect;

        Ok(Self {
            eye: cam.eye,
            target: cam.target,
            right,
            up,
            forward,
            half_w,
            half_h,
            ortho_w,
            ortho_h,
            z_near: cam.z_near,
            z_far: cam.z_far,
            zoom: cam.zoom,
            orthographic: cam.orthographic,
            width,
            height,
        })
    }

    /// Converts a world point into camera-relative basis coordinates `(cx, cy, cz)` where `+cz` is forward.
    #[inline]
    pub fn world_to_cam(&self, p_world: Vec3) -> Vec3 {
        let rel = p_world - self.eye;
        Vec3::new(rel.dot(self.right), rel.dot(self.up), rel.dot(self.forward))
    }

    /// Projects a camera-space point `(cx, cy, cz)` to `(screen_x, screen_y, depth_cz)`.
    #[inline]
    pub fn project_cam(&self, p_cam: Vec3) -> Option<(Vec2, f64)> {
        if self.orthographic {
            let ndc_x = p_cam.x / self.ortho_w;
            let ndc_y = p_cam.y / self.ortho_h;
            let sx = (ndc_x + 1.0) * 0.5 * self.width;
            let sy = (1.0 - ndc_y) * 0.5 * self.height;
            Some((Vec2::new(sx, sy), p_cam.z))
        } else {
            if p_cam.z < self.z_near {
                return None;
            }
            let ndc_x = p_cam.x / (p_cam.z * self.half_w);
            let ndc_y = p_cam.y / (p_cam.z * self.half_h);
            let sx = (ndc_x + 1.0) * 0.5 * self.width;
            let sy = (1.0 - ndc_y) * 0.5 * self.height;
            Some((Vec2::new(sx, sy), p_cam.z))
        }
    }

    /// Projects a world-space point into screen coordinates `(px, py)` and forward depth `cz`.
    #[inline]
    pub fn project_world(&self, p_world: Vec3) -> Option<(Vec2, f64)> {
        self.project_cam(self.world_to_cam(p_world))
    }

    /// Clips a world-space 3D segment `(a, b)` against `cz >= z_near` and projects to 2D screen `(sa, sb)`
    /// along with exact camera-space forward depths `(da, db)` at the clipped endpoints.
    pub fn clip_and_project_segment_with_depth(&self, a: Vec3, b: Vec3) -> Option<(Vec2, Vec2, f64, f64)> {
        let ca = self.world_to_cam(a);
        let cb = self.world_to_cam(b);
        if self.orthographic {
            let (sa, da) = self.project_cam(ca)?;
            let (sb, db) = self.project_cam(cb)?;
            return Some((sa, sb, da, db));
        }
        let zn = self.z_near;
        let a_in = ca.z >= zn;
        let b_in = cb.z >= zn;
        if !a_in && !b_in {
            return None;
        }
        let (pa, pb) = if a_in && b_in {
            (ca, cb)
        } else {
            let dz = cb.z - ca.z;
            if abs_f64(dz) <= 1.0e-15 {
                return None;
            }
            let t = ((zn - ca.z) / dz).clamp(0.0, 1.0);
            let hit = ca.lerp(cb, t);
            if a_in { (ca, hit) } else { (hit, cb) }
        };
        let (sa, da) = self.project_cam(pa)?;
        let (sb, db) = self.project_cam(pb)?;
        Some((sa, sb, da, db))
    }

    /// Clips a world-space 3D segment `(a, b)` against `cz >= z_near` and projects to 2D screen `(sa, sb)`.
    pub fn clip_and_project_segment(&self, a: Vec3, b: Vec3) -> Option<(Vec2, Vec2)> {
        self.clip_and_project_segment_with_depth(a, b)
            .map(|(sa, sb, _, _)| (sa, sb))
    }

    /// Generates the exact world-space primary ray `(origin, unit_dir)` passing through pixel `(px, py)`.
    #[inline]
    pub fn ray_for_pixel(&self, px: f64, py: f64) -> (Vec3, Vec3) {
        let ndc_x = 2.0 * (px / self.width) - 1.0;
        let ndc_y = 1.0 - 2.0 * (py / self.height);
        if self.orthographic {
            let origin =
                self.eye + self.right * (ndc_x * self.ortho_w) + self.up * (ndc_y * self.ortho_h);
            (origin, self.forward)
        } else {
            let dir_raw =
                self.right * (ndc_x * self.half_w) + self.up * (ndc_y * self.half_h) + self.forward;
            let dir = dir_raw.normalized_or(self.forward);
            (self.eye, dir)
        }
    }

    /// World-space pixel footprint size `delta_d` at forward camera depth `depth > 0`.
    #[inline]
    pub fn pixel_footprint_at(&self, depth: f64) -> f64 {
        let d = depth.max(self.z_near);
        if self.orthographic {
            let dx = (2.0 * self.ortho_w) / self.width;
            let dy = (2.0 * self.ortho_h) / self.height;
            if dx >= dy { dx } else { dy }
        } else {
            let dx = (2.0 * d * self.half_w) / self.width;
            let dy = (2.0 * d * self.half_h) / self.height;
            if dx >= dy { dx } else { dy }
        }
    }

    /// Projects an axis-aligned 3D bounding box (transformed by `xf`) into a clipped screen pixel rectangle
    /// `Some((x0, y0, x1, y1))` (inclusive pixel indices), or `None` if wholly outside frustum.
    pub fn project_aabb_screen_bounds(
        &self,
        aabb_min: Vec3,
        aabb_max: Vec3,
        xf: &Transform3D,
        pad_px: i32,
    ) -> Option<(u32, u32, u32, u32)> {
        let corners = [
            Vec3::new(aabb_min.x, aabb_min.y, aabb_min.z),
            Vec3::new(aabb_max.x, aabb_min.y, aabb_min.z),
            Vec3::new(aabb_min.x, aabb_max.y, aabb_min.z),
            Vec3::new(aabb_max.x, aabb_max.y, aabb_min.z),
            Vec3::new(aabb_min.x, aabb_min.y, aabb_max.z),
            Vec3::new(aabb_max.x, aabb_min.y, aabb_max.z),
            Vec3::new(aabb_min.x, aabb_max.y, aabb_max.z),
            Vec3::new(aabb_max.x, aabb_max.y, aabb_max.z),
        ];
        let mut world_c = [Vec3::ZERO; 8];
        let mut cam_c = [Vec3::ZERO; 8];
        let mut any_in = false;
        let mut any_behind = false;
        for i in 0..8 {
            world_c[i] = xf.transform_point(corners[i]);
            cam_c[i] = self.world_to_cam(world_c[i]);
            if self.orthographic || cam_c[i].z >= self.z_near {
                any_in = true;
            } else {
                any_behind = true;
            }
        }
        if !any_in {
            return None;
        }
        let w_max = (self.width as i32) - 1;
        let h_max = (self.height as i32) - 1;
        if any_behind && !self.orthographic {
            // Straddles the near plane: conservatively span full viewport.
            return Some((0, 0, w_max as u32, h_max as u32));
        }

        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for c in cam_c {
            if let Some((s, _)) = self.project_cam(c) {
                if s.x < min_x {
                    min_x = s.x;
                }
                if s.y < min_y {
                    min_y = s.y;
                }
                if s.x > max_x {
                    max_x = s.x;
                }
                if s.y > max_y {
                    max_y = s.y;
                }
            }
        }
        if !min_x.is_finite() || !min_y.is_finite() {
            return None;
        }
        let ix0 = (floor_f64(min_x) as i32).saturating_sub(pad_px);
        let iy0 = (floor_f64(min_y) as i32).saturating_sub(pad_px);
        let ix1 = (floor_f64(max_x) as i32).saturating_add(pad_px + 1);
        let iy1 = (floor_f64(max_y) as i32).saturating_add(pad_px + 1);

        if ix1 < 0 || iy1 < 0 || ix0 > w_max || iy0 > h_max {
            return None;
        }
        Some((
            ix0.clamp(0, w_max) as u32,
            iy0.clamp(0, h_max) as u32,
            ix1.clamp(0, w_max) as u32,
            iy1.clamp(0, h_max) as u32,
        ))
    }
}

// ============================================================================
// Pure `#![no_std]` Bounds-Checked Slicing & Scene Input Finiteness Validation
// ============================================================================

/// Safely borrows `slice[offset .. offset + len]`, returning `Err(VuxError::CorruptStream)`
/// if `offset + len` overflows or lies outside `slice.len()` (`DEF-RT-04`).
#[cfg(all(feature = "f64", feature = "alloc"))]
#[inline]
pub fn checked_subslice<T>(slice: &[T], offset: usize, len: usize) -> Result<&[T], VuxError> {
    let end = offset.checked_add(len).ok_or(VuxError::CorruptStream)?;
    slice.get(offset..end).ok_or(VuxError::CorruptStream)
}

#[cfg(all(feature = "f64", feature = "alloc"))]
#[inline]
fn require_oklch_finite(c: OklchColor) -> Result<(), VuxError> {
    require_finite(c.l)?;
    require_finite(c.c)?;
    require_finite(c.h)?;
    require_finite(c.a)?;
    Ok(())
}

#[cfg(all(feature = "f64", feature = "alloc"))]
#[inline]
fn require_paint_finite(p: PaintStyle) -> Result<(), VuxError> {
    match p {
        PaintStyle::Solid(col) => require_oklch_finite(col),
        PaintStyle::LinearGradient { p0, p1, .. } => {
            p0.require_finite()?;
            p1.require_finite()?;
            Ok(())
        }
        PaintStyle::RadialGradient { c0, r0, c1, r1, .. } => {
            c0.require_finite()?;
            require_finite(r0)?;
            c1.require_finite()?;
            require_finite(r1)?;
            Ok(())
        }
        PaintStyle::Pattern { tile_w, tile_h, .. } => {
            require_finite(tile_w)?;
            require_finite(tile_h)?;
            Ok(())
        }
    }
}

#[cfg(all(feature = "f64", feature = "alloc"))]
fn require_geom_finite(geom: &PrimitiveGeom) -> Result<(), VuxError> {
    match *geom {
        PrimitiveGeom::Line(l) => {
            l.p0.require_finite()?;
            l.p1.require_finite()?;
        }
        PrimitiveGeom::QuadBezier(q) => {
            q.p0.require_finite()?;
            q.p1.require_finite()?;
            q.p2.require_finite()?;
        }
        PrimitiveGeom::CubicBezier(c) => {
            c.p0.require_finite()?;
            c.p1.require_finite()?;
            c.p2.require_finite()?;
            c.p3.require_finite()?;
        }
        PrimitiveGeom::RationalArc(a) => {
            a.p0.require_finite()?;
            a.p1.require_finite()?;
            a.p2.require_finite()?;
            require_finite(a.w0)?;
            require_finite(a.w1)?;
            require_finite(a.w2)?;
        }
        PrimitiveGeom::Superellipse(s) => {
            s.center.require_finite()?;
            s.e1.require_finite()?;
            s.e2.require_finite()?;
            require_finite(s.a)?;
            require_finite(s.b)?;
            require_finite(s.eps)?;
        }
        PrimitiveGeom::Sphere { center, radius } => {
            center.require_finite()?;
            require_finite(radius)?;
            if radius < 0.0 {
                return Err(VuxError::InvalidDimension);
            }
        }
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            radius,
        } => {
            center.require_finite()?;
            half_extents.require_finite()?;
            require_finite(radius)?;
            if half_extents.x < 0.0 || half_extents.y < 0.0 || half_extents.z < 0.0 || radius < 0.0 {
                return Err(VuxError::InvalidDimension);
            }
        }
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            half_depth_z,
            bevel_radius,
        } => {
            center.require_finite()?;
            require_finite(half_extents_xy[0])?;
            require_finite(half_extents_xy[1])?;
            require_finite(corner_radius)?;
            require_finite(half_depth_z)?;
            require_finite(bevel_radius)?;
            if half_extents_xy[0] < 0.0
                || half_extents_xy[1] < 0.0
                || corner_radius < 0.0
                || half_depth_z < 0.0
                || bevel_radius < 0.0
            {
                return Err(VuxError::InvalidDimension);
            }
        }
        PrimitiveGeom::ClosedContour2D {
            z_center,
            half_depth_z,
            ..
        } => {
            require_finite(z_center)?;
            require_finite(half_depth_z)?;
        }
        PrimitiveGeom::Capsule { a, b, radius } => {
            a.require_finite()?;
            b.require_finite()?;
            require_finite(radius)?;
        }
        PrimitiveGeom::Torus {
            center,
            normal,
            major_r,
            minor_r,
        } => {
            center.require_finite()?;
            normal.require_finite()?;
            require_finite(major_r)?;
            require_finite(minor_r)?;
        }
        PrimitiveGeom::Superquadric {
            center,
            semi_axes,
            eps1,
            eps2,
            ..
        } => {
            center.require_finite()?;
            semi_axes.require_finite()?;
            require_finite(eps1)?;
            require_finite(eps2)?;
        }
        PrimitiveGeom::QuadPanel {
            corners,
            corner_radius,
            thickness,
        } => {
            for c in corners {
                c.require_finite()?;
            }
            require_finite(corner_radius)?;
            require_finite(thickness)?;
        }
        PrimitiveGeom::ColorSlice2D {
            center,
            half_extents,
            hue_rad,
        } => {
            center.require_finite()?;
            half_extents.require_finite()?;
            require_finite(hue_rad)?;
        }
    }
    Ok(())
}

/// Validates finiteness of camera, viewport scale, background, `time_sec`, and all primitives,
/// contours, clips, gradient stops, and glyph runs BEFORE any `0x0`/`1x1` semantic-only early
/// return (`DEF-RT-13`).
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn validate_render_input_finite(input: &RenderInput<'_>) -> Result<(), VuxError> {
    input.camera.eye.require_finite()?;
    input.camera.target.require_finite()?;
    input.camera.up.require_finite()?;
    require_finite(input.camera.fov_y_rad)?;
    require_finite(input.camera.z_near)?;
    require_finite(input.camera.z_far)?;
    require_finite(input.camera.zoom)?;
    require_finite(input.viewport.dpi_scale)?;
    require_oklch_finite(input.background)?;
    require_finite(input.time_sec)?;

    for prim in input.primitives {
        prim.transform.require_finite()?;
        prim.aabb.min.require_finite()?;
        prim.aabb.max.require_finite()?;
        require_geom_finite(&prim.geom)?;
        require_paint_finite(prim.material.fill)?;
        require_paint_finite(prim.material.stroke)?;
        require_finite(prim.material.stroke_width)?;
        require_finite(prim.material.bevel_radius)?;
        require_finite(prim.material.sdf_feather)?;
    }

    for clip in input.clip_contours {
        require_geom_finite(clip)?;
    }

    for seg in input.contour_segs {
        match *seg {
            ContourSeg2D::Line { p0, p1 } => {
                p0.require_finite()?;
                p1.require_finite()?;
            }
            ContourSeg2D::Quad { p0, p1, p2 } => {
                p0.require_finite()?;
                p1.require_finite()?;
                p2.require_finite()?;
            }
            ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                p0.require_finite()?;
                p1.require_finite()?;
                p2.require_finite()?;
                p3.require_finite()?;
            }
        }
    }

    for stop in input.gradient_stops {
        require_finite(stop.offset)?;
        require_oklch_finite(stop.color)?;
    }

    for run in input.glyph_runs {
        run.transform.require_finite()?;
        require_oklch_finite(run.color)?;
        require_finite(run.style.size_em)?;
        require_finite(run.style.slant_rad)?;
        require_finite(run.style.extrude_depth)?;
        require_finite(run.style.tracking)?;
    }

    for g in input.positioned_glyphs {
        require_finite(g.pen_x)?;
        require_finite(g.pen_y)?;
        require_finite(g.pen_z)?;
        require_finite(g.scale)?;
        require_finite(g.slant_rad)?;
    }

    Ok(())
}

// ============================================================================
// Pure `#![no_std]` Deterministic Analytical Paint & Color Evaluation
// ============================================================================

/// Pure `#![no_std]` deterministic O(1) Euclidean remainder `x rem_euclid m` (`m > 0`).
#[cfg(all(feature = "f64", feature = "alloc"))]
#[inline]
pub fn rem_euclid_f64(x: f64, m: f64) -> f64 {
    if !x.is_finite() || !m.is_finite() || m <= 0.0 {
        return 0.0;
    }
    let q = floor_f64(x / m);
    if !q.is_finite() || abs_f64(q) >= 4_503_599_627_370_496.0 {
        return 0.0;
    }
    let mut r = x - q * m;
    if r < 0.0 {
        r += m;
        if r < 0.0 {
            r = 0.0;
        }
    }
    if r >= m {
        r -= m;
        if r >= m {
            r = 0.0;
        }
    }
    r
}

/// Shortest-arc perceptual OKLCH interpolation (`t in [0, 1]`) in guaranteed O(1) time
/// (zero unbounded loops even for extreme finite hues like `1.0e18`, `DEF-RT-05`).
#[cfg(all(feature = "f64", feature = "alloc"))]
#[inline]
pub fn oklch_lerp(a: OklchColor, b: OklchColor, t: f64) -> OklchColor {
    let t = t.clamp(0.0, 1.0);
    let dh_raw = b.h - a.h;
    let dh = if dh_raw.is_finite() {
        if abs_f64(dh_raw) >= 4_503_599_627_370_496.0 * TAU {
            // Exact O(1) shortest-arc reduction via 1280-bit Payne-Hanek trig for astronomical finite hues.
            vux_math::atan2_f64(vux_math::sin_f64(dh_raw), vux_math::cos_f64(dh_raw))
        } else {
            rem_euclid_f64(dh_raw + PI, TAU) - PI
        }
    } else {
        0.0
    };
    OklchColor::new(
        a.l + (b.l - a.l) * t,
        a.c + (b.c - a.c) * t,
        a.h + dh * t,
        a.a + (b.a - a.a) * t,
    )
}

/// Evaluates sorted gradient stops at normalized parameter `t in [0, 1]`.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn sample_gradient_stops(
    stops: &[GradientStop],
    offset: u32,
    len: u16,
    t: f64,
) -> Result<LinearRgba, VuxError> {
    let slice = checked_subslice(stops, offset as usize, len as usize)?;
    if slice.is_empty() {
        return Ok(LinearRgba::new(0.5, 0.5, 0.5, 1.0));
    }
    let tc = t.clamp(0.0, 1.0);
    if tc <= slice[0].offset || slice.len() == 1 {
        return oklch_to_linear_srgb_clamped(slice[0].color);
    }
    let last = slice[slice.len() - 1];
    if tc >= last.offset {
        return oklch_to_linear_srgb_clamped(last.color);
    }
    for i in 0..(slice.len() - 1) {
        let s0 = slice[i];
        let s1 = slice[i + 1];
        if tc >= s0.offset && tc <= s1.offset {
            let span = s1.offset - s0.offset;
            let frac = if span > 1.0e-15 {
                (tc - s0.offset) / span
            } else {
                0.0
            };
            return oklch_to_linear_srgb_clamped(oklch_lerp(s0.color, s1.color, frac));
        }
    }
    oklch_to_linear_srgb_clamped(last.color)
}

/// Evaluates any `PaintStyle` (`Solid`, `LinearGradient`, `RadialGradient`, `Pattern` with `rem_euclid_f64`)
/// at normalized surface coordinate `uv`.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn eval_paint_style(
    paint: PaintStyle,
    uv: Vec2,
    stops: &[GradientStop],
    pattern_prims: &[RenderPrimitive],
) -> Result<LinearRgba, VuxError> {
    match paint {
        PaintStyle::Solid(col) => oklch_to_linear_srgb_clamped(col),
        PaintStyle::LinearGradient {
            p0,
            p1,
            stops_offset,
            stops_len,
        } => {
            let d = p1 - p0;
            let denom = d.length_sq();
            let t = if denom > 1.0e-18 {
                (uv - p0).dot(d) / denom
            } else {
                0.0
            };
            sample_gradient_stops(stops, stops_offset, stops_len, t)
        }
        PaintStyle::RadialGradient {
            c0,
            r0,
            c1,
            r1,
            stops_offset,
            stops_len,
        } => {
            let dc = c1 - c0;
            let dr = r1 - r0;
            let dp = uv - c0;
            let t = if dc.length_sq() <= 1.0e-18 {
                let dist = dp.length();
                if abs_f64(dr) > 1.0e-15 {
                    (dist - r0) / dr
                } else if dist <= r0 {
                    0.0
                } else {
                    1.0
                }
            } else {
                // Analytical two-circle radial gradient quadratic:
                // ||(uv - c0) - t*(c1 - c0)||^2 = (r0 + t*(r1 - r0))^2
                let a = dc.length_sq() - dr * dr;
                let b = -2.0 * (dp.dot(dc) + r0 * dr);
                let c = dp.length_sq() - r0 * r0;
                if abs_f64(a) <= 1.0e-15 {
                    if abs_f64(b) > 1.0e-15 { -c / b } else { 0.0 }
                } else {
                    let disc = (b * b - 4.0 * a * c).max(0.0);
                    let root = sqrt_f64(disc);
                    let t1 = (-b + root) / (2.0 * a);
                    let t2 = (-b - root) / (2.0 * a);
                    let r1_ok = r0 + t1 * dr >= 0.0;
                    let r2_ok = r0 + t2 * dr >= 0.0;
                    if r1_ok && (!r2_ok || t1 >= t2) {
                        t1
                    } else if r2_ok {
                        t2
                    } else {
                        t1.max(t2)
                    }
                }
            };
            sample_gradient_stops(stops, stops_offset, stops_len, t)
        }
        PaintStyle::Pattern {
            tile_w,
            tile_h,
            prim_offset,
            prim_len,
        } => {
            let tw = if tile_w > 1.0e-9 && tile_w.is_finite() {
                tile_w
            } else {
                1.0
            };
            let th = if tile_h > 1.0e-9 && tile_h.is_finite() {
                tile_h
            } else {
                1.0
            };
            let tx = rem_euclid_f64(uv.x, tw);
            let ty = rem_euclid_f64(uv.y, th);
            let sub = checked_subslice(pattern_prims, prim_offset as usize, prim_len as usize)?;
            for prim in sub {
                if let PaintStyle::Solid(col) = prim.material.fill {
                    let p = Vec2::new(tx, ty);
                    let hit = match prim.geom {
                        PrimitiveGeom::Sphere { center, radius } => {
                            (p - center.xy()).length() <= radius
                        }
                        PrimitiveGeom::RoundedBox {
                            center,
                            half_extents,
                            ..
                        } => {
                            abs_f64(p.x - center.x) <= half_extents.x
                                && abs_f64(p.y - center.y) <= half_extents.y
                        }
                        PrimitiveGeom::ExtrudedRoundedRect {
                            center,
                            half_extents_xy,
                            ..
                        } => {
                            abs_f64(p.x - center.x) <= half_extents_xy[0]
                                && abs_f64(p.y - center.y) <= half_extents_xy[1]
                        }
                        _ => false,
                    };
                    if hit {
                        return oklch_to_linear_srgb_clamped(col);
                    }
                }
            }
            // Deterministic procedural vector grid fallback inside tile [0, tw) x [0, th).
            let qx = if tx < 0.5 * tw { 0u8 } else { 1u8 };
            let qy = if ty < 0.5 * th { 0u8 } else { 1u8 };
            if (qx ^ qy) == 0 {
                Ok(LinearRgba::new(0.22, 0.28, 0.36, 1.0))
            } else {
                Ok(LinearRgba::new(0.12, 0.16, 0.22, 1.0))
            }
        }
    }
}

/// Evaluates representative solid sRGB8 color for a `PaintStyle` (for stroke/fallback paint).
#[cfg(all(feature = "f64", feature = "alloc"))]
#[inline]
pub fn paint_representative_srgb8(
    paint: PaintStyle,
    stops: &[GradientStop],
) -> Result<Srgb8, VuxError> {
    let lin = match paint {
        PaintStyle::Solid(c) => oklch_to_linear_srgb_clamped(c)?,
        PaintStyle::LinearGradient {
            stops_offset,
            stops_len,
            ..
        }
        | PaintStyle::RadialGradient {
            stops_offset,
            stops_len,
            ..
        } => sample_gradient_stops(stops, stops_offset, stops_len, 0.5)?,
        PaintStyle::Pattern { .. } => LinearRgba::new(0.22, 0.28, 0.36, 1.0),
    };
    Ok(linear_srgb_to_srgb8(lin))
}

// ============================================================================
// Tier 2 BSP Deterministic Visibility Ordering (0-Byte Z-Buffer!)
// ============================================================================

/// Compact zero-`unsafe` seen bitset avoiding heap allocation for scenes up to `4,096` primitives.
#[cfg(all(feature = "f64", feature = "alloc"))]
struct SeenBitset {
    inline: [u64; 64],
    heap: Vec<u64>,
}

#[cfg(all(feature = "f64", feature = "alloc"))]
impl SeenBitset {
    #[inline]
    fn new(n: usize) -> Self {
        let words = n.div_ceil(64);
        if words <= 64 {
            Self {
                inline: [0u64; 64],
                heap: Vec::new(),
            }
        } else {
            Self {
                inline: [0u64; 64],
                heap: alloc::vec![0u64; words],
            }
        }
    }

    #[inline]
    fn words_mut(&mut self) -> &mut [u64] {
        if self.heap.is_empty() {
            &mut self.inline
        } else {
            &mut self.heap
        }
    }

    /// Marks `idx` seen; returns `true` if `idx` was NOT previously seen.
    #[inline]
    fn test_and_set(&mut self, idx: usize) -> bool {
        let word = idx >> 6;
        let mask = 1u64 << (idx & 63);
        let slot = &mut self.words_mut()[word];
        let was_set = (*slot & mask) != 0;
        *slot |= mask;
        !was_set
    }

    #[inline]
    fn clear(&mut self, n: usize) {
        let words = n.div_ceil(64);
        for w in &mut self.words_mut()[..words] {
            *w = 0;
        }
    }
}

/// Resolves exact deterministic primitive emission order using `RenderBsp3D` (when provided)
/// or view-depth sorting fallback, deduplicating straddling BSP references cleanly so
/// `BTF` and `FTB` remain exact order reversals with zero duplicate primitive emissions.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn collect_bsp_order(
    input: &RenderInput<'_>,
    order: BspTraverseOrder,
) -> (Vec<usize>, u8) {
    let n = input.primitives.len();
    if n == 0 {
        return (Vec::new(), 0);
    }

    if let Some(bsp) = input.bsp {
        let mut seen = SeenBitset::new(n);
        match order {
            BspTraverseOrder::FrontToBack => {
                // FrontToBack keeps FIRST occurrence: deduplicate directly on the fly!
                let mut dedup: Vec<usize> = Vec::with_capacity(n);
                let max_depth = if !input.dynamic_slabs.is_empty() {
                    bsp.traverse_two_level(
                        input.camera.eye,
                        order,
                        input.primitives,
                        input.dynamic_slabs,
                        |idx| {
                            let i = idx as usize;
                            if i < n && seen.test_and_set(i) {
                                dedup.push(i);
                            }
                        },
                    );
                    bsp.max_depth
                } else {
                    bsp.as_slice()
                        .traverse_f64_with_stats(input.camera.eye, order, |idx| {
                            let i = idx as usize;
                            if i < n && seen.test_and_set(i) {
                                dedup.push(i);
                            }
                        })
                };
                return (dedup, max_depth);
            }
            BspTraverseOrder::BackToFront => {
                // BackToFront keeps LAST occurrence (exact mirror of FTB). Fast-path zero-duplicate
                // trees directly without a second allocation or reverse pass!
                let mut raw_order: Vec<usize> = Vec::with_capacity(n);
                let mut has_dup = false;
                let max_depth = if !input.dynamic_slabs.is_empty() {
                    bsp.traverse_two_level(
                        input.camera.eye,
                        order,
                        input.primitives,
                        input.dynamic_slabs,
                        |idx| {
                            let i = idx as usize;
                            if i < n {
                                if !seen.test_and_set(i) {
                                    has_dup = true;
                                }
                                raw_order.push(i);
                            }
                        },
                    );
                    bsp.max_depth
                } else {
                    bsp.as_slice()
                        .traverse_f64_with_stats(input.camera.eye, order, |idx| {
                            let i = idx as usize;
                            if i < n {
                                if !seen.test_and_set(i) {
                                    has_dup = true;
                                }
                                raw_order.push(i);
                            }
                        })
                };
                if !has_dup {
                    return (raw_order, max_depth);
                }
                seen.clear(n);
                let mut dedup = Vec::with_capacity(n);
                for &idx in raw_order.iter().rev() {
                    if seen.test_and_set(idx) {
                        dedup.push(idx);
                    }
                }
                dedup.reverse();
                return (dedup, max_depth);
            }
        }
    }

    // No pre-built BSP supplied: sort by forward camera depth with deterministic ID tie-breaker.
    let forward = (input.camera.target - input.camera.eye).normalized_or(Vec3::new(0.0, 0.0, -1.0));
    let mut keyed: Vec<(f64, u32, usize)> = Vec::with_capacity(n);
    for (idx, prim) in input.primitives.iter().enumerate() {
        let world_c = prim.transform.transform_point(prim.aabb.center());
        let depth = (world_c - input.camera.eye).dot(forward);
        keyed.push((depth, prim.id, idx));
    }
    match order {
        BspTraverseOrder::BackToFront => {
            keyed.sort_by(|a, b| {
                b.0.total_cmp(&a.0)
                    .then_with(|| a.1.cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            });
        }
        BspTraverseOrder::FrontToBack => {
            keyed.sort_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| a.1.cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            });
        }
    }
    (keyed.into_iter().map(|(_, _, i)| i).collect(), 0)
}

// ============================================================================
// Host `f64` -> Class 0/1A Pure-Integer `OwnedRenderInputQ16` Bridge
// ============================================================================

#[cfg(all(feature = "f64", feature = "alloc"))]
fn build_camera_q30(rig: &CameraRig) -> Result<CameraQ30, VuxError> {
    // Right-handed camera convention: row 0 = right, row 1 = up, row 2 = -forward (so -cam.z == forward depth).
    let rows = [
        [
            q30_from_f64_checked(rig.right.x)?,
            q30_from_f64_checked(rig.right.y)?,
            q30_from_f64_checked(rig.right.z)?,
        ],
        [
            q30_from_f64_checked(rig.up.x)?,
            q30_from_f64_checked(rig.up.y)?,
            q30_from_f64_checked(rig.up.z)?,
        ],
        [
            q30_from_f64_checked(-rig.forward.x)?,
            q30_from_f64_checked(-rig.forward.y)?,
            q30_from_f64_checked(-rig.forward.z)?,
        ],
    ];
    let focal_y_f = if rig.orthographic {
        (1.0 / rig.ortho_h).clamp(1.0e-4, 128.0)
    } else {
        (1.0 / rig.half_h).clamp(1.0e-4, 128.0)
    };
    let focal_x_f = if rig.orthographic {
        (1.0 / rig.ortho_w).clamp(1.0e-4, 128.0)
    } else {
        (1.0 / rig.half_w).clamp(1.0e-4, 128.0)
    };
    let eye_q16 = Vec3Q16::new(
        q16_from_f64_checked(rig.eye.x.clamp(-128.0, 128.0))?,
        q16_from_f64_checked(rig.eye.y.clamp(-128.0, 128.0))?,
        q16_from_f64_checked(rig.eye.z.clamp(-128.0, 128.0))?,
    );
    Ok(CameraQ30 {
        eye: eye_q16,
        view_rot: vux_math::Mat3Q30 { rows },
        focal_x: q16_from_f64_checked(focal_x_f)?,
        focal_y: q16_from_f64_checked(focal_y_f)?,
        z_near: q16_from_f64_checked(rig.z_near.clamp(0.001, 128.0))?,
        orthographic: rig.orthographic,
    })
}

#[cfg(all(feature = "f64", feature = "alloc"))]
fn project_glyphs_to_q16(
    rig: &CameraRig,
    positioned_glyphs: &[PositionedGlyph],
    runs_in: &[GlyphRunSpan],
    glyph_grid_w: f64,
    glyph_grid_h: f64,
) -> Result<(Vec<PositionedGlyphQ16>, Vec<GlyphRunSpanQ16>), VuxError> {
    let scale_x_grid = glyph_grid_w / rig.width;
    let scale_y_grid = glyph_grid_h / rig.height;
    let mut glyphs = Vec::with_capacity(positioned_glyphs.len());
    let mut glyph_runs = Vec::with_capacity(runs_in.len());
    for run in runs_in {
        let start_src = run.start as usize;
        let end_src = start_src
            .saturating_add(run.len as usize)
            .min(positioned_glyphs.len());
        if start_src >= end_src {
            continue;
        }
        let luma = wcag_relative_luminance(run.color)?;
        let luma_u16 = round_ties_even_f64(luma.clamp(0.0, 1.0) * 65_535.0)
            .clamp(0.0, 65_535.0) as u16;
        let run_start = glyphs.len().min(u16::MAX as usize) as u16;
        let mut run_len = 0u16;
        for g in &positioned_glyphs[start_src..end_src] {
            let p_base = run
                .transform
                .transform_point(Vec3::new(g.pen_x, g.pen_y, g.pen_z));
            let p_top = run
                .transform
                .transform_point(Vec3::new(g.pen_x, g.pen_y + g.scale, g.pen_z));
            if let (Some((sb, _)), Some((st, _))) =
                (rig.project_world(p_base), rig.project_world(p_top))
            {
                let gx = (sb.x * scale_x_grid).clamp(-16_384.0, 16_384.0);
                let gy = (sb.y * scale_y_grid).clamp(-16_384.0, 16_384.0);
                let px_h = ((sb.y - st.y) * scale_y_grid).abs().clamp(1.0, 4096.0);
                glyphs.push(PositionedGlyphQ16 {
                    glyph_idx: g.glyph_idx,
                    pen_x: Q16(round_ties_even_f64(gx * 65_536.0) as i32),
                    pen_y: Q16(round_ties_even_f64(gy * 65_536.0) as i32),
                    scale_q16: Q16(round_ties_even_f64(px_h * 65_536.0) as i32),
                    weight: g.weight,
                    flags: if g.is_combining { 1 } else { 0 },
                });
                run_len = run_len.saturating_add(1);
            }
        }
        if run_len > 0 {
            let size_px = glyphs[run_start as usize].scale_q16;
            glyph_runs.push(GlyphRunSpanQ16 {
                start: run_start,
                len: run_len,
                luma_u16,
                weight: run.style.weight,
                size_q16: size_px,
            });
        }
    }
    Ok((glyphs, glyph_runs))
}

/// Quantizes a host `RenderInput<'_>` into a verified pure-integer `OwnedRenderInputQ16`
/// projecting 3D glyph runs into the target 2D integer grid (`glyph_grid_w x glyph_grid_h`).
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn quantize_scene_to_q16_with_glyph_grid(
    input: &RenderInput<'_>,
    glyph_grid_w: f64,
    glyph_grid_h: f64,
) -> Result<OwnedRenderInputQ16, VuxError> {
    let rig = CameraRig::from_camera(input.camera, input.viewport)?;
    let camera_q30 = build_camera_q30(&rig)?;

    let mut primitives = Vec::with_capacity(input.primitives.len());
    for p in input.primitives {
        primitives.push(quantize_primitive_to_q16(p)?);
    }

    let (glyphs, glyph_runs) = project_glyphs_to_q16(
        &rig,
        input.positioned_glyphs,
        input.glyph_runs,
        glyph_grid_w,
        glyph_grid_h,
    )?;

    let (bsp_nodes, bsp_coplanar_refs, bsp_root, bsp_max_depth) = if let Some(bsp) = input.bsp {
        bsp.quantize_to_q30()?
    } else {
        (Vec::new(), Vec::new(), INVALID_NODE_U16, 0)
    };
    let bsp_planes: Vec<Plane3DQ30> = bsp_nodes.iter().map(|n| n.plane).collect();

    let bg_luma = wcag_relative_luminance(input.background)?;
    let bg_luma_u16 = round_ties_even_f64(bg_luma.clamp(0.0, 1.0) * 65_535.0)
        .clamp(0.0, 65_535.0) as u16;

    let vw = u16::try_from(input.viewport.width).map_err(|_| VuxError::DomainOverflow)?;
    let vh = u16::try_from(input.viewport.height).map_err(|_| VuxError::DomainOverflow)?;

    Ok(OwnedRenderInputQ16 {
        primitives,
        glyphs,
        glyph_runs,
        bsp_planes,
        bsp_nodes,
        bsp_coplanar_refs,
        bsp_root,
        bsp_max_depth,
        camera: camera_q30,
        viewport: ViewportQ16::new(vw, vh, input.viewport.bit_depth.clamp(1, 4)),
        bg_luma_u16,
    })
}

/// Host bridge quantizing a full-precision `RenderInput<'_>` into a verified pure-integer
/// `OwnedRenderInputQ16` (`VUX-SPEC-03` §3.5.1).
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn quantize_scene_to_q16(input: &RenderInput<'_>) -> Result<OwnedRenderInputQ16, VuxError> {
    quantize_scene_to_q16_with_glyph_grid(
        input,
        input.viewport.width as f64,
        input.viewport.height as f64,
    )
}

/// Domain-rebased host `f64 -> Q16.16 / Q2.30` bridge supporting deep-world (`±1e6+`) and
/// ultra-deep-zoom (`<< 1.0`) scenes losslessly inside `D_Q = [-128, +128]`.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn quantize_scene_to_q16_rebased(
    input: &RenderInput<'_>,
) -> Result<(OwnedRenderInputQ16, Q16RebaseTransform), VuxError> {
    let rig_orig = CameraRig::from_camera(input.camera, input.viewport)?;
    let bounds = if let Some(first) = input.primitives.first() {
        let mut b = first.aabb;
        for p in &input.primitives[1..] {
            b = b.union(&p.aabb);
        }
        b
    } else {
        Aabb3D::from_point(input.camera.target)
    };
    let xf = Q16RebaseTransform::from_bounds(bounds, input.camera.eye)?;
    if xf == Q16RebaseTransform::IDENTITY {
        return Ok((quantize_scene_to_q16(input)?, xf));
    }

    let cam_rebased = rebase_camera_to_q16_domain(input.camera, &xf)?;
    let rig_q = CameraRig::from_camera(cam_rebased, input.viewport)?;
    let camera_q30 = build_camera_q30(&rig_q)?;

    let mut primitives = Vec::with_capacity(input.primitives.len());
    for p in input.primitives {
        let rp = rebase_primitive_to_q16_domain(p, &xf)?;
        primitives.push(quantize_primitive_to_q16(&rp)?);
    }

    let (glyphs, glyph_runs) = project_glyphs_to_q16(
        &rig_orig,
        input.positioned_glyphs,
        input.glyph_runs,
        input.viewport.width as f64,
        input.viewport.height as f64,
    )?;

    let (bsp_nodes, bsp_coplanar_refs, bsp_root, bsp_max_depth) = if let Some(bsp) = input.bsp {
        bsp.quantize_to_q30_rebased(xf.origin, xf.inv_scale)?
    } else {
        (Vec::new(), Vec::new(), INVALID_NODE_U16, 0)
    };
    let bsp_planes: Vec<Plane3DQ30> = bsp_nodes.iter().map(|n| n.plane).collect();

    let bg_luma = wcag_relative_luminance(input.background)?;
    let bg_luma_u16 = round_ties_even_f64(bg_luma.clamp(0.0, 1.0) * 65_535.0)
        .clamp(0.0, 65_535.0) as u16;

    let vw = u16::try_from(input.viewport.width).map_err(|_| VuxError::DomainOverflow)?;
    let vh = u16::try_from(input.viewport.height).map_err(|_| VuxError::DomainOverflow)?;

    Ok((
        OwnedRenderInputQ16 {
            primitives,
            glyphs,
            glyph_runs,
            bsp_planes,
            bsp_nodes,
            bsp_coplanar_refs,
            bsp_root,
            bsp_max_depth,
            camera: camera_q30,
            viewport: ViewportQ16::new(vw, vh, input.viewport.bit_depth.clamp(1, 4)),
            bg_luma_u16,
        },
        xf,
    ))
}

// ============================================================================
// Pure `#![no_std]` Deterministic Text & Numeric Formatting Helpers
// ============================================================================

/// Appends a deterministic decimal representation of `v` rounded to `decimals` places
/// (normalizing `-0.0` strictly to `"0"`, stripping redundant trailing zeros).
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn push_f64_fixed(out: &mut String, v: f64, decimals: u8) {
    use core::fmt::Write;
    if !v.is_finite() {
        out.push('0');
        return;
    }
    let d = decimals.min(6) as u32;
    let scale = 10u64.pow(d);
    let clamped = v.clamp(-1.0e11, 1.0e11);
    let scaled_f = round_ties_even_f64(clamped * (scale as f64));
    let scaled = scaled_f as i64;
    if scaled == 0 {
        out.push('0');
        return;
    }
    if scaled < 0 {
        out.push('-');
    }
    let mag = scaled.unsigned_abs();
    let int_part = mag / scale;
    let mut frac_part = mag % scale;
    let _ = write!(out, "{int_part}");
    if frac_part != 0 && d > 0 {
        out.push('.');
        let mut div = scale / 10;
        let mut digits = [b'0'; 6];
        let mut len = 0usize;
        while div > 0 {
            let dig = (frac_part / div) as u8;
            frac_part %= div;
            digits[len] = b'0' + dig;
            len += 1;
            div /= 10;
        }
        while len > 0 && digits[len - 1] == b'0' {
            len -= 1;
        }
        for &ch in &digits[..len] {
            out.push(ch as char);
        }
    }
}

/// Appends `#rrggbb` lowercase hex color string.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn push_srgb_hex(out: &mut String, c: Srgb8) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push('#');
    for b in [c.r, c.g, c.b] {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
}

/// Appends `rgba(r,g,b,a)` CSS/Canvas2D color string deterministically.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn push_srgb_rgba_css(out: &mut String, c: Srgb8) {
    use core::fmt::Write;
    let _ = write!(out, "rgba({},{},{},", c.r, c.g, c.b);
    push_f64_fixed(out, (c.a as f64) / 255.0, 4);
    out.push(')');
}

/// Converts a 2D circular arc `(p0, p1, bulge = tan(sweep/4))` into 1..=4 exact analytical
/// quadratic Bézier curves (`QuadCurve2D`-equivalent `(a, ctrl, b)` tuples) using `det_f64`.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn arc_to_quads_2d<F: FnMut(Vec2, Vec2, Vec2)>(p0: Vec2, p1: Vec2, bulge: f64, mut emit: F) {
    let d = p1 - p0;
    let chord = d.length();
    if chord <= 1.0e-12 || abs_f64(bulge) <= 1.0e-9 {
        let mid = Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.y + p1.y));
        emit(p0, mid, p1);
        return;
    }
    let sweep = 4.0 * vux_math::atan_f64(bulge);
    // Split into up to 4 sub-arcs each <= pi/2 so quadratic rational approximation is razor-sharp.
    let segs = ((abs_f64(sweep) / (0.5 * PI)) as usize + 1).clamp(1, 8);
    let mid_chord = Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.y + p1.y));
    let n = Vec2::new(-d.y / chord, d.x / chord);
    let h = chord * (1.0 - bulge * bulge) / (4.0 * bulge);
    let center = mid_chord + n * h;
    let radius = (p0 - center).length();
    let a0 = vux_math::atan2_f64(p0.y - center.y, p0.x - center.x);
    let step = sweep / (segs as f64);
    let half_step = 0.5 * step;
    let cos_half = vux_math::cos_f64(half_step);
    let ctrl_r = if abs_f64(cos_half) > 1.0e-9 {
        radius / cos_half
    } else {
        radius
    };

    for i in 0..segs {
        let ang0 = a0 + (i as f64) * step;
        let ang1 = ang0 + step;
        let angm = ang0 + half_step;
        let q0 = if i == 0 {
            p0
        } else {
            Vec2::new(
                center.x + radius * vux_math::cos_f64(ang0),
                center.y + radius * vux_math::sin_f64(ang0),
            )
        };
        let q2 = if i + 1 == segs {
            p1
        } else {
            Vec2::new(
                center.x + radius * vux_math::cos_f64(ang1),
                center.y + radius * vux_math::sin_f64(ang1),
            )
        };
        let q1 = Vec2::new(
            center.x + ctrl_r * vux_math::cos_f64(angm),
            center.y + ctrl_r * vux_math::sin_f64(angm),
        );
        emit(q0, q1, q2);
    }
}
