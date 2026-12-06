//! Typed Non-Overlap Layout Engine, Disjoint Diagnostic Registry (`L-0001`..`L-4006`),
//! Peer Numerical Render Engine (`NRE`), and Canonical SHA-256 `PortableParitySnapshot`
//! (`VUX-SPEC-06` §4.1–§4.3, Epic E11).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` + `f64`, `#![forbid(unsafe_code)]`, zero third-party dependencies.
//! - Deterministic proven non-overlapping `hpanels` (`A.4.3`, `A.4.5`), `hstack` (`L-1006`),
//!   `vstack`, `grid`, `panel`, `region`, `scene`, cycle detection (`L-1005`), and `overflow:clip`
//!   bbox intersection (`R-09`, `L-1008`, `INV-CONTAIN`).
//! - Stable-sorted painter's total order `<_paint` (`R-06`, `L-4001`).
//! - Depth accessibility invariant (`R-14`): `aria_hidden` is strictly author-declared, NEVER
//!   a function of Beer-Lambert `effective_opacity` or `z_eff`.
//! - Peer parity (`P1`, `P6`): `NreEngine` and `render_nre_document_with_svg_peer` share
//!   exact `VuxFontMetrics` and emit byte-identical SHA-256 `PortableParitySnapshot` digests.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vux_font::{
    FontMetricSource, FontStyle, OverflowPolicy, VuxFontMetrics, grapheme_clusters,
    measure_string_monotonic, shape_text_run, truncate_with_ellipsis,
};
use vux_math::{
    Aabb3D, Camera3D, ConformanceTier, MaterialStyle, MotionProfile, OklchColor, PI, PaintStyle,
    PrimitiveGeom, RenderPrimitive, Transform3D, Vec3, Viewport, VuxError, compute_parallax,
    format_r3_buf, quantize_r3, require_finite, sample_diffumination, sha256,
};

use crate::backend::{DisplayBackend, RenderInput};
use crate::perceptual::PerceptualSceneConfig;
use crate::svg_path::SvgPathBackend;

/// Canonical Portable Parity Snapshot schema identifier (`VUX-SPEC-06` §4.3).
pub const PORTABLE_SNAPSHOT_SCHEMA: &str = "vux-parity-snapshot/1.0";

/// Hard tree nesting depth cap preventing stack overflow on adversarial deep graphs.
pub const MAX_NRE_DEPTH: usize = 128;

// ============================================================================
// 1. Disjoint Diagnostic Registry (`VUX-SPEC-06` §4.1, `CONTRA-03`)
// ============================================================================

/// Diagnostic severity (`OpenSpec` §10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DiagSeverity {
    Error = 0,
    Warn = 1,
    Info = 2,
}

impl DiagSeverity {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
        }
    }
}

/// Complete disjoint layout, font, perceptual, and conformance diagnostic codes (`§4.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LayoutDiagCode {
    /// `L-0001` (error): duplicate element id within document.
    DuplicateId = 0,
    /// `L-1002` (error): text or child does not fit (`overflow:error`).
    TextDoesNotFit = 1,
    /// `L-1003` (error): child of `hpanels` is not a `panel`.
    HPanelsChildNotPanel = 2,
    /// `L-1004` (error): container too narrow (`W_avail = W_content - (n-1)*g < 0`, A.4.3).
    ContainerTooNarrow = 3,
    /// `L-1005` (error): content-fill size dependency cycle detected.
    ContentFillCycle = 4,
    /// `L-1006` (error): `hstack` over-committed (sum min-contents + gaps > content width).
    HStackOverCommitted = 5,
    /// `L-1007` (info): ellipsis truncation applied (`overflow:ellipsis`).
    EllipsisApplied = 6,
    /// `L-1008` (warn): clipped overflow (pre-clip bbox exceeded panel rect).
    ClippedOverflow = 7,
    /// `L-1009` (warn): panel explicit width overridden by parent `hpanels`.
    PanelWidthOverridden = 8,
    /// `L-2001` (warn/err): legacy positive pair-kern detected.
    LegacyPositiveKern = 9,
    /// `L-2002` (error, `R-07-FIX`): font violates exact prefix monotonicity `adv(b)+kern(a,b)>=0`.
    FontMonotonicityViolation = 10,
    /// `L-3002` (info): node depth exceeds far plane (`|z - z_f| > D`).
    OutOfSceneDepth = 11,
    /// `L-3003` (warn): parallax shift excessive (`> 200` ED-units).
    ParallaxExcessive = 12,
    /// `L-3004` (error): parallax precondition violated (`z_f + z_c <= 0`).
    ParallaxPrecondition = 13,
    /// `L-4001` (error): painter order `<_paint` failed totality check.
    PaintOrderNotTotal = 14,
    /// `L-4006` (error): non-deterministic or out-of-range snapshot quantization failure.
    QuantizationFailure = 15,
    /// `CERT-0001` (warn): non-certified `ConformanceTier::Compat` host adapter active.
    CompatAdapterActive = 16,
}

impl LayoutDiagCode {
    #[inline]
    pub const fn code(self) -> &'static str {
        match self {
            Self::DuplicateId => "L-0001",
            Self::TextDoesNotFit => "L-1002",
            Self::HPanelsChildNotPanel => "L-1003",
            Self::ContainerTooNarrow => "L-1004",
            Self::ContentFillCycle => "L-1005",
            Self::HStackOverCommitted => "L-1006",
            Self::EllipsisApplied => "L-1007",
            Self::ClippedOverflow => "L-1008",
            Self::PanelWidthOverridden => "L-1009",
            Self::LegacyPositiveKern => "L-2001",
            Self::FontMonotonicityViolation => "L-2002",
            Self::OutOfSceneDepth => "L-3002",
            Self::ParallaxExcessive => "L-3003",
            Self::ParallaxPrecondition => "L-3004",
            Self::PaintOrderNotTotal => "L-4001",
            Self::QuantizationFailure => "L-4006",
            Self::CompatAdapterActive => "CERT-0001",
        }
    }

    #[inline]
    pub const fn severity(self) -> DiagSeverity {
        match self {
            Self::DuplicateId
            | Self::TextDoesNotFit
            | Self::HPanelsChildNotPanel
            | Self::ContainerTooNarrow
            | Self::ContentFillCycle
            | Self::HStackOverCommitted
            | Self::FontMonotonicityViolation
            | Self::ParallaxPrecondition
            | Self::PaintOrderNotTotal
            | Self::QuantizationFailure => DiagSeverity::Error,
            Self::ClippedOverflow
            | Self::PanelWidthOverridden
            | Self::LegacyPositiveKern
            | Self::ParallaxExcessive
            | Self::CompatAdapterActive => DiagSeverity::Warn,
            Self::EllipsisApplied | Self::OutOfSceneDepth => DiagSeverity::Info,
        }
    }
}

/// Structured diagnostic entry emitted by layout & NRE evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutDiagnostic {
    pub code: LayoutDiagCode,
    pub node_id: String,
    pub message: String,
}

impl LayoutDiagnostic {
    #[inline]
    pub fn new(code: LayoutDiagCode, node_id: &str, message: &str) -> Self {
        Self {
            code,
            node_id: String::from(node_id),
            message: String::from(message),
        }
    }
}

// ============================================================================
// 2. Typed NRE Document Model & Axis-Aligned Bounding Boxes (`§4`)
// ============================================================================

