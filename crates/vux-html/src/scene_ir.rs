//! Frozen compiled 3D `SceneIr`, `CompileCtx<'a>` element-team builder API, native vector
//! media codecs (`.vux-img` / `.vux-vid`), semantic AST records, and 3D Spring-Damper
//! interactive state records (`VUX-SPEC-03` §3.4.1).

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vux_bsp::{DynamicSlab, PortalAperture, RenderBsp3D};
use vux_font::{FontMode, FontStyle, GlyphRunSpan, PositionedGlyph, shape_text_run};
use vux_math::{
    Aabb3D, ContourSeg2D, CubicBezier3D, DisplayClass, GradientStop, Line3D, MaterialStyle,
    OklchColor, PaintStyle, PrimitiveGeom, QuadBezier3D, RenderPrimitive, SpringParams,
    SpringState, Transform3D, Vec2, Vec3, Viewport, VuxDiagnostic, VuxError, VuxWarningCode,
    crc32_ieee, require_finite, spring_eval_f64, spring_settle_time,
};

use crate::aria::{VuxAriaNode, VuxAriaTree};
use crate::canvas_ring::VuxEquationCanvas;
use crate::layout3d::{LayoutBox3D, ZLayerAllocator};
use crate::parser::{ComputedStyle3D, DomNode, DomTree, NodeId};
use crate::tags::{HtmlTag, InputType, InteractiveApiFlag, VuxElementKind};

/// Binary magic header for native `.vux-img` vector image assets (`"VUXI\x01\x00"`).
pub const VUX_IMG_MAGIC: [u8; 6] = [b'V', b'U', b'X', b'I', 1, 0];

/// Binary magic header for native `.vux-vid` vector video assets (`"VUXV\x01\x00"`).
pub const VUX_VID_MAGIC: [u8; 6] = [b'V', b'U', b'X', b'V', 1, 0];

/// Returned by each `w1..w5` element compiler to control iterative DOM descent (`DEF-P3-06`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildControl {
    /// Continue iterating into this node's DOM children.
    Descend,
    /// Do NOT descend into DOM children (used by `<head>`, `<style>`, `<script>`, `<template>`,
    /// closed `<details>`, closed `<dialog>`, `<svg>`, `<math>`, `<iframe>`, `<canvas>`).
    SkipChildren,
}

/// Analytical convex polygon with affine OKLCH color gradients (`.vux-img` atom).
#[derive(Debug, Clone, PartialEq)]
pub struct VuxImagePolygon {
    pub vertices: Vec<Vec2>,
    pub base_color: OklchColor,
    /// Affine lightness gradient `(dL/dx, dL/dy)`.
    pub grad_l: [f64; 2],
    /// Affine chroma gradient `(dC/dx, dC/dy)`.
    pub grad_c: [f64; 2],
}

/// Native vector image asset (`.vux-img`) storing strictly analytical polygons and primitives
/// with measured reconstruction fidelity — ZERO raw pixel buffers stored!
#[derive(Debug, Clone, PartialEq)]
pub struct VuxImageAsset {
    pub width: f64,
    pub height: f64,
    pub polygons: Vec<VuxImagePolygon>,
    pub primitives: Vec<RenderPrimitive>,
    /// Measured RGBA reconstruction Root Mean Squared Error on `[0, 255]` scale (`0.0` = exact).
    pub rmse: f64,
    /// Measured Peak Signal-to-Noise Ratio in dB (capped finitely at `120.0` dB for lossless).
    pub psnr_db: f64,
}

impl VuxImageAsset {
    /// Serializes this `.vux-img` asset into deterministic little-endian binary format with CRC32.
    pub fn encode_vux_img(&self) -> Result<Vec<u8>, VuxError> {
        require_finite(self.width)?;
        require_finite(self.height)?;
        require_finite(self.rmse)?;
        require_finite(self.psnr_db)?;
        let mut buf = Vec::with_capacity(64 + self.polygons.len() * 96);
        buf.extend_from_slice(&VUX_IMG_MAGIC);
        buf.extend_from_slice(&self.width.to_le_bytes());
        buf.extend_from_slice(&self.height.to_le_bytes());
        buf.extend_from_slice(&self.rmse.to_le_bytes());
        buf.extend_from_slice(&self.psnr_db.to_le_bytes());
        let poly_count = u32::try_from(self.polygons.len()).map_err(|_| {
            VuxError::ResourceLimitExceeded {
                limit: u32::MAX as usize,
                requested: self.polygons.len(),
            }
        })?;
        buf.extend_from_slice(&poly_count.to_le_bytes());
        for poly in &self.polygons {
            poly.base_color.require_finite()?;
            require_finite(poly.grad_l[0])?;
            require_finite(poly.grad_l[1])?;
            require_finite(poly.grad_c[0])?;
            require_finite(poly.grad_c[1])?;
            let vcount = u16::try_from(poly.vertices.len()).map_err(|_| {
                VuxError::ResourceLimitExceeded {
                    limit: u16::MAX as usize,
                    requested: poly.vertices.len(),
                }
            })?;
            buf.extend_from_slice(&vcount.to_le_bytes());
            for v in &poly.vertices {
                v.require_finite()?;
                buf.extend_from_slice(&v.x.to_le_bytes());
                buf.extend_from_slice(&v.y.to_le_bytes());
            }
            buf.extend_from_slice(&poly.base_color.l.to_le_bytes());
            buf.extend_from_slice(&poly.base_color.c.to_le_bytes());
            buf.extend_from_slice(&poly.base_color.h.to_le_bytes());
            buf.extend_from_slice(&poly.base_color.a.to_le_bytes());
            buf.extend_from_slice(&poly.grad_l[0].to_le_bytes());
            buf.extend_from_slice(&poly.grad_l[1].to_le_bytes());
            buf.extend_from_slice(&poly.grad_c[0].to_le_bytes());
            buf.extend_from_slice(&poly.grad_c[1].to_le_bytes());
        }
        let crc = crc32_ieee(&buf);
        buf.extend_from_slice(&crc.to_le_bytes());
        Ok(buf)
    }

    /// Decodes and checksum-validates a `.vux-img` binary payload into a `VuxImageAsset`.
    pub fn decode_vux_img(bytes: &[u8]) -> Result<Self, VuxError> {
        if bytes.len() < 46 {
            return Err(VuxError::InvalidFormat);
        }
        if bytes[0..6] != VUX_IMG_MAGIC {
            return Err(VuxError::InvalidFormat);
        }
        let payload_len = bytes.len() - 4;
        let expected_crc = u32::from_le_bytes([
            bytes[payload_len],
            bytes[payload_len + 1],
            bytes[payload_len + 2],
            bytes[payload_len + 3],
        ]);
        if crc32_ieee(&bytes[..payload_len]) != expected_crc {
            return Err(VuxError::ChecksumMismatch);
        }
        let mut pos = 6usize;
        let width = read_f64_le(&bytes[..payload_len], &mut pos)?;
        let height = read_f64_le(&bytes[..payload_len], &mut pos)?;
        let rmse = read_f64_le(&bytes[..payload_len], &mut pos)?;
        let psnr_db = read_f64_le(&bytes[..payload_len], &mut pos)?;
        let poly_count = read_u32_le(&bytes[..payload_len], &mut pos)? as usize;
        if poly_count > 1_000_000 {
            return Err(VuxError::ResourceLimitExceeded {
                limit: 1_000_000,
                requested: poly_count,
            });
        }
        let mut polygons = Vec::with_capacity(poly_count.min(4096));
        for _ in 0..poly_count {
            let vcount = read_u16_le(&bytes[..payload_len], &mut pos)? as usize;
            let mut vertices = Vec::with_capacity(vcount);
            for _ in 0..vcount {
                let x = read_f64_le(&bytes[..payload_len], &mut pos)?;
                let y = read_f64_le(&bytes[..payload_len], &mut pos)?;
                vertices.push(Vec2::new(x, y));
            }
            let l = read_f64_le(&bytes[..payload_len], &mut pos)?;
            let c = read_f64_le(&bytes[..payload_len], &mut pos)?;
            let h = read_f64_le(&bytes[..payload_len], &mut pos)?;
            let a = read_f64_le(&bytes[..payload_len], &mut pos)?;
            let gl0 = read_f64_le(&bytes[..payload_len], &mut pos)?;
            let gl1 = read_f64_le(&bytes[..payload_len], &mut pos)?;
            let gc0 = read_f64_le(&bytes[..payload_len], &mut pos)?;
            let gc1 = read_f64_le(&bytes[..payload_len], &mut pos)?;
            polygons.push(VuxImagePolygon {
                vertices,
                base_color: OklchColor::new(l, c, h, a),
                grad_l: [gl0, gl1],
                grad_c: [gc0, gc1],
            });
        }
        if pos != payload_len {
            return Err(VuxError::CorruptStream);
        }
        let primitives = polygons_to_primitives(&polygons, 0, 0.0);
        Ok(Self {
            width,
            height,
            polygons,
            primitives,
            rmse,
            psnr_db,
        })
    }
}

/// Keyframe of a native `.vux-vid` vector video stream (centroid-aligned OT SDF morphing).
#[derive(Debug, Clone, PartialEq)]
pub struct VuxVideoKeyframe {
    pub time_sec: f64,
    pub centroid: Vec3,
    pub frame: VuxImageAsset,
}

/// Native vector video asset (`.vux-vid`) built strictly from vector keyframes.
#[derive(Debug, Clone, PartialEq)]
pub struct VuxVideoAsset {
    pub duration_sec: f64,
    pub width: f64,
    pub height: f64,
    pub keyframes: Vec<VuxVideoKeyframe>,
}

impl VuxVideoAsset {
    /// Serializes this `.vux-vid` asset into deterministic little-endian binary format with CRC32.
    pub fn encode_vux_vid(&self) -> Result<Vec<u8>, VuxError> {
        require_finite(self.duration_sec)?;
        require_finite(self.width)?;
        require_finite(self.height)?;
        let mut buf = Vec::with_capacity(64 + self.keyframes.len() * 128);
        buf.extend_from_slice(&VUX_VID_MAGIC);
        buf.extend_from_slice(&self.duration_sec.to_le_bytes());
        buf.extend_from_slice(&self.width.to_le_bytes());
        buf.extend_from_slice(&self.height.to_le_bytes());
        let kf_count = u32::try_from(self.keyframes.len()).map_err(|_| {
            VuxError::ResourceLimitExceeded {
                limit: u32::MAX as usize,
                requested: self.keyframes.len(),
            }
        })?;
        buf.extend_from_slice(&kf_count.to_le_bytes());
        for kf in &self.keyframes {
            require_finite(kf.time_sec)?;
            kf.centroid.require_finite()?;
            let frame_bytes = kf.frame.encode_vux_img()?;
            let flen = u32::try_from(frame_bytes.len()).map_err(|_| {
                VuxError::ResourceLimitExceeded {
                    limit: u32::MAX as usize,
                    requested: frame_bytes.len(),
                }
            })?;
            buf.extend_from_slice(&kf.time_sec.to_le_bytes());
            buf.extend_from_slice(&kf.centroid.x.to_le_bytes());
            buf.extend_from_slice(&kf.centroid.y.to_le_bytes());
            buf.extend_from_slice(&kf.centroid.z.to_le_bytes());
            buf.extend_from_slice(&flen.to_le_bytes());
            buf.extend_from_slice(&frame_bytes);
        }
        let crc = crc32_ieee(&buf);
        buf.extend_from_slice(&crc.to_le_bytes());
        Ok(buf)
    }

    /// Decodes and checksum-validates a `.vux-vid` binary payload into a `VuxVideoAsset`.
    pub fn decode_vux_vid(bytes: &[u8]) -> Result<Self, VuxError> {
        if bytes.len() < 38 || bytes[0..6] != VUX_VID_MAGIC {
            return Err(VuxError::InvalidFormat);
        }
        let payload_len = bytes.len() - 4;
        let expected_crc = u32::from_le_bytes([
            bytes[payload_len],
            bytes[payload_len + 1],
            bytes[payload_len + 2],
            bytes[payload_len + 3],
        ]);
        if crc32_ieee(&bytes[..payload_len]) != expected_crc {
            return Err(VuxError::ChecksumMismatch);
        }
        let mut pos = 6usize;
        let duration_sec = read_f64_le(&bytes[..payload_len], &mut pos)?;
        let width = read_f64_le(&bytes[..payload_len], &mut pos)?;
        let height = read_f64_le(&bytes[..payload_len], &mut pos)?;
        let kf_count = read_u32_le(&bytes[..payload_len], &mut pos)? as usize;
        if kf_count > 100_000 {
            return Err(VuxError::ResourceLimitExceeded {
                limit: 100_000,
                requested: kf_count,
            });
        }
        let mut keyframes = Vec::with_capacity(kf_count.min(256));
        let mut prev_time: Option<f64> = None;
        for _ in 0..kf_count {
            let time_sec = read_f64_le(&bytes[..payload_len], &mut pos)?;
            require_finite(time_sec)?;
            if let Some(pt) = prev_time
                && time_sec < pt
            {
                return Err(VuxError::InvalidFormat);
            }
            prev_time = Some(time_sec);
            let cx = read_f64_le(&bytes[..payload_len], &mut pos)?;
            let cy = read_f64_le(&bytes[..payload_len], &mut pos)?;
            let cz = read_f64_le(&bytes[..payload_len], &mut pos)?;
            require_finite(cx)?;
            require_finite(cy)?;
            require_finite(cz)?;
            let flen = read_u32_le(&bytes[..payload_len], &mut pos)? as usize;
            let end = pos.checked_add(flen).ok_or(VuxError::CorruptStream)?;
            if end > payload_len {
                return Err(VuxError::CorruptStream);
            }
            let frame = VuxImageAsset::decode_vux_img(&bytes[pos..end])?;
            pos = end;
            keyframes.push(VuxVideoKeyframe {
                time_sec,
                centroid: Vec3::new(cx, cy, cz),
                frame,
            });
        }
        if pos != payload_len {
            return Err(VuxError::CorruptStream);
        }
        Ok(Self {
            duration_sec,
            width,
            height,
            keyframes,
        })
    }
}