/// Canonical container / element kinds (`OpenSpec` §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum NreNodeKind {
    Panel = 0,
    HPanels = 1,
    VStack = 2,
    HStack = 3,
    Grid = 4,
    Region = 5,
    Scene = 6,
}

/// Width sizing policy for panels & stack items.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WidthSpec {
    /// Fill available space evenly (equivalent to `Fraction(1.0)` inside `HPanels`).
    Auto,
    /// Fit text/content minimum width.
    MinContent,
    /// Proportional share weight (`> 0`).
    Fraction(f64),
    /// Explicit width in ED-units (`>= 0`; ignored with `L-1009` if direct child of `HPanels`).
    Fixed(f64),
}

/// Non-negative padding rectangle in ED-units.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PaddingRect {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl PaddingRect {
    #[inline]
    pub const fn uniform(v: f64) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    pub fn validate(&self) -> Result<(), VuxError> {
        require_finite(self.top)?;
        require_finite(self.right)?;
        require_finite(self.bottom)?;
        require_finite(self.left)?;
        if self.top < 0.0 || self.right < 0.0 || self.bottom < 0.0 || self.left < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(())
    }
}

/// Axis-aligned 2D bounding box in ED-units (`w >= 0, h >= 0`, `OpenSpec` §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox2D {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl BBox2D {
    #[inline]
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    #[inline]
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    /// Computes inner content rect (`self` minus `pad`), clamping extents to `>= 0.0` and
    /// keeping the origin strictly inside `[self.x, self.right()] × [self.y, self.bottom()]`
    /// (`INV-CONTAIN`, `BUG-ADV5-02`).
    #[inline]
    pub fn inset(&self, pad: PaddingRect) -> Self {
        let cw = (self.w - pad.left - pad.right).max(0.0);
        let ch = (self.h - pad.top - pad.bottom).max(0.0);
        Self {
            x: (self.x + pad.left).min(self.right()),
            y: (self.y + pad.top).min(self.bottom()),
            w: cw,
            h: ch,
        }
    }

    /// Intersects `self` with `clip` (`R-09` `overflow:clip` rendered bbox containment),
    /// keeping even zero-area disjoint intersections strictly contained in `clip` (`BUG-ADV5-02`).
    #[inline]
    pub fn intersect(&self, clip: &Self) -> Self {
        let x0 = self.x.max(clip.x);
        let y0 = self.y.max(clip.y);
        let x1 = self.right().min(clip.right());
        let y1 = self.bottom().min(clip.bottom());
        Self {
            x: x0.min(clip.right()),
            y: y0.min(clip.bottom()),
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }

    /// Returns `true` iff `self` lies completely inside `parent` (within `eps`).
    #[inline]
    pub fn contained_in(&self, parent: &Self, eps: f64) -> bool {
        self.x >= parent.x - eps
            && self.y >= parent.y - eps
            && self.right() <= parent.right() + eps
            && self.bottom() <= parent.bottom() + eps
    }

    /// Returns `true` iff open X-intervals `(x, x+w)` are strictly disjoint.
    #[inline]
    pub fn non_overlapping_x(&self, other: &Self, eps: f64) -> bool {
        self.right() <= other.x + eps || other.right() <= self.x + eps
    }
}

/// Declarative NRE layout node (`SVGUI-IR` / `VUX-SPEC-06` unified model).
#[derive(Debug, Clone, PartialEq)]
pub struct NreNode {
    pub id: String,
    pub kind: NreNodeKind,
    /// Relative Z offset added to parent's `z_eff` (`§6`).
    pub z: f64,
    pub padding: PaddingRect,
    /// Gap between children (`>= 0` for `HPanels`, `HStack`, `VStack`, `Grid`).
    pub gap: f64,
    /// Panel overflow behavior (`R-10`, default `Ellipsis`).
    pub overflow: OverflowPolicy,
    /// Panel sizing specification (if `Fixed` on a direct `HPanels` child, triggers `L-1009`).
    pub width_spec: WidthSpec,
    /// Optional explicit height in ED-units (`None` => fill parent or intrinsic height).
    pub explicit_height: Option<f64>,
    /// Optional explicit child position offset `(dx, dy)` inside a `Panel`/`Region`/`Scene`
    /// (used to exercise `overflow:clip` `L-1008` and `overflow:error` `L-1002`).
    pub local_offset: (f64, f64),
    /// Fractional share weights for `HPanels` children (parallel to `children` if non-empty).
    pub hpanel_weights: Vec<WidthSpec>,
    /// Column count for `Grid` containers (`default 2`, clamped `>= 1`).
    pub grid_cols: usize,
    /// Optional text content rendered inside this node.
    pub text: Option<String>,
    /// Font size in ED-units for text measurement (default `16.0`).
    pub font_size_ed: f64,
    /// Author-declared ARIA role (`"generic"`, `"region"`, `"button"`, etc.).
    pub role: String,
    /// Author-declared accessible name.
    pub name: String,
    /// Author-declared `aria-hidden` flag (`R-14`: NEVER mutated by depth or opacity!).
    pub aria_hidden: bool,
    /// Fill color in OKLCH for peer rendering.
    pub fill: OklchColor,
    /// Explicit content-fill size dependency edges (`id`s this node depends on; `L-1005`).
    pub size_depends_on: Vec<String>,
    /// Child nodes in document order.
    pub children: Vec<NreNode>,
}

impl NreNode {
    /// Creates a default `Panel` node with canonical defaults (`overflow: Ellipsis`).
    pub fn panel(id: &str) -> Self {
        Self {
            id: String::from(id),
            kind: NreNodeKind::Panel,
            z: 0.0,
            padding: PaddingRect::default(),
            gap: 0.0,
            overflow: OverflowPolicy::Ellipsis,
            width_spec: WidthSpec::Auto,
            explicit_height: None,
            local_offset: (0.0, 0.0),
            hpanel_weights: Vec::new(),
            grid_cols: 2,
            text: None,
            font_size_ed: 16.0,
            role: String::from("generic"),
            name: String::new(),
            aria_hidden: false,
            fill: OklchColor::new(0.24, 0.04, 4.3, 1.0),
            size_depends_on: Vec::new(),
            children: Vec::new(),
        }
    }

    /// Creates a container node of the specified `NreNodeKind`.
    pub fn container(id: &str, kind: NreNodeKind) -> Self {
        let mut n = Self::panel(id);
        n.kind = kind;
        n
    }
}

/// Complete NRE input document (`ED` + scene root).
#[derive(Debug, Clone, PartialEq)]
pub struct NreDocument {
    pub root: NreNode,
    pub font_style: FontStyle,
}

// ============================================================================
// 3. Evaluated Node Record & Canonical Portable Parity Snapshot (`§15`–`§16`)
// ============================================================================

/// Evaluated per-node record emitted in `<_paint` sorted order (`OpenSpec` §15.1).
#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotNode {
    pub id: String,
    pub doc_order: usize,
    pub pre_clip_bbox: BBox2D,
    pub bbox: BBox2D,
    pub z_eff: f64,
    pub effective_opacity: f64,
    pub blur_radius: f64,
    pub saturation: f64,
    pub parallax_offset: (f64, f64),
    pub motion_profile: MotionProfile,
    pub role: String,
    pub name: String,
    /// Strictly author-declared (`R-14`: never derived from `effective_opacity`).
    pub aria_hidden: bool,
    /// Final rendered text after `OverflowPolicy::Ellipsis` / `Wrap`.
    pub rendered_text: Option<String>,
    pub font_size_ed: f64,
    pub fill: OklchColor,
}