/// Converts polygon list into `RenderPrimitive` quads for direct scene insertion.
pub fn polygons_to_primitives(
    polygons: &[VuxImagePolygon],
    dom_node_id: u32,
    z_plane: f64,
) -> Vec<RenderPrimitive> {
    let mut prims = Vec::with_capacity(polygons.len());
    for (idx, poly) in polygons.iter().enumerate() {
        if poly.vertices.len() < 3 {
            continue;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for v in &poly.vertices {
            if v.x < min_x {
                min_x = v.x;
            }
            if v.y < min_y {
                min_y = v.y;
            }
            if v.x > max_x {
                max_x = v.x;
            }
            if v.y > max_y {
                max_y = v.y;
            }
        }
        if !min_x.is_finite() || !max_x.is_finite() {
            continue;
        }
        let cx = 0.5 * (min_x + max_x);
        let cy = 0.5 * (min_y + max_y);
        let hx = (0.5 * (max_x - min_x)).max(0.0);
        let hy = (0.5 * (max_y - min_y)).max(0.0);
        let geom = if poly.vertices.len() == 4 {
            PrimitiveGeom::QuadPanel {
                corners: [
                    Vec3::new(poly.vertices[0].x, poly.vertices[0].y, z_plane),
                    Vec3::new(poly.vertices[1].x, poly.vertices[1].y, z_plane),
                    Vec3::new(poly.vertices[2].x, poly.vertices[2].y, z_plane),
                    Vec3::new(poly.vertices[3].x, poly.vertices[3].y, z_plane),
                ],
                corner_radius: 0.0,
                thickness: 0.0,
            }
        } else {
            PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(cx, cy, z_plane),
                half_extents_xy: [hx, hy],
                corner_radius: 0.0,
                half_depth_z: 0.0,
                bevel_radius: 0.0,
            }
        };
        prims.push(RenderPrimitive {
            id: idx as u32,
            dom_node_id,
            geom,
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D {
                min: Vec3::new(min_x, min_y, z_plane),
                max: Vec3::new(max_x, max_y, z_plane),
            },
            material: MaterialStyle {
                fill: PaintStyle::Solid(poly.base_color),
                stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
                stroke_width: 0.0,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: poly.base_color.a >= 1.0 - 1.0e-9,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
    }
    prims
}

fn read_u16_le(buf: &[u8], pos: &mut usize) -> Result<u16, VuxError> {
    let end = pos.checked_add(2).ok_or(VuxError::CorruptStream)?;
    if end > buf.len() {
        return Err(VuxError::CorruptStream);
    }
    let v = u16::from_le_bytes([buf[*pos], buf[*pos + 1]]);
    *pos = end;
    Ok(v)
}

fn read_u32_le(buf: &[u8], pos: &mut usize) -> Result<u32, VuxError> {
    let end = pos.checked_add(4).ok_or(VuxError::CorruptStream)?;
    if end > buf.len() {
        return Err(VuxError::CorruptStream);
    }
    let v = u32::from_le_bytes([buf[*pos], buf[*pos + 1], buf[*pos + 2], buf[*pos + 3]]);
    *pos = end;
    Ok(v)
}

fn read_f64_le(buf: &[u8], pos: &mut usize) -> Result<f64, VuxError> {
    let end = pos.checked_add(8).ok_or(VuxError::CorruptStream)?;
    if end > buf.len() {
        return Err(VuxError::CorruptStream);
    }
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&buf[*pos..end]);
    *pos = end;
    let v = f64::from_le_bytes(arr);
    require_finite(v)?;
    Ok(v)
}

/// Typed form control state payload (`VUX-SPEC-03` §3.4.1).
#[derive(Debug, Clone, PartialEq)]
pub enum FormControlValue {
    Text(String),
    Bool { checked: bool, is_switch: bool },
    Number(f64),
    Color(OklchColor),
    Temporal {
        year: i32,
        month: u8,
        day: u8,
        week: u8,
        hour: u8,
        minute: u8,
        second: u8,
    },
    SelectedIndex(Option<usize>),
    Files(Vec<String>),
}

/// Per-`<form>` deterministic control & constraint-validation ledger (`VUX-SPEC-03` §3.4.1).
#[derive(Debug, Clone, PartialEq)]
pub struct FormState {
    pub form_id: NodeId,
    pub controls: BTreeMap<NodeId, FormControlValue>,
    pub validation_errors: BTreeMap<NodeId, String>,
}

/// Closed-form 3D Spring-Damper interactive state record per interactive DOM node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteractiveState3D {
    pub node_id: NodeId,
    pub kind: VuxElementKind,
    pub flags: InteractiveApiFlag,
    pub hovered: bool,
    pub focused: bool,
    pub active: bool,
    pub checked: bool,
    pub expanded: bool,
    pub disabled: bool,
    pub spring_params: SpringParams,
    pub spring_initial: SpringState,
    pub spring_current: SpringState,
    pub settle_time_sec: f64,
    pub z_elevation_offset: f64,
}

/// Continuous analytical 3D vector field attached to a DOM node (gravity wells, vortices, cursor fields).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VectorFieldKind {
    PlummerGravity { mass: f64, softening: f64 },
    LambOseenVortex { circulation: f64, core_radius: f64 },
    WendlandCursor { support_radius: f64, strength: f64 },
}

/// Scene-embedded analytical 3D vector field node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VectorFieldNode {
    pub node_id: NodeId,
    pub center: Vec3,
    pub kind: VectorFieldKind,
    pub active_radius: f64,
}

/// Dual Human-Visual + Machine-Readable Semantic AST record emitted for every compiled element.
#[derive(Debug, Clone, PartialEq)]
pub struct SemanticElementRecord {
    pub node_id: NodeId,
    pub parent_id: Option<NodeId>,
    pub kind: VuxElementKind,
    pub raw_tag: String,
    pub flags: InteractiveApiFlag,
    pub bounds_3d: Aabb3D,
    pub z_layer: f64,
    /// Symbolic 3D parametric boundary equation for this element.
    pub boundary_equation: String,
    /// Symbolic 3D signed distance field equation for this element.
    pub sdf_equation: String,
    /// Symbolic spatial Z-depth layering equation.
    pub depth_equation: String,
    /// Symbolic interactive spring-damper kinematics equation.
    pub kinematics_equation: String,
    /// Deterministic machine-readable attributes (password values strictly masked!).
    pub attributes: BTreeMap<String, String>,
    /// Sanitized text payload (redacted for `<input type="password">`).
    pub text_content: String,
    /// Contiguous `[start, len)` span in `SceneIr::primitives`.
    pub primitive_range: (u32, u32),
    /// Contiguous `[start, len)` span in `SceneIr::glyph_runs`.
    pub glyph_run_range: (u32, u32),
}

/// Named 4-equation mathematical specification tuple attached to every `SemanticElementRecord`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElementEquations<'a> {
    pub boundary: &'a str,
    pub sdf: &'a str,
    pub depth: &'a str,
    pub kinematics: &'a str,
}

impl SemanticElementRecord {
    /// Constructs a sanitized `SemanticElementRecord` from a `DomNode` and layout box,
    /// automatically redacting `<input type="password">` attribute values.
    pub fn from_dom_node(
        node: &DomNode,
        kind: VuxElementKind,
        lbox: LayoutBox3D,
        equations: ElementEquations<'_>,
        primitive_range: (u32, u32),
        glyph_run_range: (u32, u32),
    ) -> Self {
        let is_password = matches!(kind, VuxElementKind::Input(InputType::Password))
            || node.input_type() == Some(InputType::Password);

        let mut attributes = node.attrs().cloned().unwrap_or_default();
        if is_password
            && let Some(v) = attributes.get_mut("value")
        {
            *v = VuxAriaNode::mask_password_str(v);
        }

        Self {
            node_id: node.id,
            parent_id: node.parent,
            kind,
            raw_tag: String::from(node.raw_tag().unwrap_or(kind.tag_name())),
            flags: node.interactive_flags(),
            bounds_3d: lbox.aabb(),
            z_layer: lbox.z,
            boundary_equation: String::from(equations.boundary),
            sdf_equation: String::from(equations.sdf),
            depth_equation: String::from(equations.depth),
            kinematics_equation: String::from(equations.kinematics),
            attributes,
            text_content: String::new(),
            primitive_range,
            glyph_run_range,
        }
    }
}

/// Explicit SVG pixel-filter compilation policy (`DIR-01` vs opt-in `DIR-07`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SvgFilterPolicy {
    /// Certified VectorUX default (`DIR-01`): unsupported SVG pixel filters emit
    /// `VuxWarningCode::UnsupportedPixelFilter` and strictly keep `sdf_feather = 0.0`.
    #[default]
    StrictReject,
    /// Opt-in non-certified analytical approximation (`DIR-07`): maps `feGaussianBlur` and
    /// `feDropShadow` to bounded `sdf_feather` (`<= 64.0`) + offset shadow slab, emits
    /// `VuxWarningCode::AnalyticalFilterApproximation`, records
    /// `HostCapabilityKind::PixelFilterFallback`, and sets `SceneIr::conformance_certified = false`.
    /// Convolution/displacement/turbulence primitives (`feConvolveMatrix`, `feDisplacementMap`,
    /// `feTurbulence`) remain strictly rejected.
    AnalyticalSdfFallback,
}

/// Host bridge capability required by non-analytical or external Web platform boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostCapabilityKind {
    FilePicker,
    CrossOriginIframe,
    ExternalResourceFetch,
    PixelFilterFallback,
}

/// Structured host capability bridge requirement emitted deterministically during compilation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostCapabilityRequest {
    pub kind: HostCapabilityKind,
    pub dom_node_id: u32,
    pub detail: String,
}

/// Compiler configuration options controlling display tier, scripting, and SVG filter policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompileOptions {
    pub display_class: DisplayClass,
    pub scripting_enabled: bool,
    pub svg_filter_policy: SvgFilterPolicy,
}

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            display_class: DisplayClass::Class3GpuSdf,
            scripting_enabled: true,
            svg_filter_policy: SvgFilterPolicy::StrictReject,
        }
    }
}

/// Complete zero-copy-compatible flat SoA 3D Scene IR (`VUX-SPEC-03` §3.4.1).
#[derive(Debug, Clone)]
pub struct SceneIr {
    pub dom: DomTree,
    pub styles: Vec<ComputedStyle3D>,
    pub layout_boxes: Vec<LayoutBox3D>,
    pub primitives: Vec<RenderPrimitive>,
    pub top_layer_primitives: Vec<RenderPrimitive>,
    pub gradient_stops: Vec<GradientStop>,
    pub contour_segs: Vec<ContourSeg2D>,
    pub pattern_prims: Vec<RenderPrimitive>,
    pub clip_contours: Vec<PrimitiveGeom>,
    pub positioned_glyphs: Vec<PositionedGlyph>,
    pub glyph_runs: Vec<GlyphRunSpan>,
    pub bsp_static: RenderBsp3D,
    pub dynamic_slabs: Vec<DynamicSlab>,
    pub portals: Vec<PortalAperture>,
    pub semantic_nodes: Vec<SemanticElementRecord>,
    pub vector_fields: Vec<VectorFieldNode>,
    pub aria_tree: VuxAriaTree,
    pub interactive_states: BTreeMap<u32, InteractiveState3D>,
    pub focus_order: Vec<NodeId>,
    pub forms: BTreeMap<NodeId, FormState>,
    pub canvases: BTreeMap<NodeId, VuxEquationCanvas>,
    pub background: OklchColor,
    pub viewport: Viewport,
    pub time_sec: f64,
    pub diagnostics: Vec<VuxDiagnostic>,
    pub svg_filter_policy: SvgFilterPolicy,
    pub conformance_certified: bool,
    pub host_capabilities: Vec<HostCapabilityRequest>,
}

/// Mutable compilation context passed to `compile_w1..compile_w5` (`CompileCtx` / `CompileContext`).
pub struct CompileCtx<'a> {
    pub dom: &'a DomTree,
    pub styles: &'a [ComputedStyle3D],
    pub layout_boxes: &'a [LayoutBox3D],
    pub viewport: Viewport,
    pub time_sec: f64,
    pub display_class: DisplayClass,
    pub scripting_enabled: bool,
    pub svg_filter_policy: SvgFilterPolicy,
    pub conformance_certified: bool,
    pub host_capabilities: Vec<HostCapabilityRequest>,
    pub primitives: Vec<RenderPrimitive>,
    pub top_layer_primitives: Vec<RenderPrimitive>,
    pub gradient_stops: Vec<GradientStop>,
    pub contour_segs: Vec<ContourSeg2D>,
    pub pattern_prims: Vec<RenderPrimitive>,
    pub clip_contours: Vec<PrimitiveGeom>,
    pub positioned_glyphs: Vec<PositionedGlyph>,
    pub glyph_runs: Vec<GlyphRunSpan>,
    pub dynamic_slabs: Vec<DynamicSlab>,
    pub portals: Vec<PortalAperture>,
    pub semantic_nodes: Vec<SemanticElementRecord>,
    pub vector_fields: Vec<VectorFieldNode>,
    pub aria_nodes: Vec<VuxAriaNode>,
    pub interactive_states: BTreeMap<u32, InteractiveState3D>,
    pub focus_order: Vec<NodeId>,
    pub forms: BTreeMap<NodeId, FormState>,
    pub canvases: BTreeMap<NodeId, VuxEquationCanvas>,
    pub diagnostics: Vec<VuxDiagnostic>,
    pub portal_ancestors: BTreeSet<u64>,
    pub portal_depth: u8,
    pub active_portal_id: u16,
    pub z_allocator: ZLayerAllocator,
    next_prim_id: u32,
}