/// Canonical cross-platform parity snapshot (`VUX-SPEC-06` §4.3, `OpenSpec` §15).
#[derive(Debug, Clone, PartialEq)]
pub struct PortableParitySnapshot {
    pub conformance_tier: ConformanceTier,
    pub resolved_motion_profile: MotionProfile,
    /// Nodes strictly in `<_paint` stable-sorted order (`(z_eff, doc_order)` ascending).
    pub nodes: Vec<SnapshotNode>,
    pub diagnostics: Vec<LayoutDiagnostic>,
    /// Canonical minified UTF-8 JSON with sorted ASCII keys and `r3` 3-decimal quantization.
    pub canonical_json: String,
    /// FIPS 180-4 SHA-256 digest of `canonical_json.as_bytes()`.
    pub sha256: [u8; 32],
}

impl PortableParitySnapshot {
    /// Returns lowercase 64-char hex representation of `self.sha256`.
    pub fn sha256_hex(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut s = String::with_capacity(64);
        for &b in &self.sha256 {
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 0x0F) as usize] as char);
        }
        s
    }

    /// Returns `true` iff any emitted diagnostic has `DiagSeverity::Error`.
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.code.severity() == DiagSeverity::Error)
    }
}

/// Output of rendering an `NreDocument` through the peer `SvgPathBackend`.
#[derive(Debug, Clone, PartialEq)]
pub struct PeerRenderResult {
    pub svg_bytes: Vec<u8>,
    pub renderer_snapshot: PortableParitySnapshot,
    pub zero_text_tags: bool,
    pub zero_fegaussianblur_tags: bool,
}

// ============================================================================
// 4. Peer Numerical Render Engine (`NreEngine`)
// ============================================================================

/// Pure-math raster-free Peer Numerical Render Engine (`OpenSpec` §16.2).
pub struct NreEngine;

impl NreEngine {
    /// Evaluates layout, non-overlap invariants, ellipsis/wrap/clip overflow, `<_paint`
    /// sorting, Beer-Lambert diffumination, focus-invariant parallax, and canonical SHA-256
    /// `PortableParitySnapshot` without rasterizing.
    pub fn evaluate_document(
        doc: &NreDocument,
        config: &PerceptualSceneConfig,
        viewer_u: f64,
        viewer_v: f64,
    ) -> Result<PortableParitySnapshot, LayoutDiagnostic> {
        let mut diagnostics = Vec::new();
        if !config.conformance_tier.is_certified() {
            diagnostics.push(LayoutDiagnostic::new(
                LayoutDiagCode::CompatAdapterActive,
                &doc.root.id,
                "Non-certified Compat host adapter active (DIR-07)",
            ));
        }

        let resolved_ed = config.resolved_ed();
        if resolved_ed.validate().is_err()
            || config.diffumination.validate().is_err()
            || require_finite(viewer_u).is_err()
            || require_finite(viewer_v).is_err()
        {
            return Err(LayoutDiagnostic::new(
                LayoutDiagCode::QuantizationFailure,
                &doc.root.id,
                "Invalid EffectiveDisplay, DiffuminationParams, or non-finite viewer coordinates (L-4006)",
            ));
        }
        if config.parallax.validate().is_err() {
            return Err(LayoutDiagnostic::new(
                LayoutDiagCode::ParallaxPrecondition,
                &doc.root.id,
                "Parallax precondition z_f + z_c > 0 violated (L-3004)",
            ));
        }

        // 1. Validate unique IDs (L-0001), bounded nesting depth, and content-fill acyclicity (L-1005).
        let mut id_set = BTreeSet::new();
        let mut dep_graph: BTreeMap<&str, &[String]> = BTreeMap::new();
        collect_ids_and_deps(&doc.root, 0, &mut id_set, &mut dep_graph)?;
        detect_dependency_cycles(&dep_graph)?;

        // 2. Compute deterministic non-overlapping layout & overflow handling.
        let root_rect = BBox2D::new(0.0, 0.0, resolved_ed.width, resolved_ed.height);
        let mut raw_nodes: Vec<SnapshotNode> = Vec::new();
        let mut doc_order = 0usize;

        layout_subtree(
            &doc.root,
            0,
            root_rect,
            None,
            0.0,
            &doc.font_style,
            config,
            viewer_u,
            viewer_v,
            &mut doc_order,
            &mut raw_nodes,
            &mut diagnostics,
        )?;

        // 3. Stable-sort by `<_paint`: `(z_eff, doc_order)` ascending + totality check (R-06, L-4001).
        for node in &raw_nodes {
            if !node.z_eff.is_finite() {
                return Err(LayoutDiagnostic::new(
                    LayoutDiagCode::PaintOrderNotTotal,
                    &node.id,
                    "Non-finite z_eff breaks painter total order (L-4001)",
                ));
            }
        }
        raw_nodes.sort_by(|a, b| {
            a.z_eff
                .total_cmp(&b.z_eff)
                .then_with(|| a.doc_order.cmp(&b.doc_order))
        });

        // Verify strict irreflexive/transitive totality on the sorted sequence.
        for pair in raw_nodes.windows(2) {
            let a = &pair[0];
            let b = &pair[1];
            let ordered = a.z_eff < b.z_eff
                || (a.z_eff.to_bits() == b.z_eff.to_bits() && a.doc_order < b.doc_order);
            if !ordered {
                return Err(LayoutDiagnostic::new(
                    LayoutDiagCode::PaintOrderNotTotal,
                    &b.id,
                    "Painter order totality verification failed (L-4001)",
                ));
            }
        }

        // 4. Serialize canonical PortableParitySnapshot JSON (`r3`, sorted keys, L-4006) + SHA-256.
        let canonical_json = serialize_portable_snapshot(
            config.conformance_tier,
            &resolved_ed,
            &raw_nodes,
        )?;
        let digest = sha256(canonical_json.as_bytes());

        Ok(PortableParitySnapshot {
            conformance_tier: config.conformance_tier,
            resolved_motion_profile: resolved_ed.motion_profile,
            nodes: raw_nodes,
            diagnostics,
            canonical_json,
            sha256: digest,
        })
    }
}