/// Canonical alias matching `VUX-SPEC-03` §3.4.1 (`CompileContext == CompileCtx`).
pub type CompileContext<'a> = CompileCtx<'a>;

impl<'a> CompileCtx<'a> {
    /// Creates a fresh `CompileCtx` for a parsed DOM, cascaded styles, and solved 3D layout boxes.
    pub fn new(
        dom: &'a DomTree,
        styles: &'a [ComputedStyle3D],
        layout_boxes: &'a [LayoutBox3D],
        viewport: Viewport,
        time_sec: f64,
        display_class: DisplayClass,
    ) -> Self {
        Self {
            dom,
            styles,
            layout_boxes,
            viewport,
            time_sec,
            display_class,
            scripting_enabled: true,
            svg_filter_policy: SvgFilterPolicy::StrictReject,
            conformance_certified: true,
            host_capabilities: Vec::new(),
            primitives: Vec::new(),
            top_layer_primitives: Vec::new(),
            gradient_stops: Vec::new(),
            contour_segs: Vec::new(),
            pattern_prims: Vec::new(),
            clip_contours: Vec::new(),
            positioned_glyphs: Vec::new(),
            glyph_runs: Vec::new(),
            dynamic_slabs: Vec::new(),
            portals: Vec::new(),
            semantic_nodes: Vec::new(),
            vector_fields: Vec::new(),
            aria_nodes: Vec::new(),
            interactive_states: BTreeMap::new(),
            focus_order: Vec::new(),
            forms: BTreeMap::new(),
            canvases: BTreeMap::new(),
            diagnostics: Vec::new(),
            portal_ancestors: BTreeSet::new(),
            portal_depth: 0,
            active_portal_id: 0,
            z_allocator: ZLayerAllocator::default(),
            next_prim_id: 0,
        }
    }

    /// Returns the cascaded `ComputedStyle3D` for `id`.
    #[inline]
    pub fn style(&self, id: NodeId) -> &ComputedStyle3D {
        &self.styles[id.as_usize()]
    }

    /// Returns the solved 3D `LayoutBox3D` for `id`.
    #[inline]
    pub fn layout_box(&self, id: NodeId) -> LayoutBox3D {
        self.layout_boxes[id.as_usize()]
    }

    /// Builds a clean solid `MaterialStyle` helper from fill/stroke OKLCH colors.
    #[inline]
    pub fn solid_material(
        fill: OklchColor,
        stroke: OklchColor,
        stroke_width: f64,
        bevel_radius: f64,
    ) -> MaterialStyle {
        MaterialStyle {
            fill: PaintStyle::Solid(fill),
            stroke: PaintStyle::Solid(stroke),
            stroke_width: stroke_width.max(0.0),
            bevel_radius: bevel_radius.max(0.0),
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: fill.a >= 1.0 - 1.0e-9,
            zero_thickness_cull: false,
        }
    }

    /// Appends analytical gradient stops into the flat SoA table, returning `(offset, len)`.
    pub fn push_gradient_stops(&mut self, stops: &[GradientStop]) -> Result<(u32, u16), VuxError> {
        let offset = u32::try_from(self.gradient_stops.len()).map_err(|_| {
            VuxError::ResourceLimitExceeded {
                limit: u32::MAX as usize,
                requested: self.gradient_stops.len(),
            }
        })?;
        let len = u16::try_from(stops.len()).map_err(|_| VuxError::ResourceLimitExceeded {
            limit: u16::MAX as usize,
            requested: stops.len(),
        })?;
        for s in stops {
            require_finite(s.offset)?;
            s.color.require_finite()?;
        }
        self.gradient_stops.extend_from_slice(stops);
        Ok((offset, len))
    }

    /// Appends a linear gradient paint server into `self.gradient_stops` and returns `PaintStyle`.
    pub fn make_linear_gradient(
        &mut self,
        p0: Vec2,
        p1: Vec2,
        stops: &[GradientStop],
    ) -> Result<PaintStyle, VuxError> {
        p0.require_finite()?;
        p1.require_finite()?;
        let (stops_offset, stops_len) = self.push_gradient_stops(stops)?;
        Ok(PaintStyle::LinearGradient {
            p0,
            p1,
            stops_offset,
            stops_len,
        })
    }

    /// Appends a radial gradient paint server into `self.gradient_stops` and returns `PaintStyle`.
    pub fn make_radial_gradient(
        &mut self,
        c0: Vec2,
        r0: f64,
        c1: Vec2,
        r1: f64,
        stops: &[GradientStop],
    ) -> Result<PaintStyle, VuxError> {
        c0.require_finite()?;
        c1.require_finite()?;
        require_finite(r0)?;
        require_finite(r1)?;
        let (stops_offset, stops_len) = self.push_gradient_stops(stops)?;
        Ok(PaintStyle::RadialGradient {
            c0,
            r0: r0.max(0.0),
            c1,
            r1: r1.max(0.0),
            stops_offset,
            stops_len,
        })
    }

    /// Appends 2D analytical contour segments into `self.contour_segs`, returning `(offset, len)`.
    pub fn push_contour_segs(&mut self, segs: &[ContourSeg2D]) -> Result<(u32, u32), VuxError> {
        let offset = u32::try_from(self.contour_segs.len()).map_err(|_| {
            VuxError::ResourceLimitExceeded {
                limit: u32::MAX as usize,
                requested: self.contour_segs.len(),
            }
        })?;
        let len = u32::try_from(segs.len()).map_err(|_| VuxError::ResourceLimitExceeded {
            limit: u32::MAX as usize,
            requested: segs.len(),
        })?;
        self.contour_segs.extend_from_slice(segs);
        Ok((offset, len))
    }

    /// Registers a clip contour geometry and returns its 0-based `clip_id`.
    pub fn push_clip_contour(&mut self, geom: PrimitiveGeom) -> u32 {
        let id = self.clip_contours.len() as u32;
        self.clip_contours.push(geom);
        id
    }

    /// Allocates the next deterministic primitive ID and pushes a `RenderPrimitive` to `self.primitives`.
    pub fn emit_primitive(
        &mut self,
        dom_node_id: NodeId,
        geom: PrimitiveGeom,
        transform: Transform3D,
        aabb: Aabb3D,
        material: MaterialStyle,
    ) -> u32 {
        let id = self.next_prim_id;
        self.next_prim_id = self.next_prim_id.saturating_add(1);
        self.primitives.push(RenderPrimitive {
            id,
            dom_node_id: dom_node_id.0,
            geom,
            transform,
            aabb,
            material,
            portal_id: self.active_portal_id,
        });
        id
    }