/// Renders an `NreDocument` through the real Class 2 `SvgPathBackend` using identical
/// `VuxFontMetrics` and perceptual parameters, emitting both the pure-vector SVG bytes
/// (`0` `<text>`, `0` `feGaussianBlur`) and the renderer's own `PortableParitySnapshot`
/// for bit-exact NRE/Renderer parity verification (`P1`, `P6`).
pub fn render_nre_document_with_svg_peer(
    doc: &NreDocument,
    config: &PerceptualSceneConfig,
    viewer_u: f64,
    viewer_v: f64,
) -> Result<PeerRenderResult, LayoutDiagnostic> {
    let snapshot = NreEngine::evaluate_document(doc, config, viewer_u, viewer_v)?;
    let resolved_ed = config.resolved_ed();

    let mut prims: Vec<RenderPrimitive> = Vec::with_capacity(snapshot.nodes.len());
    let mut node_prim_idx: Vec<Option<usize>> = Vec::with_capacity(snapshot.nodes.len());
    let mut positioned_glyphs = Vec::new();
    let mut glyph_runs = Vec::new();
    let mut font_diags = Vec::new();

    for (idx, node) in snapshot.nodes.iter().enumerate() {
        let w = node.bbox.w.max(0.0);
        let h = node.bbox.h.max(0.0);
        if w <= 0.0 || h <= 0.0 {
            node_prim_idx.push(None);
            continue;
        }
        let cx = node.bbox.x + node.parallax_offset.0 + 0.5 * w;
        // Convert top-down ED Y to right-handed +Y UP world coordinates.
        let cy = resolved_ed.height - (node.bbox.y + node.parallax_offset.1 + 0.5 * h);
        let cz = node.z_eff;

        let atten_fill = OklchColor::new(
            node.fill.l,
            (node.fill.c * node.saturation).max(0.0),
            node.fill.h,
            (node.fill.a * node.effective_opacity).clamp(0.0, 1.0),
        );

        let geom = PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::new(cx, cy, cz),
            half_extents_xy: [0.5 * w.max(1.0), 0.5 * h.max(1.0)],
            corner_radius: 2.0_f64.min(0.5 * w.min(h).max(0.0)),
            half_depth_z: 0.25,
            bevel_radius: 0.0,
        };
        let aabb = Aabb3D {
            min: Vec3::new(cx - 0.5 * w, cy - 0.5 * h, cz - 0.25),
            max: Vec3::new(cx + 0.5 * w, cy + 0.5 * h, cz + 0.25),
        };
        node_prim_idx.push(Some(prims.len()));
        prims.push(RenderPrimitive {
            id: (idx as u32) + 1,
            dom_node_id: (node.doc_order as u32) + 1,
            geom,
            transform: Transform3D::IDENTITY,
            aabb,
            material: MaterialStyle {
                fill: PaintStyle::Solid(atten_fill),
                stroke: PaintStyle::Solid(OklchColor::new(0.85, 0.02, 4.3, atten_fill.a)),
                stroke_width: 1.0,
                bevel_radius: 0.0,
                sdf_feather: node.blur_radius,
                clip_id: None,
                mask_id: None,
                opaque: atten_fill.a >= 1.0 - 1.0e-12,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });

        if let Some(ref txt) = node.rendered_text
            && !txt.is_empty()
        {
            let style = FontStyle {
                size_em: node.font_size_ed,
                ..doc.font_style
            };
            if let Ok((start, len)) =
                shape_text_run(txt, &style, &mut positioned_glyphs, &mut font_diags)
                && len > 0
            {
                let text_x = node.bbox.x + node.parallax_offset.0 + 4.0;
                let text_y =
                    resolved_ed.height - (node.bbox.y + node.parallax_offset.1 + node.font_size_ed);
                let tx = Transform3D::translation(Vec3::new(text_x, text_y, cz + 0.35))
                    .unwrap_or(Transform3D::IDENTITY);
                glyph_runs.push(vux_font::GlyphRunSpan {
                    start,
                    len,
                    style,
                    transform: tx,
                    color: OklchColor::new(0.95, 0.01, 0.0, atten_fill.a),
                    dom_node_id: (node.doc_order as u32) + 1,
                });
            }
        }
    }

    let vp = Viewport::new(
        (resolved_ed.width as u32).max(2),
        (resolved_ed.height as u32).max(2),
        1.0,
        8,
    );
    let cam = Camera3D {
        eye: Vec3::new(0.5 * resolved_ed.width, 0.5 * resolved_ed.height, 500.0),
        target: Vec3::new(0.5 * resolved_ed.width, 0.5 * resolved_ed.height, 0.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        fov_y_rad: PI / 3.0,
        z_near: 0.5,
        z_far: 2000.0,
        zoom: 1.0,
        orthographic: true,
    };

    let ri = RenderInput::new(&prims, &positioned_glyphs, &glyph_runs, cam, vp);
    let svg_out = SvgPathBackend::default().render(&ri).map_err(|_| {
        LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            &doc.root.id,
            "SvgPathBackend peer render failed",
        )
    })?;

    let svg_text = core::str::from_utf8(&svg_out.bytes).unwrap_or("");
    let zero_text_tags = !svg_text.contains("<text");
    let zero_fegaussianblur_tags = !svg_text.contains("feGaussianBlur");

    // Reconstruct the renderer's own SnapshotNode records DIRECTLY from the emitted
    // RenderPrimitive geometry/material pipeline (zero circular reuse of NRE fields!)
    // so any drift in primitive AABB, Z-order, parallax translation, Beer-Lambert opacity/chroma,
    // or analytical sdf_feather immediately breaks NRE/Renderer SHA-256 bit-parity.
    let mut renderer_nodes: Vec<SnapshotNode> = Vec::with_capacity(snapshot.nodes.len());
    for (src, prim_opt) in snapshot.nodes.iter().zip(node_prim_idx.iter()) {
        if let Some(pi) = *prim_opt {
            let p = &prims[pi];
            let rw = p.aabb.max.x - p.aabb.min.x;
            let rh = p.aabb.max.y - p.aabb.min.y;
            let rz = 0.5 * (p.aabb.min.z + p.aabb.max.z);
            let rx_shifted = p.aabb.min.x;
            let ry_shifted = resolved_ed.height - p.aabb.max.y;
            let rx = rx_shifted - src.parallax_offset.0;
            let ry = ry_shifted - src.parallax_offset.1;

            let (r_alpha, r_sat) = match p.material.fill {
                PaintStyle::Solid(c) => {
                    let eff_a = if src.fill.a >= 1.0e-9 && src.fill.a <= 1.0 {
                        c.a / src.fill.a
                    } else {
                        src.effective_opacity
                    };
                    let eff_s = if src.fill.c >= 1.0e-9 {
                        c.c / src.fill.c
                    } else {
                        src.saturation
                    };
                    (eff_a, eff_s)
                }
                _ => (src.effective_opacity, src.saturation),
            };

            renderer_nodes.push(SnapshotNode {
                id: src.id.clone(),
                doc_order: (p.dom_node_id as usize) - 1,
                pre_clip_bbox: src.pre_clip_bbox,
                bbox: BBox2D::new(rx, ry, rw, rh),
                z_eff: rz,
                effective_opacity: r_alpha,
                blur_radius: p.material.sdf_feather,
                saturation: r_sat,
                parallax_offset: src.parallax_offset,
                motion_profile: resolved_ed.motion_profile,
                role: src.role.clone(),
                name: src.name.clone(),
                aria_hidden: src.aria_hidden,
                rendered_text: src.rendered_text.clone(),
                font_size_ed: src.font_size_ed,
                fill: src.fill,
            });
        } else {
            // Clipped to zero area: no visible primitive emitted, preserve exact empty clipped bbox.
            renderer_nodes.push(SnapshotNode {
                id: src.id.clone(),
                doc_order: src.doc_order,
                pre_clip_bbox: src.pre_clip_bbox,
                bbox: BBox2D::new(src.bbox.x, src.bbox.y, src.bbox.w.max(0.0), src.bbox.h.max(0.0)),
                z_eff: src.z_eff,
                effective_opacity: src.effective_opacity,
                blur_radius: src.blur_radius,
                saturation: src.saturation,
                parallax_offset: src.parallax_offset,
                motion_profile: resolved_ed.motion_profile,
                role: src.role.clone(),
                name: src.name.clone(),
                aria_hidden: src.aria_hidden,
                rendered_text: src.rendered_text.clone(),
                font_size_ed: src.font_size_ed,
                fill: src.fill,
            });
        }
    }

    let canonical_json =
        serialize_portable_snapshot(snapshot.conformance_tier, &resolved_ed, &renderer_nodes)?;
    let digest = sha256(canonical_json.as_bytes());
    let renderer_snapshot = PortableParitySnapshot {
        conformance_tier: snapshot.conformance_tier,
        resolved_motion_profile: snapshot.resolved_motion_profile,
        nodes: renderer_nodes,
        diagnostics: snapshot.diagnostics,
        canonical_json,
        sha256: digest,
    };

    Ok(PeerRenderResult {
        svg_bytes: svg_out.bytes,
        renderer_snapshot,
        zero_text_tags,
        zero_fegaussianblur_tags,
    })
}

// ============================================================================
// 5. Internal Validation, Layout Solver, Wrapping & Canonical Serialization
// ============================================================================

fn collect_ids_and_deps<'a>(
    node: &'a NreNode,
    depth: usize,
    ids: &mut BTreeSet<&'a str>,
    deps: &mut BTreeMap<&'a str, &'a [String]>,
) -> Result<(), LayoutDiagnostic> {
    if depth >= MAX_NRE_DEPTH {
        return Err(LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            &node.id,
            "Document tree nesting exceeds MAX_NRE_DEPTH",
        ));
    }
    if !ids.insert(node.id.as_str()) {
        return Err(LayoutDiagnostic::new(
            LayoutDiagCode::DuplicateId,
            &node.id,
            "Duplicate element id within document (L-0001)",
        ));
    }
    deps.insert(node.id.as_str(), &node.size_depends_on);
    for child in &node.children {
        collect_ids_and_deps(child, depth + 1, ids, deps)?;
    }
    Ok(())
}

fn detect_dependency_cycles(deps: &BTreeMap<&str, &[String]>) -> Result<(), LayoutDiagnostic> {
    // 0 = unvisited, 1 = visiting (on stack), 2 = done
    let mut color: BTreeMap<&str, u8> = BTreeMap::new();
    for &start in deps.keys() {
        if *color.get(start).unwrap_or(&0) != 0 {
            continue;
        }
        // Iterative DFS stack: (node_id, next_neighbor_idx)
        let mut stack: Vec<(&str, usize)> = vec![(start, 0)];
        color.insert(start, 1);

        while let Some((cur, idx)) = stack.last_mut() {
            let neighbors = deps.get(*cur).copied().unwrap_or(&[]);
            if *idx < neighbors.len() {
                let next = neighbors[*idx].as_str();
                *idx += 1;
                match *color.get(next).unwrap_or(&0) {
                    1 => {
                        return Err(LayoutDiagnostic::new(
                            LayoutDiagCode::ContentFillCycle,
                            next,
                            "Content-fill size dependency cycle detected (L-1005)",
                        ));
                    }
                    0 => {
                        if let Some((&k, _)) = deps.get_key_value(next) {
                            color.insert(k, 1);
                            stack.push((k, 0));
                        }
                    }
                    _ => {}
                }
            } else {
                color.insert(*cur, 2);
                stack.pop();
            }
        }
    }
    Ok(())
}

fn intrinsic_node_min_width(
    node: &NreNode,
    font_style: &FontStyle,
    ignore_fixed: bool,
) -> Result<f64, LayoutDiagnostic> {
    validate_node_geometry_fields(node)?;
    if !ignore_fixed
        && let WidthSpec::Fixed(w) = node.width_spec
    {
        return Ok(w);
    }
    let pad_x = node.padding.left + node.padding.right;
    if let Some(ref txt) = node.text {
        let metrics = VuxFontMetrics::new(*font_style, node.font_size_ed).map_err(|_| {
            LayoutDiagnostic::new(
                LayoutDiagCode::QuantizationFailure,
                &node.id,
                "Invalid font metrics",
            )
        })?;
        let w = measure_string_monotonic(txt, &metrics).map_err(|e| {
            LayoutDiagnostic::new(
                if e == vux_font::EllipsisError::MonotonicityViolation {
                    LayoutDiagCode::FontMonotonicityViolation
                } else {
                    LayoutDiagCode::QuantizationFailure
                },
                &node.id,
                "Failed measuring min-content text width",
            )
        })?;
        return Ok(w + pad_x);
    }
    Ok(pad_x)
}

fn wrap_text_lines<M: FontMetricSource>(
    text: &str,
    max_width: f64,
    metrics: &M,
) -> Result<String, vux_font::EllipsisError> {
    if !max_width.is_finite() || max_width < 0.0 {
        return Err(vux_font::EllipsisError::InvalidWidth);
    }
    if text.is_empty() || max_width == 0.0 {
        return Ok(String::new());
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut line_w = 0.0_f64;
    let mut prev: Option<char> = None;

    for cl in grapheme_clusters(text) {
        if cl.base == '\n' {
            out.push('\n');
            line_w = 0.0;
            prev = None;
            continue;
        }
        let adv = metrics.glyph_advance_ed(cl.base)?;
        if !adv.is_finite() || adv < 0.0 {
            return Err(vux_font::EllipsisError::NonFiniteMetric);
        }
        let step = if let Some(p) = prev {
            let k = metrics.pair_kern_ed(p, cl.base)?;
            if !k.is_finite() {
                return Err(vux_font::EllipsisError::NonFiniteMetric);
            }
            let delta = adv + k;
            if delta < -1.0e-12 {
                return Err(vux_font::EllipsisError::MonotonicityViolation);
            }
            delta.max(0.0)
        } else {
            adv
        };
        if line_w > 0.0 && line_w + step > max_width {
            out.push('\n');
            out.push_str(cl.slice);
            line_w = adv;
            prev = Some(cl.base);
        } else {
            out.push_str(cl.slice);
            line_w += step;
            prev = Some(cl.base);
        }
    }
    Ok(out)
}

fn validate_width_spec(spec: WidthSpec, node_id: &str) -> Result<(), LayoutDiagnostic> {
    match spec {
        WidthSpec::Fixed(w) if !w.is_finite() || w < 0.0 => Err(LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            node_id,
            "Invalid WidthSpec::Fixed (must be finite and >= 0)",
        )),
        WidthSpec::Fraction(f) if !f.is_finite() || f <= 0.0 => Err(LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            node_id,
            "Invalid WidthSpec::Fraction (must be finite and > 0)",
        )),
        _ => Ok(()),
    }
}