    /// Emits a Top-Layer primitive (`<dialog>`, `popover`, modal scrim) into `self.top_layer_primitives`
    /// and registers a matching `DynamicSlab` with `is_top_layer = true`.
    pub fn emit_top_layer_primitive(
        &mut self,
        dom_node_id: NodeId,
        geom: PrimitiveGeom,
        transform: Transform3D,
        aabb: Aabb3D,
        material: MaterialStyle,
    ) -> u32 {
        let id = self.next_prim_id;
        self.next_prim_id = self.next_prim_id.saturating_add(1);
        let prim_index = self.top_layer_primitives.len() as u32;
        self.top_layer_primitives.push(RenderPrimitive {
            id,
            dom_node_id: dom_node_id.0,
            geom,
            transform,
            aabb,
            material,
            portal_id: self.active_portal_id,
        });
        let layer_order = self.dynamic_slabs.len() as u32;
        self.dynamic_slabs.push(DynamicSlab {
            prim_index,
            aabb,
            is_top_layer: true,
            layer_order,
        });
        id
    }

    /// Emits an `ExtrudedRoundedRect` slab with auto-clamped SDF invariants and exact AABB.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_extruded_rounded_rect(
        &mut self,
        dom_node_id: NodeId,
        center: Vec3,
        half_extents_xy: [f64; 2],
        corner_radius: f64,
        half_depth_z: f64,
        bevel_radius: f64,
        transform: Transform3D,
        material: MaterialStyle,
    ) -> Result<u32, VuxError> {
        center.require_finite()?;
        require_finite(half_extents_xy[0])?;
        require_finite(half_extents_xy[1])?;
        require_finite(corner_radius)?;
        require_finite(half_depth_z)?;
        require_finite(bevel_radius)?;
        transform.require_finite()?;

        let hx = half_extents_xy[0].max(0.0);
        let hy = half_extents_xy[1].max(0.0);
        let hz = half_depth_z.max(0.0);
        let cr = corner_radius.clamp(0.0, hx.min(hy));
        let br = bevel_radius.clamp(0.0, hz.min(cr));

        let aabb = transformed_box_aabb(center, Vec3::new(hx, hy, hz), &transform);
        Ok(self.emit_primitive(
            dom_node_id,
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy: [hx, hy],
                corner_radius: cr,
                half_depth_z: hz,
                bevel_radius: br,
            },
            transform,
            aabb,
            material,
        ))
    }

    /// Emits a 3D analytical `Line` primitive.
    pub fn emit_line(
        &mut self,
        dom_node_id: NodeId,
        p0: Vec3,
        p1: Vec3,
        material: MaterialStyle,
    ) -> Result<u32, VuxError> {
        p0.require_finite()?;
        p1.require_finite()?;
        let pad = 0.5 * material.stroke_width.max(0.0);
        let aabb = Aabb3D {
            min: p0.min(p1) - Vec3::new(pad, pad, pad),
            max: p0.max(p1) + Vec3::new(pad, pad, pad),
        };
        Ok(self.emit_primitive(
            dom_node_id,
            PrimitiveGeom::Line(Line3D { p0, p1 }),
            Transform3D::IDENTITY,
            aabb,
            material,
        ))
    }

    /// Emits a 3D analytical `QuadBezier` curve primitive.
    pub fn emit_quad_bezier(
        &mut self,
        dom_node_id: NodeId,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        material: MaterialStyle,
    ) -> Result<u32, VuxError> {
        p0.require_finite()?;
        p1.require_finite()?;
        p2.require_finite()?;
        let pad = 0.5 * material.stroke_width.max(0.0);
        let min_p = p0.min(p1).min(p2) - Vec3::new(pad, pad, pad);
        let max_p = p0.max(p1).max(p2) + Vec3::new(pad, pad, pad);
        Ok(self.emit_primitive(
            dom_node_id,
            PrimitiveGeom::QuadBezier(QuadBezier3D { p0, p1, p2 }),
            Transform3D::IDENTITY,
            Aabb3D {
                min: min_p,
                max: max_p,
            },
            material,
        ))
    }

    /// Emits a 3D analytical `CubicBezier` curve primitive.
    pub fn emit_cubic_bezier(
        &mut self,
        dom_node_id: NodeId,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        p3: Vec3,
        material: MaterialStyle,
    ) -> Result<u32, VuxError> {
        p0.require_finite()?;
        p1.require_finite()?;
        p2.require_finite()?;
        p3.require_finite()?;
        let pad = 0.5 * material.stroke_width.max(0.0);
        let min_p = p0.min(p1).min(p2).min(p3) - Vec3::new(pad, pad, pad);
        let max_p = p0.max(p1).max(p2).max(p3) + Vec3::new(pad, pad, pad);
        Ok(self.emit_primitive(
            dom_node_id,
            PrimitiveGeom::CubicBezier(CubicBezier3D { p0, p1, p2, p3 }),
            Transform3D::IDENTITY,
            Aabb3D {
                min: min_p,
                max: max_p,
            },
            material,
        ))
    }

    /// Emits an analytical 3D `Sphere` primitive.
    pub fn emit_sphere(
        &mut self,
        dom_node_id: NodeId,
        center: Vec3,
        radius: f64,
        material: MaterialStyle,
    ) -> Result<u32, VuxError> {
        center.require_finite()?;
        require_finite(radius)?;
        if radius < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        let r = Vec3::new(radius, radius, radius);
        Ok(self.emit_primitive(
            dom_node_id,
            PrimitiveGeom::Sphere { center, radius },
            Transform3D::IDENTITY,
            Aabb3D {
                min: center - r,
                max: center + r,
            },
            material,
        ))
    }

    /// Emits an analytical 3D `Capsule` primitive.
    pub fn emit_capsule(
        &mut self,
        dom_node_id: NodeId,
        a: Vec3,
        b: Vec3,
        radius: f64,
        material: MaterialStyle,
    ) -> Result<u32, VuxError> {
        a.require_finite()?;
        b.require_finite()?;
        require_finite(radius)?;
        if radius < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        let r = Vec3::new(radius, radius, radius);
        Ok(self.emit_primitive(
            dom_node_id,
            PrimitiveGeom::Capsule { a, b, radius },
            Transform3D::IDENTITY,
            Aabb3D {
                min: a.min(b) - r,
                max: a.max(b) + r,
            },
            material,
        ))
    }

    /// Emits an analytical 3D `Torus` primitive (used for `<input type="color">` OKLCH hue ring, gauges, dials).
    pub fn emit_torus(
        &mut self,
        dom_node_id: NodeId,
        center: Vec3,
        normal: Vec3,
        major_r: f64,
        minor_r: f64,
        material: MaterialStyle,
    ) -> Result<u32, VuxError> {
        center.require_finite()?;
        let n = normal.try_normalize()?;
        require_finite(major_r)?;
        require_finite(minor_r)?;
        if major_r <= 0.0 || minor_r < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        let ext = major_r + minor_r;
        let e = Vec3::new(ext, ext, ext);
        Ok(self.emit_primitive(
            dom_node_id,
            PrimitiveGeom::Torus {
                center,
                normal: n,
                major_r,
                minor_r,
            },
            Transform3D::IDENTITY,
            Aabb3D {
                min: center - e,
                max: center + e,
            },
            material,
        ))
    }

    /// Emits an analytical 3D `Superquadric` primitive (`eps1, eps2 in [0.2, 2.0]`).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_superquadric(
        &mut self,
        dom_node_id: NodeId,
        center: Vec3,
        semi_axes: Vec3,
        eps1: f64,
        eps2: f64,
        leaf_id: u32,
        material: MaterialStyle,
    ) -> Result<u32, VuxError> {
        center.require_finite()?;
        semi_axes.require_finite()?;
        require_finite(eps1)?;
        require_finite(eps2)?;
        if semi_axes.x <= 0.0 || semi_axes.y <= 0.0 || semi_axes.z <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(self.emit_primitive(
            dom_node_id,
            PrimitiveGeom::Superquadric {
                center,
                semi_axes,
                eps1: eps1.clamp(0.2, 2.0),
                eps2: eps2.clamp(0.2, 2.0),
                leaf_id,
            },
            Transform3D::IDENTITY,
            Aabb3D {
                min: center - semi_axes,
                max: center + semi_axes,
            },
            material,
        ))
    }

    /// Emits a filled analytical 2D `ClosedContour2D` extruded in Z (SVG `<path>`, `<polygon>`, arrows, badges).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_closed_contour_2d(
        &mut self,
        dom_node_id: NodeId,
        segs: &[ContourSeg2D],
        z_center: f64,
        half_depth_z: f64,
        fill_rule_evenodd: bool,
        transform: Transform3D,
        material: MaterialStyle,
    ) -> Result<u32, VuxError> {
        require_finite(z_center)?;
        require_finite(half_depth_z)?;
        transform.require_finite()?;
        if segs.is_empty() {
            return Err(VuxError::InvalidDimension);
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut include = |p: Vec2| -> Result<(), VuxError> {
            p.require_finite()?;
            if p.x < min_x {
                min_x = p.x;
            }
            if p.y < min_y {
                min_y = p.y;
            }
            if p.x > max_x {
                max_x = p.x;
            }
            if p.y > max_y {
                max_y = p.y;
            }
            Ok(())
        };
        for seg in segs {
            match *seg {
                ContourSeg2D::Line { p0, p1 } => {
                    include(p0)?;
                    include(p1)?;
                }
                ContourSeg2D::Quad { p0, p1, p2 } => {
                    include(p0)?;
                    include(p1)?;
                    include(p2)?;
                }
                ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                    include(p0)?;
                    include(p1)?;
                    include(p2)?;
                    include(p3)?;
                }
            }
        }
        let (seg_offset, seg_len) = self.push_contour_segs(segs)?;
        let hz = half_depth_z.max(0.0);
        // Overflow-safe half-span prevents `(+1e308) - (-1e308) = +Inf` (`DEF-RT-2A-09`).
        let center = Vec3::new(0.5 * min_x + 0.5 * max_x, 0.5 * min_y + 0.5 * max_y, z_center);
        let half = Vec3::new(0.5 * max_x - 0.5 * min_x, 0.5 * max_y - 0.5 * min_y, hz);
        let aabb = transformed_box_aabb(center, half, &transform);
        Ok(self.emit_primitive(
            dom_node_id,
            PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                z_center,
                half_depth_z: hz,
                fill_rule_evenodd,
            },
            transform,
            aabb,
            material,
        ))
    }

    /// Emits a 2D analytical OKLCH `(L, C)` gamut slice primitive (`<input type="color">`).
    pub fn emit_color_slice_2d(
        &mut self,
        dom_node_id: NodeId,
        center: Vec3,
        half_extents: Vec2,
        hue_rad: f64,
        material: MaterialStyle,
    ) -> Result<u32, VuxError> {
        center.require_finite()?;
        half_extents.require_finite()?;
        require_finite(hue_rad)?;
        let hx = half_extents.x.max(0.0);
        let hy = half_extents.y.max(0.0);
        Ok(self.emit_primitive(
            dom_node_id,
            PrimitiveGeom::ColorSlice2D {
                center,
                half_extents: Vec2::new(hx, hy),
                hue_rad,
            },
            Transform3D::IDENTITY,
            Aabb3D {
                min: Vec3::new(center.x - hx, center.y - hy, center.z),
                max: Vec3::new(center.x + hx, center.y + hy, center.z),
            },
            material,
        ))
    }

    /// Shapes UTF-8 text strictly via `vux-font::shape_text_run` (ZERO OS fonts / ZERO bitmaps!)
    /// at world origin `origin` and appends a flat SoA `GlyphRunSpan`.
    pub fn emit_text_run(
        &mut self,
        dom_node_id: NodeId,
        text: &str,
        origin: Vec3,
        font_style: FontStyle,
        color: OklchColor,
    ) -> Result<Option<GlyphRunSpan>, VuxError> {
        let transform = Transform3D::translation(origin)?;
        self.emit_text_run_transformed(dom_node_id, text, transform, font_style, color)
    }

    /// Shapes UTF-8 text strictly via `vux-font::shape_text_run` under arbitrary 3D `transform`.
    pub fn emit_text_run_transformed(
        &mut self,
        dom_node_id: NodeId,
        text: &str,
        transform: Transform3D,
        font_style: FontStyle,
        color: OklchColor,
    ) -> Result<Option<GlyphRunSpan>, VuxError> {
        if text.is_empty() {
            return Ok(None);
        }
        transform.require_finite()?;
        color.require_finite()?;
        let (start, len) = shape_text_run(
            text,
            &font_style,
            &mut self.positioned_glyphs,
            &mut self.diagnostics,
        )?;
        if len == 0 {
            return Ok(None);
        }
        let span = GlyphRunSpan {
            start,
            len,
            style: font_style,
            transform,
            color,
            dom_node_id: dom_node_id.0,
        };
        self.glyph_runs.push(span);
        Ok(Some(span))
    }

    /// Builds a `FontStyle` derived from a node's `ComputedStyle3D` and active `DisplayClass`.
    pub fn font_style_from_computed(&self, style: &ComputedStyle3D) -> FontStyle {
        let mode = match self.display_class {
            DisplayClass::Class0BrailleTty | DisplayClass::Class1AMono1Bit => {
                FontMode::Mode1MinkowskiStroke
            }
            DisplayClass::Class1BRgbRaster
            | DisplayClass::Class2Vector
            | DisplayClass::Class3GpuSdf => FontMode::Mode2MultiMasterClosed,
        };
        FontStyle {
            size_em: style.font_size.max(1.0),
            weight: style.font_weight.clamp(100, 900),
            slant_rad: style.slant_rad.clamp(-0.9, 0.9),
            extrude_depth: (style.vux_depth * 0.15).max(0.0),
            tracking: style.letter_spacing / style.font_size.max(1.0),
            mode,
            direction: style.direction,
        }
    }

    /// Analytically evaluates a 3D Spring-Damper state machine at `self.time_sec` via `vux_math`
    /// and stores the resulting `InteractiveState3D` in `self.interactive_states`.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_spring_state(
        &mut self,
        node_id: NodeId,
        kind: VuxElementKind,
        flags: InteractiveApiFlag,
        params: SpringParams,
        init: SpringState,
        z_elevation_offset: f64,
    ) -> Result<InteractiveState3D, VuxError> {
        let current = spring_eval_f64(&params, &init, self.time_sec)?;
        let settle_time_sec = spring_settle_time(&params, &init)?;
        let rec = InteractiveState3D {
            node_id,
            kind,
            flags,
            hovered: false,
            focused: false,
            active: false,
            checked: false,
            expanded: false,
            disabled: self
                .dom
                .get(node_id)
                .is_some_and(|n| n.has_attr("disabled")),
            spring_params: params,
            spring_initial: init,
            spring_current: current,
            settle_time_sec,
            z_elevation_offset,
        };
        self.interactive_states.insert(node_id.0, rec);
        Ok(rec)
    }

    /// Emits a `SemanticElementRecord` into the machine-readable Semantic AST vector.
    #[inline]
    pub fn emit_semantic_record(&mut self, record: SemanticElementRecord) {
        self.semantic_nodes.push(record);
    }

    /// Convenience helper emitting a baseline volumetric box + semantic AST record for any HTML node.
    pub fn emit_default_box_and_semantics(
        &mut self,
        node: &DomNode,
        tag: HtmlTag,
    ) -> Result<(), VuxError> {
        let lbox = self.layout_box(node.id);
        let style = self.style(node.id).clone();
        let prim_start = self.primitives.len() as u32;
        let run_start = self.glyph_runs.len() as u32;

        if lbox.visible && lbox.width > 0.0 && lbox.height > 0.0 && (style.background.a > 0.01 || style.border_width > 0.0) {
            let mat = Self::solid_material(
                style.background,
                style.border_color,
                style.border_width,
                (style.border_radius * 0.25).min(lbox.depth * 0.5),
            );
            self.emit_extruded_rounded_rect(
                node.id,
                lbox.center(),
                [0.5 * lbox.width, 0.5 * lbox.height],
                style.border_radius,
                0.5 * lbox.depth,
                (style.border_radius * 0.25).min(0.5 * lbox.depth),
                style.transform,
                mat,
            )?;
        }

        let prim_len = (self.primitives.len() as u32).saturating_sub(prim_start);
        let run_len = (self.glyph_runs.len() as u32).saturating_sub(run_start);
        let kind = match node.input_type() {
            Some(it) => VuxElementKind::Input(it),
            None => VuxElementKind::Html(tag),
        };
        let boundary_eq = format!(
            "B(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w)",
            lbox.x, lbox.y, lbox.z, lbox.width, lbox.height, lbox.depth
        );
        let sdf_eq = format!(
            "sdExtrudedRoundedRect(p - c, [{:.2},{:.2}], r={:.2}, hz={:.2})",
            0.5 * lbox.width,
            0.5 * lbox.height,
            style.border_radius,
            0.5 * lbox.depth
        );
        let depth_eq = format!(
            "z = {:.2} + 0.5*depth + 1.0*({}) + {:.2}",
            crate::layout3d::BASE_Z,
            style.z_index,
            style.translate_z
        );
        let rec = SemanticElementRecord::from_dom_node(
            node,
            kind,
            lbox,
            ElementEquations {
                boundary: &boundary_eq,
                sdf: &sdf_eq,
                depth: &depth_eq,
                kinematics: "u''(t) + 2*zeta*w0*u'(t) + w0^2*u(t) = 0",
            },
            (prim_start, prim_len),
            (run_start, run_len),
        );
        self.emit_semantic_record(rec);
        Ok(())
    }

    /// Emits an analytical 3D `VectorFieldNode`.
    #[inline]
    pub fn emit_vector_field(&mut self, field: VectorFieldNode) {
        self.vector_fields.push(field);
    }

    /// Appends an explicit `VuxAriaNode` override (automatically password-masked).
    #[inline]
    pub fn emit_aria_node(&mut self, mut node: VuxAriaNode) {
        node.enforce_password_mask();
        self.aria_nodes.push(node);
    }

    /// Registers a `NodeId` as keyboard-focusable in document order if and only if it is
    /// visible, enabled, non-inert, and not excluded by negative `tabindex` (`DEF-RT-2A-03`).
    #[inline]
    pub fn register_focusable(&mut self, id: NodeId) {
        if !self.focus_order.contains(&id)
            && crate::aria::is_focusable_eligible(self.dom, self.styles, id, self.scripting_enabled)
        {
            self.focus_order.push(id);
        }
    }

    /// Registers a 3D `<iframe>` portal aperture.
    #[inline]
    pub fn emit_portal(&mut self, portal: PortalAperture) {
        self.portals.push(portal);
    }

    /// Emits a non-fatal diagnostic warning.
    #[inline]
    pub fn emit_diagnostic(
        &mut self,
        code: VuxWarningCode,
        node_id: NodeId,
        metric_a: f64,
        metric_b: f64,
    ) {
        self.diagnostics.push(VuxDiagnostic {
            code,
            node_id: node_id.0,
            metric_a,
            metric_b,
        });
    }

    /// Records a structured host-bridge capability requirement and emits
    /// `VuxWarningCode::HostCapabilityRequired`.
    pub fn require_host_capability(
        &mut self,
        kind: HostCapabilityKind,
        node_id: NodeId,
        detail: impl Into<String>,
    ) {
        self.emit_diagnostic(VuxWarningCode::HostCapabilityRequired, node_id, 0.0, 0.0);
        self.host_capabilities.push(HostCapabilityRequest {
            kind,
            dom_node_id: node_id.0,
            detail: detail.into(),
        });
    }
}

fn transformed_box_aabb(center: Vec3, half: Vec3, tf: &Transform3D) -> Aabb3D {
    let signs = [-1.0, 1.0];
    let mut min_p = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max_p = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for sx in signs {
        for sy in signs {
            for sz in signs {
                let corner = Vec3::new(
                    center.x + sx * half.x,
                    center.y + sy * half.y,
                    center.z + sz * half.z,
                );
                let wp = tf.transform_point(corner);
                min_p = min_p.min(wp);
                max_p = max_p.max(wp);
            }
        }
    }
    Aabb3D {
        min: min_p,
        max: max_p,
    }
}