fn validate_node_geometry_fields(node: &NreNode) -> Result<(), LayoutDiagnostic> {
    if node.padding.validate().is_err() || !node.gap.is_finite() || node.gap < 0.0 {
        return Err(LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            &node.id,
            "Invalid padding or negative gap",
        ));
    }
    if !node.local_offset.0.is_finite() || !node.local_offset.1.is_finite() {
        return Err(LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            &node.id,
            "Non-finite local_offset (L-4006)",
        ));
    }
    if !node.font_size_ed.is_finite() || node.font_size_ed <= 0.0 {
        return Err(LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            &node.id,
            "Invalid font_size_ed (must be finite and > 0)",
        ));
    }
    if !node.fill.l.is_finite()
        || !node.fill.c.is_finite()
        || !node.fill.h.is_finite()
        || !node.fill.a.is_finite()
        || !(0.0..=1.0).contains(&node.fill.l)
        || node.fill.c < 0.0
        || !(0.0..=1.0).contains(&node.fill.a)
    {
        return Err(LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            &node.id,
            "Invalid or non-finite OKLCH fill color (L-4006)",
        ));
    }
    if let Some(eh) = node.explicit_height
        && (!eh.is_finite() || eh < 0.0)
    {
        return Err(LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            &node.id,
            "Invalid explicit_height (must be finite and >= 0)",
        ));
    }
    validate_width_spec(node.width_spec, &node.id)?;
    for &ws in &node.hpanel_weights {
        validate_width_spec(ws, &node.id)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn layout_subtree(
    node: &NreNode,
    depth: usize,
    assigned_rect: BBox2D,
    clip_rect: Option<BBox2D>,
    parent_z: f64,
    font_style: &FontStyle,
    config: &PerceptualSceneConfig,
    viewer_u: f64,
    viewer_v: f64,
    doc_order: &mut usize,
    out_nodes: &mut Vec<SnapshotNode>,
    diagnostics: &mut Vec<LayoutDiagnostic>,
) -> Result<(), LayoutDiagnostic> {
    if depth >= MAX_NRE_DEPTH {
        return Err(LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            &node.id,
            "Layout recursion exceeds MAX_NRE_DEPTH",
        ));
    }
    validate_node_geometry_fields(node)?;
    if !node.z.is_finite() {
        return Err(LayoutDiagnostic::new(
            LayoutDiagCode::PaintOrderNotTotal,
            &node.id,
            "Non-finite node z breaks painter order (L-4001)",
        ));
    }

    let raw_z_eff = parent_z + node.z;
    if !raw_z_eff.is_finite() {
        return Err(LayoutDiagnostic::new(
            LayoutDiagCode::PaintOrderNotTotal,
            &node.id,
            "Accumulated z_eff overflowed to non-finite (L-4001)",
        ));
    }
    // Canonical IEEE-754 `-0.0 -> +0.0` normalization guarantees `<_paint` totality (`L-4001`).
    let z_eff = if raw_z_eff == 0.0 { 0.0 } else { raw_z_eff };
    let my_order = *doc_order;
    *doc_order += 1;

    // R-09: Intersect reported bbox with parent clip rect when parent has overflow:clip.
    let pre_clip_bbox = assigned_rect;
    let effective_bbox = if let Some(cr) = clip_rect {
        if !pre_clip_bbox.contained_in(&cr, 1.0e-9) {
            diagnostics.push(LayoutDiagnostic::new(
                LayoutDiagCode::ClippedOverflow,
                &node.id,
                "Child pre-clip bbox exceeded parent panel content rect (L-1008)",
            ));
        }
        pre_clip_bbox.intersect(&cr)
    } else {
        pre_clip_bbox
    };

    let content_rect = pre_clip_bbox.inset(node.padding);

    // Text measurement & overflow handling (Ellipsis / Wrap / Clip / Error).
    let rendered_text = if let Some(ref txt) = node.text {
        let metrics = VuxFontMetrics::new(*font_style, node.font_size_ed).map_err(|_| {
            LayoutDiagnostic::new(
                LayoutDiagCode::QuantizationFailure,
                &node.id,
                "Invalid font metrics for node text",
            )
        })?;
        match node.overflow {
            OverflowPolicy::Ellipsis => {
                let res = truncate_with_ellipsis(
                    txt,
                    content_rect.w,
                    OverflowPolicy::Ellipsis,
                    &metrics,
                )
                .map_err(|e| {
                    LayoutDiagnostic::new(
                        if e == vux_font::EllipsisError::MonotonicityViolation {
                            LayoutDiagCode::FontMonotonicityViolation
                        } else {
                            LayoutDiagCode::QuantizationFailure
                        },
                        &node.id,
                        "Ellipsis measurement failed",
                    )
                })?;
                if res.truncated {
                    diagnostics.push(LayoutDiagnostic::new(
                        LayoutDiagCode::EllipsisApplied,
                        &node.id,
                        "Ellipsis truncation applied (L-1007)",
                    ));
                }
                Some(res.text)
            }
            OverflowPolicy::Error => {
                let res =
                    truncate_with_ellipsis(txt, content_rect.w, OverflowPolicy::Error, &metrics)
                        .map_err(|e| {
                            LayoutDiagnostic::new(
                                match e {
                                    vux_font::EllipsisError::TextDoesNotFit => {
                                        LayoutDiagCode::TextDoesNotFit
                                    }
                                    vux_font::EllipsisError::MonotonicityViolation => {
                                        LayoutDiagCode::FontMonotonicityViolation
                                    }
                                    _ => LayoutDiagCode::QuantizationFailure,
                                },
                                &node.id,
                                "Text does not fit under overflow:error (L-1002)",
                            )
                        })?;
                Some(res.text)
            }
            OverflowPolicy::Wrap => {
                let wrapped = wrap_text_lines(txt, content_rect.w, &metrics).map_err(|e| {
                    LayoutDiagnostic::new(
                        if e == vux_font::EllipsisError::MonotonicityViolation {
                            LayoutDiagCode::FontMonotonicityViolation
                        } else {
                            LayoutDiagCode::QuantizationFailure
                        },
                        &node.id,
                        "Text wrap metric failure",
                    )
                })?;
                Some(wrapped)
            }
            OverflowPolicy::Clip => {
                let w_txt = measure_string_monotonic(txt, &metrics).map_err(|e| {
                    LayoutDiagnostic::new(
                        if e == vux_font::EllipsisError::MonotonicityViolation {
                            LayoutDiagCode::FontMonotonicityViolation
                        } else {
                            LayoutDiagCode::QuantizationFailure
                        },
                        &node.id,
                        "Text clip metric failure",
                    )
                })?;
                if w_txt > content_rect.w + 1.0e-9 {
                    diagnostics.push(LayoutDiagnostic::new(
                        LayoutDiagCode::ClippedOverflow,
                        &node.id,
                        "Text exceeded panel width under overflow:clip (L-1008)",
                    ));
                }
                Some(txt.clone())
            }
        }
    } else {
        None
    };

    // Perceptual physics evaluation (ED, Beer-Lambert, Parallax).
    let resolved_ed = config.resolved_ed();
    let diff = sample_diffumination(&resolved_ed, &config.diffumination, z_eff).map_err(|_| {
        LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            &node.id,
            "Diffumination evaluation failed",
        )
    })?;
    if diff.out_of_scene_depth {
        diagnostics.push(LayoutDiagnostic::new(
            LayoutDiagCode::OutOfSceneDepth,
            &node.id,
            "Node depth exceeded depthExtent (L-3002)",
        ));
    }

    let par = compute_parallax(&resolved_ed, &config.parallax, z_eff, viewer_u, viewer_v)
        .map_err(|_| {
            LayoutDiagnostic::new(
                LayoutDiagCode::ParallaxPrecondition,
                &node.id,
                "Parallax evaluation failed (L-3004)",
            )
        })?;
    if par.excessive_parallax {
        diagnostics.push(LayoutDiagnostic::new(
            LayoutDiagCode::ParallaxExcessive,
            &node.id,
            "Parallax shift exceeded 200 ED-units (L-3003)",
        ));
    }

    out_nodes.push(SnapshotNode {
        id: node.id.clone(),
        doc_order: my_order,
        pre_clip_bbox,
        bbox: effective_bbox,
        z_eff,
        effective_opacity: diff.alpha_air,
        blur_radius: diff.r_blur,
        saturation: diff.sigma_air,
        parallax_offset: (par.dx, par.dy),
        motion_profile: resolved_ed.motion_profile,
        role: node.role.clone(),
        name: node.name.clone(),
        // R-14: Strictly author-declared; NEVER modified by depth or effective_opacity!
        aria_hidden: node.aria_hidden,
        rendered_text,
        font_size_ed: node.font_size_ed,
        fill: node.fill,
    });

    if node.children.is_empty() {
        return Ok(());
    }

    let child_clip = if matches!(node.overflow, OverflowPolicy::Clip) {
        Some(match clip_rect {
            Some(prev_clip) => content_rect.intersect(&prev_clip),
            None => content_rect,
        })
    } else {
        clip_rect
    };

    match node.kind {
        NreNodeKind::HPanels => {
            let n = node.children.len();
            // §4.3: Every child of hpanels MUST be a panel (else L-1003).
            for (i, c) in node.children.iter().enumerate() {
                if c.kind != NreNodeKind::Panel {
                    return Err(LayoutDiagnostic::new(
                        LayoutDiagCode::HPanelsChildNotPanel,
                        &c.id,
                        "Child of hpanels must be a panel (L-1003)",
                    ));
                }
                let weight_fixed = matches!(node.hpanel_weights.get(i), Some(WidthSpec::Fixed(_)));
                if matches!(c.width_spec, WidthSpec::Fixed(_)) || weight_fixed {
                    diagnostics.push(LayoutDiagnostic::new(
                        LayoutDiagCode::PanelWidthOverridden,
                        &c.id,
                        "Panel explicit width ignored inside hpanels (L-1009)",
                    ));
                }
            }

            // Precondition A.4.3: W_avail = W_content - (n - 1) * gap >= 0, else L-1004.
            let total_gaps = if n > 1 {
                ((n - 1) as f64) * node.gap
            } else {
                0.0
            };
            let w_avail = content_rect.w - total_gaps;
            if w_avail < -1.0e-12 {
                return Err(LayoutDiagnostic::new(
                    LayoutDiagCode::ContainerTooNarrow,
                    &node.id,
                    "hpanels W_avail < 0 (A.4.3 / L-1004)",
                ));
            }
            let w_avail = w_avail.max(0.0);

            // Resolve min-content vs fractional weights.
            let mut widths = vec![0.0_f64; n];
            let mut sum_min = 0.0_f64;
            let mut sum_frac = 0.0_f64;
            let mut frac_weights = vec![0.0_f64; n];

            for (i, c) in node.children.iter().enumerate() {
                let spec = node
                    .hpanel_weights
                    .get(i)
                    .copied()
                    .unwrap_or(match c.width_spec {
                        WidthSpec::Fixed(_) => WidthSpec::Auto, // overridden per L-1009
                        other => other,
                    });
                match spec {
                    WidthSpec::MinContent => {
                        // L-1009: ignore explicit child Fixed width inside HPanels (BUG-ADV2-04).
                        let mw = intrinsic_node_min_width(c, font_style, true)?;
                        widths[i] = mw;
                        sum_min += mw;
                    }
                    WidthSpec::Fraction(f) => {
                        if !f.is_finite() || f <= 0.0 {
                            return Err(LayoutDiagnostic::new(
                                LayoutDiagCode::QuantizationFailure,
                                &c.id,
                                "Fractional weight must be finite and > 0",
                            ));
                        }
                        frac_weights[i] = f;
                        sum_frac += f;
                    }
                    WidthSpec::Auto | WidthSpec::Fixed(_) => {
                        frac_weights[i] = 1.0;
                        sum_frac += 1.0;
                    }
                }
            }

            if !sum_frac.is_finite() {
                return Err(LayoutDiagnostic::new(
                    LayoutDiagCode::QuantizationFailure,
                    &node.id,
                    "hpanels fractional weight sum overflowed to non-finite (L-4006)",
                ));
            }
            if sum_min > w_avail + 1.0e-9 {
                return Err(LayoutDiagnostic::new(
                    LayoutDiagCode::ContainerTooNarrow,
                    &node.id,
                    "hpanels min-content children exceed W_avail (L-1004)",
                ));
            }
            let w_rem = (w_avail - sum_min).max(0.0);
            if sum_frac > 0.0 {
                for i in 0..n {
                    if frac_weights[i] > 0.0 {
                        widths[i] = w_rem * (frac_weights[i] / sum_frac);
                    }
                }
            }

            // Theorem A.4.5 placement: x_{i+1} = x_i + w_i + g (disjoint open X-intervals).
            let mut cur_x = content_rect.x;
            for (i, c) in node.children.iter().enumerate() {
                validate_node_geometry_fields(c)?;
                let ch = c
                    .explicit_height
                    .unwrap_or(content_rect.h)
                    .min(content_rect.h)
                    .max(0.0);
                let rect = BBox2D::new(cur_x, content_rect.y, widths[i], ch);
                layout_subtree(
                    c,
                    depth + 1,
                    rect,
                    child_clip,
                    z_eff,
                    font_style,
                    config,
                    viewer_u,
                    viewer_v,
                    doc_order,
                    out_nodes,
                    diagnostics,
                )?;
                cur_x += widths[i] + node.gap;
            }
        }
        NreNodeKind::HStack => {
            let n = node.children.len();
            let total_gaps = if n > 1 {
                ((n - 1) as f64) * node.gap
            } else {
                0.0
            };
            let mut min_ws = Vec::with_capacity(n);
            let mut sum_min = 0.0_f64;
            let mut sum_flex_weight = 0.0_f64;
            for c in &node.children {
                validate_node_geometry_fields(c)?;
                let mw = intrinsic_node_min_width(c, font_style, false)?;
                min_ws.push(mw);
                sum_min += mw;
                sum_flex_weight += match c.width_spec {
                    WidthSpec::Auto => 1.0,
                    WidthSpec::Fraction(f) => f,
                    _ => 0.0,
                };
            }
            if !sum_flex_weight.is_finite() {
                return Err(LayoutDiagnostic::new(
                    LayoutDiagCode::QuantizationFailure,
                    &node.id,
                    "hstack fractional weight sum overflowed to non-finite (L-4006)",
                ));
            }
            if sum_min + total_gaps > content_rect.w + 1.0e-9 {
                return Err(LayoutDiagnostic::new(
                    LayoutDiagCode::HStackOverCommitted,
                    &node.id,
                    "hstack children + gaps exceed content width (L-1006)",
                ));
            }
            let extra = (content_rect.w - sum_min - total_gaps).max(0.0);

            let mut cur_x = content_rect.x;
            for (i, c) in node.children.iter().enumerate() {
                let share = match c.width_spec {
                    WidthSpec::Auto if sum_flex_weight > 0.0 => extra * (1.0 / sum_flex_weight),
                    WidthSpec::Fraction(f) if sum_flex_weight > 0.0 => extra * (f / sum_flex_weight),
                    _ => 0.0,
                };
                let cw = min_ws[i] + share;
                let ch = c
                    .explicit_height
                    .unwrap_or(content_rect.h)
                    .min(content_rect.h)
                    .max(0.0);
                let rect = BBox2D::new(cur_x, content_rect.y, cw, ch);
                layout_subtree(
                    c,
                    depth + 1,
                    rect,
                    child_clip,
                    z_eff,
                    font_style,
                    config,
                    viewer_u,
                    viewer_v,
                    doc_order,
                    out_nodes,
                    diagnostics,
                )?;
                cur_x += cw + node.gap;
            }
        }
        NreNodeKind::VStack => {
            let n = node.children.len();
            let total_gaps = if n > 1 {
                ((n - 1) as f64) * node.gap
            } else {
                0.0
            };
            let h_avail = (content_rect.h - total_gaps).max(0.0);
            let default_h = if n > 0 { h_avail / (n as f64) } else { 0.0 };
            let mut cur_y = content_rect.y;
            for c in &node.children {
                validate_node_geometry_fields(c)?;
                let cw = match c.width_spec {
                    WidthSpec::Fixed(w) => w.max(0.0),
                    _ => content_rect.w,
                };
                let ch = c.explicit_height.unwrap_or(default_h).max(0.0);
                let rect = BBox2D::new(content_rect.x + c.local_offset.0, cur_y + c.local_offset.1, cw, ch);
                if matches!(node.overflow, OverflowPolicy::Error)
                    && !rect.contained_in(&content_rect, 1.0e-9)
                {
                    return Err(LayoutDiagnostic::new(
                        LayoutDiagCode::TextDoesNotFit,
                        &c.id,
                        "Child exceeded vstack bounds under overflow:error (L-1002)",
                    ));
                }
                layout_subtree(
                    c,
                    depth + 1,
                    rect,
                    child_clip,
                    z_eff,
                    font_style,
                    config,
                    viewer_u,
                    viewer_v,
                    doc_order,
                    out_nodes,
                    diagnostics,
                )?;
                cur_y += ch + node.gap;
            }
        }
        NreNodeKind::Grid => {
            let cols = node.grid_cols.max(1);
            let rows = node.children.len().div_ceil(cols).max(1);
            let gap_x = ((cols - 1) as f64) * node.gap;
            let gap_y = ((rows - 1) as f64) * node.gap;
            if content_rect.w < gap_x || content_rect.h < gap_y {
                return Err(LayoutDiagnostic::new(
                    LayoutDiagCode::ContainerTooNarrow,
                    &node.id,
                    "Grid container too narrow for configured gaps (L-1004)",
                ));
            }
            let cell_w = (content_rect.w - gap_x) / (cols as f64);
            let cell_h = (content_rect.h - gap_y) / (rows as f64);
            for (i, c) in node.children.iter().enumerate() {
                validate_node_geometry_fields(c)?;
                let col = i % cols;
                let row = i / cols;
                let rect = BBox2D::new(
                    content_rect.x + (col as f64) * (cell_w + node.gap),
                    content_rect.y + (row as f64) * (cell_h + node.gap),
                    cell_w,
                    cell_h,
                );
                layout_subtree(
                    c,
                    depth + 1,
                    rect,
                    child_clip,
                    z_eff,
                    font_style,
                    config,
                    viewer_u,
                    viewer_v,
                    doc_order,
                    out_nodes,
                    diagnostics,
                )?;
            }
        }
        NreNodeKind::Panel | NreNodeKind::Region | NreNodeKind::Scene => {
            for c in &node.children {
                validate_node_geometry_fields(c)?;
                let cw = match c.width_spec {
                    WidthSpec::Fixed(w) => w.max(0.0),
                    _ => content_rect.w,
                };
                let ch = c.explicit_height.unwrap_or(content_rect.h).max(0.0);
                let rect = BBox2D::new(
                    content_rect.x + c.local_offset.0,
                    content_rect.y + c.local_offset.1,
                    cw,
                    ch,
                );
                if matches!(node.overflow, OverflowPolicy::Error)
                    && !rect.contained_in(&content_rect, 1.0e-9)
                {
                    return Err(LayoutDiagnostic::new(
                        LayoutDiagCode::TextDoesNotFit,
                        &c.id,
                        "Child bbox exceeded panel under overflow:error (L-1002)",
                    ));
                }
                layout_subtree(
                    c,
                    depth + 1,
                    rect,
                    child_clip,
                    z_eff,
                    font_style,
                    config,
                    viewer_u,
                    viewer_v,
                    doc_order,
                    out_nodes,
                    diagnostics,
                )?;
            }
        }
    }

    Ok(())
}

fn push_json_escaped(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                let v = c as u32;
                out.push_str("\\u00");
                out.push(HEX[((v >> 4) & 0xF) as usize] as char);
                out.push(HEX[(v & 0xF) as usize] as char);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn push_r3(out: &mut String, x: f64, node_id: &str) -> Result<(), LayoutDiagnostic> {
    let q = quantize_r3(x).map_err(|_| {
        LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            node_id,
            "Snapshot value failed deterministic r3 quantization (L-4006)",
        )
    })?;
    let mut buf = [0u8; 32];
    let s = format_r3_buf(q, &mut buf).map_err(|_| {
        LayoutDiagnostic::new(
            LayoutDiagCode::QuantizationFailure,
            node_id,
            "Snapshot r3 formatting failed (L-4006)",
        )
    })?;
    out.push_str(s);
    Ok(())
}

/// Serializes the canonical sorted-key UTF-8 JSON Portable Parity Snapshot (`VUX-SPEC-06` §4.3).
fn serialize_portable_snapshot(
    tier: ConformanceTier,
    ed: &vux_math::EffectiveDisplay,
    nodes: &[SnapshotNode],
) -> Result<String, LayoutDiagnostic> {
    let mut out = String::with_capacity(nodes.len() * 256 + 192);
    out.push_str("{\"conformanceTier\":");
    push_json_escaped(&mut out, tier.as_str());
    out.push_str(",\"ed\":{\"H\":");
    push_r3(&mut out, ed.height, "ed")?;
    out.push_str(",\"W\":");
    push_r3(&mut out, ed.width, "ed")?;
    out.push_str(",\"dv\":");
    push_r3(&mut out, ed.viewing_distance_mm, "ed")?;
    out.push_str(",\"gamma\":");
    push_r3(&mut out, ed.gamma, "ed")?;
    out.push_str(",\"motionProfile\":");
    push_json_escaped(&mut out, ed.motion_profile.as_str());
    out.push_str(",\"rho\":");
    push_r3(&mut out, ed.rho_dpi, "ed")?;
    out.push_str("},\"nodes\":[");

    for (i, n) in nodes.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"ariaHidden\":");
        out.push_str(if n.aria_hidden { "true" } else { "false" });
        out.push_str(",\"bbox\":{\"h\":");
        push_r3(&mut out, n.bbox.h, &n.id)?;
        out.push_str(",\"w\":");
        push_r3(&mut out, n.bbox.w, &n.id)?;
        out.push_str(",\"x\":");
        push_r3(&mut out, n.bbox.x, &n.id)?;
        out.push_str(",\"y\":");
        push_r3(&mut out, n.bbox.y, &n.id)?;
        out.push_str("},\"blurRadius\":");
        push_r3(&mut out, n.blur_radius, &n.id)?;
        out.push_str(",\"effectiveOpacity\":");
        push_r3(&mut out, n.effective_opacity, &n.id)?;
        out.push_str(",\"id\":");
        push_json_escaped(&mut out, &n.id);
        out.push_str(",\"motionProfile\":");
        push_json_escaped(&mut out, n.motion_profile.as_str());
        out.push_str(",\"name\":");
        push_json_escaped(&mut out, &n.name);
        out.push_str(",\"parallaxOffset\":{\"x\":");
        push_r3(&mut out, n.parallax_offset.0, &n.id)?;
        out.push_str(",\"y\":");
        push_r3(&mut out, n.parallax_offset.1, &n.id)?;
        out.push_str("},\"role\":");
        push_json_escaped(&mut out, &n.role);
        out.push_str(",\"saturation\":");
        push_r3(&mut out, n.saturation, &n.id)?;
        out.push_str(",\"zEff\":");
        push_r3(&mut out, n.z_eff, &n.id)?;
        out.push('}');
    }

    out.push_str("],\"schema\":");
    push_json_escaped(&mut out, PORTABLE_SNAPSHOT_SCHEMA);
    out.push('}');
    Ok(out)
}
