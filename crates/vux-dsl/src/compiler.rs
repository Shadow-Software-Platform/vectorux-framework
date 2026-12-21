//! Deterministic Multi-Pass `VUX-DSL` -> `VuxScreenGraph` + Runtime Blueprint Compiler
//! (`VUX-SPEC-08` FR-DSL-01..03).
//!
//! Lowers all unified paradigms into exact VectorUX analytical equations:
//! - W3C DTCG / Figma Variable Collections + Modes (`tokens`, `$token`)
//! - 18 verified OKLCH Themes (`theme extends "..."`)
//! - Parameterized Master Components, Variants & Slots (`component`, `variant`, `slot`)
//! - Figma Auto Layout (`row`, `col`, `grid`, `hpanels`, `hug`, `fill`, `gap`, `pad`, `align`)
//! - Canva Anchors & Grid Snapping (`anchor`, `snap`)
//! - PlantUML Salt concise wireframe shorthand (`salt { ... }`)
//! - All 14 `VUX-EQ` `PrimitiveGeom` equations + SVG `<path d="...">` contour parser
//! - 14-Spec Catalog Instancing (`atomic`, `artifact`, `template`)
//! - Live WCAG 2.1 contrast auditing & exact OKLCH lightness auto-fix suggestions
//! - `VuxScreenGraph` validation & canonical FIPS 180-4 SHA-256 hashing.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vux_font::{FontMode, FontStyle, TextDirection};
use vux_math::{
    Camera3D, ConformanceTier, ContourSeg2D, CubicBezier3, Line3, MaterialStyle, OklchColor, PI,
    PaintStyle, PrimitiveGeom, QuadBezier3, RationalConicArc3, Sha256Hasher, SpringParams,
    SpringState, Superellipse3, Transform3D, Vec2, Vec3, Viewport, abs_f64, wcag_contrast_ratio,
};
use vux_render::{
    BuilderMode, KeyframeChannel, KeyframeEasing, KeyframeSample, KeyframeTrack, LayoutRule,
    NodeStateOverride, RuntimeTarget, SCREEN_SOR_SCHEMA_VERSION, ScreenNode, ScreenStateDef,
    ScreenTextSpec, SpringBinding, SpringPreset, StateMachineSpec, VectorFieldSpec, VuxScreenGraph,
    build_artifact_nodes, build_atomic_node, build_template_graph, compute_primitive_aabb,
    find_artifact, find_atomic, find_template, find_theme, fractional_index_for_ordinal,
};

use crate::ast::{
    ComponentDecl, ContextDecl, ContextMenuItemDef, DslDocument, DslEvalEnv, DslValue,
    EventHandlerDef, Expr, JourneyDecl, NavigationDecl, NodeDecl, PropAssign, SaltCell,
    ScopeLevel, ScreenDecl, SourceNodeId, SourceOrigin, UnOp, evaluate_dsl_expr, norm_zero,
};
use crate::diagnostics::{
    DslDiagCode, DslDiagnostic, DslSeverity, Span, SuggestedFix, suggest_closest,
};
use crate::lexer::{CONSTRUCT_KEYWORDS, HighlightSpan};
use crate::parser::{ParseOutput, is_builtin_construct, parse_dsl};

/// Maximum component expansion depth preventing infinite cyclic recursion (`NFR-DSL-05`).
pub const MAX_COMPONENT_DEPTH: usize = 16;
/// Maximum `.vuxdsl` import chain depth (`VUX-SPEC-12` P1.2 / R-04).
pub const MAX_DSL_IMPORT_DEPTH: usize = 16;
/// Maximum total `.vuxdsl` files loaded across one import graph (`VUX-SPEC-12` P1.2 / R-04).
pub const MAX_DSL_IMPORT_FILES: usize = 64;

/// All recognized node property names for validation & typo suggestions.
pub const KNOWN_NODE_PROPS: &[&str] = &[
    "x",
    "y",
    "z",
    "w",
    "h",
    "width",
    "height",
    "depth",
    "radius",
    "corner_radius",
    "bevel",
    "stroke_width",
    "feather",
    "fill",
    "stroke",
    "color",
    "bg",
    "background",
    "text",
    "label",
    "placeholder",
    "value",
    "min",
    "max",
    "font",
    "font_size",
    "weight",
    "tracking",
    "text_color",
    "opacity",
    "opaque",
    "visible",
    "enabled",
    "disabled",
    "focusable",
    "tab_index",
    "role",
    "aria_label",
    "layout",
    "gap",
    "pad",
    "pad_x",
    "pad_y",
    "padding",
    "margin",
    "align",
    "justify",
    "anchor",
    "order",
    "snap",
    "overflow",
    "clip",
    "rotate",
    "scale",
    "spring",
    "field",
    "smin",
    "d",
    "p0",
    "p1",
    "p2",
    "p3",
    "major_r",
    "minor_r",
    "eps",
    "eps1",
    "eps2",
    "columns",
    "cols",
    "title",
    "viewport",
    "target",
    "theme",
    "spec",
    "mode",
    "variant",
    "checked",
    "selected",
    "input_type",
    "type",
    "visible_in",
    "tag",
    "route",
    "parent",
    "screen",
    "camera",
    "motion_profile",
    "z_near",
    "z_far",
    "fov",
    // Gaussian Splat Viewport & Rendering Properties
    "source",
    "projection",
    "mode",
    "color_map",
    "contours",
    "wireframe",
    "wireframe_budget",
    "max_splats",
    "a11y_summary",
    "slice_plane",
    "camera_eye",
    "camera_target",
    "camera_up",
    "camera_fov",
    "camera_near",
    "camera_far",
    "orthographic",
    "peak_luma_upper_bound",
];

/// Resolved theme palette used during lowering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedTheme {
    pub bg: OklchColor,
    pub surface: OklchColor,
    pub primary: OklchColor,
    pub accent: OklchColor,
    pub text: OklchColor,
    pub border: OklchColor,
}

impl Default for ResolvedTheme {
    fn default() -> Self {
        Self {
            bg: OklchColor::new(0.14, 0.02, 4.45, 1.0),
            surface: OklchColor::new(0.21, 0.025, 4.45, 1.0),
            primary: OklchColor::new(0.64, 0.17, 4.35, 1.0),
            accent: OklchColor::new(0.76, 0.16, 2.55, 1.0),
            text: OklchColor::new(0.96, 0.01, 4.45, 1.0),
            border: OklchColor::new(0.38, 0.03, 4.45, 1.0),
        }
    }
}

/// Entity metadata emitted alongside every `ScreenNode` for live jQuery/Unity manipulation,
/// 5-tier scope resolution, event routing, and headless equation assertions.
#[derive(Debug, Clone)]
pub struct EntityBlueprint {
    pub node_id: u32,
    pub dom_id: String,
    pub source_node_id: SourceNodeId,
    pub source_origin: SourceOrigin,
    pub kind: String,
    pub classes: Vec<String>,
    pub scope_level: ScopeLevel,
    pub parent_node_id: Option<u32>,
    pub visible: bool,
    pub enabled: bool,
    pub attrs: BTreeMap<String, DslValue>,
    pub provides: BTreeMap<String, DslValue>,
    pub events: Vec<EventHandlerDef>,
    pub context_menu: Vec<ContextMenuItemDef>,
    /// Ordered reactive provides: `(key, expr, eval_in_parent)`.
    /// Caller component params set `eval_in_parent = true`; body/node `provide`s set `false`.
    pub reactive_provides: Vec<(String, Expr, bool)>,
    pub reactive_props: BTreeMap<String, Expr>,
    pub source_span: Span,
    pub min_wcag_contrast: Option<f64>,
}

/// Compiled single screen ready for `VuxScreenGraph` projection, rendering, or `RuntimeWorld` loading.
#[derive(Debug, Clone)]
pub struct CompiledScreen {
    pub id: String,
    pub title: String,
    pub default_target: RuntimeTarget,
    pub theme_name: String,
    pub theme: ResolvedTheme,
    pub graph: VuxScreenGraph,
    pub entities: Vec<EntityBlueprint>,
    pub screen_provides: BTreeMap<String, DslValue>,
    pub screen_events: Vec<EventHandlerDef>,
    pub screen_context_menu: Vec<ContextMenuItemDef>,
    pub sor_sha256: [u8; 32],
}

impl CompiledScreen {
    /// Affinely projects this screen's design-viewport geometry (`[0..W] x [0..H]`) into
    /// canonical VectorUX centered world units (`[-20..+20] x [-12..+12]`, strictly within
    /// the ARMv6-M fixed-point Q16 domain `D_Q = [-180, +180]`) so ALL 7 display backends
    /// (including Class 0 Braille & Class 1A Mono 1-bit OLED) render centered with 0 overflows.
    pub fn to_dq_world_graph(&self) -> VuxScreenGraph {
        let mut g = self.graph.clone();
        let vw = (g.design_viewport.width as f64).max(1.0);
        let vh = (g.design_viewport.height as f64).max(1.0);
        let scale = (40.0 / vw).min(24.0 / vh).min(1.0);
        let cx0 = vw * 0.5;
        let cy0 = vh * 0.5;

        let map_pt = |p: Vec3| -> Vec3 {
            Vec3::new(
                ((p.x - cx0) * scale).clamp(-120.0, 120.0),
                ((cy0 - p.y) * scale).clamp(-120.0, 120.0),
                (p.z * scale).clamp(-60.0, 60.0),
            )
        };
        let map_p2 = |p: Vec2| -> Vec2 {
            Vec2::new(
                ((p.x - cx0) * scale).clamp(-120.0, 120.0),
                ((cy0 - p.y) * scale).clamp(-120.0, 120.0),
            )
        };

        for seg in &mut g.contour_segs {
            match seg {
                ContourSeg2D::Line { p0, p1 } => {
                    *p0 = map_p2(*p0);
                    *p1 = map_p2(*p1);
                }
                ContourSeg2D::Quad { p0, p1, p2 } => {
                    *p0 = map_p2(*p0);
                    *p1 = map_p2(*p1);
                    *p2 = map_p2(*p2);
                }
                ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                    *p0 = map_p2(*p0);
                    *p1 = map_p2(*p1);
                    *p2 = map_p2(*p2);
                    *p3 = map_p2(*p3);
                }
            }
        }

        for node in &mut g.nodes {
            // `node.geom` already carries resolved world-space coordinates after `map_pt`.
            // Normalize EVERY `LayoutRule` variant (`Fixed`, `StackRow`, `StackCol`, `Anchored`)
            // so `project_screen` never applies raw unscaled pixel offsets or parent sums!
            let has_geom = node.geom.is_some();
            if has_geom {
                node.layout = LayoutRule::Fixed {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                    depth_z: 0.0,
                };
                node.parent = None;
            } else {
                if let LayoutRule::Fixed {
                    x,
                    y,
                    w,
                    h,
                    depth_z,
                } = &mut node.layout
                {
                    let nw = (*w * scale).max(0.25);
                    let nh = (*h * scale).max(0.25);
                    *x = (((*x + *w * 0.5) - cx0) * scale).clamp(-60.0, 60.0);
                    *y = ((cy0 - (*y + *h * 0.5)) * scale).clamp(-60.0, 60.0);
                    *w = nw;
                    *h = nh;
                    *depth_z = (*depth_z * scale).clamp(-30.0, 30.0);
                } else {
                    node.layout = LayoutRule::Fixed {
                        x: 0.0,
                        y: 0.0,
                        w: 1.0,
                        h: 1.0,
                        depth_z: 0.0,
                    };
                }
                node.parent = None;
            }
            if node.transform.m[0][3] != 0.0
                || node.transform.m[1][3] != 0.0
                || node.transform.m[2][3] != 0.0
            {
                let mapped_t = map_pt(Vec3::new(
                    node.transform.m[0][3],
                    node.transform.m[1][3],
                    node.transform.m[2][3],
                ));
                node.transform.m[0][3] = mapped_t.x;
                node.transform.m[1][3] = mapped_t.y;
                node.transform.m[2][3] = mapped_t.z;
            }
            node.material.stroke_width = (node.material.stroke_width * scale).clamp(0.0, 4.0);
            node.material.bevel_radius = (node.material.bevel_radius * scale).clamp(0.0, 2.0);
            node.material.sdf_feather = (node.material.sdf_feather * scale).clamp(0.0, 2.0);
            if let Some(ref mut txt) = node.text {
                txt.style.size_em = (txt.style.size_em * scale).clamp(0.6, 6.0);
                txt.offset = Vec3::new(
                    txt.offset.x * scale,
                    -txt.offset.y * scale,
                    txt.offset.z * scale,
                );
            }
            if let Some(ref mut geom) = node.geom {
                *geom = match *geom {
                    PrimitiveGeom::Sphere { center, radius } => PrimitiveGeom::Sphere {
                        center: map_pt(center),
                        radius: (radius * scale).max(0.1),
                    },
                    PrimitiveGeom::RoundedBox {
                        center,
                        half_extents,
                        radius,
                    } => {
                        let he = Vec3::new(
                            (half_extents.x * scale).max(0.1),
                            (half_extents.y * scale).max(0.1),
                            (half_extents.z * scale).max(0.05),
                        );
                        PrimitiveGeom::RoundedBox {
                            center: map_pt(center),
                            half_extents: he,
                            radius: (radius * scale).min(he.x.min(he.y).min(he.z)),
                        }
                    }
                    PrimitiveGeom::Capsule { a, b, radius } => PrimitiveGeom::Capsule {
                        a: map_pt(a),
                        b: map_pt(b),
                        radius: (radius * scale).max(0.1),
                    },
                    PrimitiveGeom::Torus {
                        center,
                        normal,
                        major_r,
                        minor_r,
                    } => {
                        let mr = (major_r * scale).max(0.2);
                        let mnr = (minor_r * scale).clamp(0.05, mr * 0.9);
                        PrimitiveGeom::Torus {
                            center: map_pt(center),
                            normal,
                            major_r: mr,
                            minor_r: mnr,
                        }
                    }
                    PrimitiveGeom::ExtrudedRoundedRect {
                        center,
                        half_extents_xy,
                        corner_radius,
                        half_depth_z,
                        bevel_radius,
                    } => {
                        let hx = (half_extents_xy[0] * scale).max(0.1);
                        let hy = (half_extents_xy[1] * scale).max(0.1);
                        let hz = (half_depth_z * scale).max(0.02);
                        let cr = (corner_radius * scale).min(hx.min(hy));
                        PrimitiveGeom::ExtrudedRoundedRect {
                            center: map_pt(center),
                            half_extents_xy: [hx, hy],
                            corner_radius: cr,
                            half_depth_z: hz,
                            bevel_radius: (bevel_radius * scale).min(hz.min(cr)),
                        }
                    }
                    PrimitiveGeom::Superellipse(mut se) => {
                        se.center = map_pt(se.center);
                        se.a = (se.a * scale).max(0.1);
                        se.b = (se.b * scale).max(0.1);
                        PrimitiveGeom::Superellipse(se)
                    }
                    PrimitiveGeom::Superquadric {
                        center,
                        semi_axes,
                        eps1,
                        eps2,
                        leaf_id,
                    } => PrimitiveGeom::Superquadric {
                        center: map_pt(center),
                        semi_axes: Vec3::new(
                            (semi_axes.x * scale).max(0.1),
                            (semi_axes.y * scale).max(0.1),
                            (semi_axes.z * scale).max(0.1),
                        ),
                        eps1,
                        eps2,
                        leaf_id,
                    },
                    PrimitiveGeom::Line(seg) => PrimitiveGeom::Line(Line3 {
                        p0: map_pt(seg.p0),
                        p1: map_pt(seg.p1),
                    }),
                    PrimitiveGeom::QuadBezier(curve) => PrimitiveGeom::QuadBezier(QuadBezier3 {
                        p0: map_pt(curve.p0),
                        p1: map_pt(curve.p1),
                        p2: map_pt(curve.p2),
                    }),
                    PrimitiveGeom::CubicBezier(curve) => {
                        PrimitiveGeom::CubicBezier(CubicBezier3 {
                            p0: map_pt(curve.p0),
                            p1: map_pt(curve.p1),
                            p2: map_pt(curve.p2),
                            p3: map_pt(curve.p3),
                        })
                    }
                    PrimitiveGeom::RationalArc(arc) => {
                        PrimitiveGeom::RationalArc(RationalConicArc3 {
                            p0: map_pt(arc.p0),
                            p1: map_pt(arc.p1),
                            p2: map_pt(arc.p2),
                            w0: arc.w0,
                            w1: arc.w1,
                            w2: arc.w2,
                        })
                    }
                    PrimitiveGeom::ClosedContour2D {
                        seg_offset,
                        seg_len,
                        z_center,
                        half_depth_z,
                        fill_rule_evenodd,
                    } => PrimitiveGeom::ClosedContour2D {
                        seg_offset,
                        seg_len,
                        z_center: (z_center * scale).clamp(-60.0, 60.0),
                        half_depth_z: (half_depth_z * scale).max(0.02),
                        fill_rule_evenodd,
                    },
                    PrimitiveGeom::QuadPanel {
                        corners,
                        corner_radius,
                        thickness,
                    } => PrimitiveGeom::QuadPanel {
                        corners: [
                            map_pt(corners[0]),
                            map_pt(corners[1]),
                            map_pt(corners[2]),
                            map_pt(corners[3]),
                        ],
                        corner_radius: (corner_radius * scale).max(0.0),
                        thickness: (thickness * scale).max(0.02),
                    },
                    PrimitiveGeom::ColorSlice2D {
                        center,
                        half_extents,
                        hue_rad,
                    } => PrimitiveGeom::ColorSlice2D {
                        center: map_pt(center),
                        half_extents: Vec2::new(
                            (half_extents.x * scale).max(0.1),
                            (half_extents.y * scale).max(0.1),
                        ),
                        hue_rad,
                    },
                };
            }
        }
        g
    }
}

/// Complete compiled VectorUX DSL application bundle.
#[derive(Debug, Clone)]
pub struct CompiledDslBundle {
    pub doc: DslDocument,
    pub highlights: Vec<HighlightSpan>,
    pub active_mode: Option<String>,
    pub tokens: BTreeMap<String, DslValue>,
    pub themes: BTreeMap<String, ResolvedTheme>,
    pub screens: BTreeMap<String, CompiledScreen>,
    pub primary_screen_id: Option<String>,
    pub navigations: Vec<NavigationDecl>,
    pub contexts: Vec<ContextDecl>,
    pub journeys: Vec<JourneyDecl>,
    pub diagnostics: Vec<DslDiagnostic>,
    pub conformance: ConformanceTier,
    pub bundle_sha256: [u8; 32],
}

impl CompiledDslBundle {
    #[inline]
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == DslSeverity::Error)
    }

    #[inline]
    pub fn error_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == DslSeverity::Error)
            .count()
    }

    #[inline]
    pub fn warning_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == DslSeverity::Warning)
            .count()
    }

    #[inline]
    pub fn primary_screen(&self) -> Option<&CompiledScreen> {
        self.primary_screen_id
            .as_ref()
            .and_then(|id| self.screens.get(id))
            .or_else(|| self.screens.values().next())
    }
}

/// Compiles `VUX-DSL` source with default token mode (`None`).
pub fn compile_dsl(source: &str) -> CompiledDslBundle {
    compile_dsl_with_mode(source, None)
}

/// Normalizes a relative `.vuxdsl` import path against `base_file` using POSIX `/` separators.
/// Rejects directory traversal escaping the project root, absolute paths, drive prefixes, and control bytes.
pub fn normalize_import_path(base_file: &str, import_path: &str) -> Result<String, DslDiagCode> {
    let raw = import_path.trim();
    if raw.is_empty()
        || raw.len() > 512
        || raw.bytes().any(|b| b < 0x20 || b == 0x7f)
        || raw.starts_with('/')
        || raw.starts_with('\\')
        || raw.contains(':')
    {
        return Err(DslDiagCode::ImportPathTraversal);
    }

    let mut segments: Vec<&str> = Vec::new();
    let norm_base = base_file.replace('\\', "/");
    if let Some((dir, _)) = norm_base.rsplit_once('/') {
        for seg in dir.split('/') {
            if !seg.is_empty() && seg != "." {
                if seg == ".." {
                    if segments.pop().is_none() {
                        return Err(DslDiagCode::ImportPathTraversal);
                    }
                } else {
                    segments.push(seg);
                }
            }
        }
    }

    let norm_imp = raw.replace('\\', "/");
    for seg in norm_imp.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if segments.pop().is_none() {
                    return Err(DslDiagCode::ImportPathTraversal);
                }
            }
            other => segments.push(other),
        }
    }

    if segments.is_empty() {
        return Err(DslDiagCode::ImportPathTraversal);
    }
    Ok(segments.join("/"))
}

/// Compiles a multi-file `.vuxdsl` workspace rooted at `root_path` / `root_src` with deterministic
/// cycle detection (`ImportCycleDetected`), nesting depth cap (`MAX_DSL_IMPORT_DEPTH = 16`), and
/// total file cap (`MAX_DSL_IMPORT_FILES = 64`).
///
/// Dependencies are merged in topological post-order before `root_src` so imported `tokens`,
/// `themes`, `components`, and `screens` are immediately visible to the root module.
pub fn compile_dsl_with_imports<F>(
    root_path: &str,
    root_src: &str,
    mode: Option<&str>,
    mut loader: F,
) -> Result<CompiledDslBundle, DslDiagCode>
where
    F: FnMut(&str) -> Option<String>,
{
    let root_norm = normalize_import_path("", root_path)?;
    let root_parsed = parse_dsl(root_src);

    let mut in_stack: Vec<String> = vec![root_norm.clone()];
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut files_loaded: usize = 1;
    let mut merged = DslDocument::default();
    let mut all_diagnostics: Vec<DslDiagnostic> = Vec::new();

    #[allow(clippy::too_many_arguments)]
    fn visit_imports<F>(
        current_path: &str,
        doc: &DslDocument,
        depth: usize,
        in_stack: &mut Vec<String>,
        visited: &mut BTreeSet<String>,
        files_loaded: &mut usize,
        merged: &mut DslDocument,
        all_diagnostics: &mut Vec<DslDiagnostic>,
        loader: &mut F,
    ) -> Result<(), DslDiagCode>
    where
        F: FnMut(&str) -> Option<String>,
    {
        for imp in &doc.imports {
            let target = normalize_import_path(current_path, &imp.path)?;
            if in_stack.iter().any(|s| s == &target) {
                return Err(DslDiagCode::ImportCycleDetected);
            }
            let next_depth = depth + 1;
            if next_depth > MAX_DSL_IMPORT_DEPTH {
                return Err(DslDiagCode::ImportDepthExceeded);
            }
            if visited.contains(&target) {
                continue;
            }
            if *files_loaded >= MAX_DSL_IMPORT_FILES {
                return Err(DslDiagCode::ImportLimitExceeded);
            }
            let dep_src = loader(&target).ok_or(DslDiagCode::ImportNotFound)?;
            *files_loaded += 1;
            let dep_parsed = parse_dsl(&dep_src);
            in_stack.push(target.clone());
            visit_imports(
                &target,
                &dep_parsed.doc,
                next_depth,
                in_stack,
                visited,
                files_loaded,
                merged,
                all_diagnostics,
                loader,
            )?;
            in_stack.pop();
            visited.insert(target);
            all_diagnostics.extend(dep_parsed.diagnostics);
            merged.tokens.extend(dep_parsed.doc.tokens);
            merged.themes.extend(dep_parsed.doc.themes);
            merged.components.extend(dep_parsed.doc.components);
            merged.screens.extend(dep_parsed.doc.screens);
            merged.navigations.extend(dep_parsed.doc.navigations);
            merged.contexts.extend(dep_parsed.doc.contexts);
            merged.journeys.extend(dep_parsed.doc.journeys);
        }
        Ok(())
    }

    visit_imports(
        &root_norm,
        &root_parsed.doc,
        0,
        &mut in_stack,
        &mut visited,
        &mut files_loaded,
        &mut merged,
        &mut all_diagnostics,
        &mut loader,
    )?;

    merged.imports = root_parsed.doc.imports;
    merged.tokens.extend(root_parsed.doc.tokens);
    merged.themes.extend(root_parsed.doc.themes);
    merged.components.extend(root_parsed.doc.components);
    merged.screens.extend(root_parsed.doc.screens);
    merged.navigations.extend(root_parsed.doc.navigations);
    merged.contexts.extend(root_parsed.doc.contexts);
    merged.journeys.extend(root_parsed.doc.journeys);
    all_diagnostics.extend(root_parsed.diagnostics);

    let combined = ParseOutput {
        doc: merged,
        tokens: root_parsed.tokens,
        highlights: root_parsed.highlights,
        diagnostics: all_diagnostics,
    };
    Ok(compile_parsed_document(combined, mode))
}

/// Compiles `VUX-DSL` source with an optional Figma Variable/Token mode override (e.g. `"dark"`).
pub fn compile_dsl_with_mode(source: &str, mode: Option<&str>) -> CompiledDslBundle {
    let parsed = parse_dsl(source);
    compile_parsed_document(parsed, mode)
}

fn compile_parsed_document(parsed: ParseOutput, mode: Option<&str>) -> CompiledDslBundle {
    let mut diagnostics = parsed.diagnostics;

    // Pass 1: Resolve Tokens & Modes (with 2nd pass so dependent tokens recompute after mode override!)
    let mut env = DslEvalEnv::default();
    for tb in &parsed.doc.tokens {
        for p in &tb.entries {
            if let Ok(v) = evaluate_dsl_expr(&p.value, &env) {
                env.tokens.insert(p.key.clone(), v.clone());
                env.tokens.insert(format!("{}.{}", tb.name, p.key), v);
            }
        }
        if let Some(m_name) = mode {
            let mut overridden = alloc::collections::BTreeSet::new();
            for m in &tb.modes {
                if m.name == m_name {
                    for p in &m.entries {
                        if let Ok(v) = evaluate_dsl_expr(&p.value, &env) {
                            overridden.insert(p.key.clone());
                            env.tokens.insert(p.key.clone(), v.clone());
                            env.tokens.insert(format!("{}.{}", tb.name, p.key), v);
                        }
                    }
                }
            }
            if !overridden.is_empty() {
                for p in &tb.entries {
                    if !overridden.contains(&p.key)
                        && let Ok(v) = evaluate_dsl_expr(&p.value, &env)
                    {
                        env.tokens.insert(p.key.clone(), v.clone());
                        env.tokens.insert(format!("{}.{}", tb.name, p.key), v);
                    }
                }
            }
        }
    }

    // Pass 2: Resolve Themes (extending built-in 18 OKLCH catalog themes!)
    let mut themes: BTreeMap<String, ResolvedTheme> = BTreeMap::new();
    themes.insert(String::from("default"), ResolvedTheme::default());
    for td in &parsed.doc.themes {
        let mut t = if let Some(ref base) = td.extends {
            if let Some(cat) = find_theme(base) {
                ResolvedTheme {
                    bg: cat.bg,
                    surface: cat.surface,
                    primary: cat.primary,
                    accent: cat.accent,
                    text: cat.text,
                    border: cat.border,
                }
            } else if let Some(existing) = themes.get(base) {
                *existing
            } else {
                diagnostics.push(DslDiagnostic::warning(
                    "VUX-SEM-001",
                    td.span,
                    format!("Unknown base theme `{}` in `theme {} extends`.", base, td.name),
                    "Extend one of the 18 built-in themes (e.g., `web-daylight`, `lcars-enterprise`, `fluent-dark`, `ios-glass`) or a previously declared theme.",
                    None,
                ));
                ResolvedTheme::default()
            }
        } else {
            ResolvedTheme::default()
        };
        for p in &td.props {
            if let Ok(val) = evaluate_dsl_expr(&p.value, &env)
                && let Some(col) = val.as_color() {
                    match p.key.as_str() {
                        "bg" | "background" => t.bg = col,
                        "surface" => t.surface = col,
                        "primary" => t.primary = col,
                        "accent" => t.accent = col,
                        "text" | "color" => t.text = col,
                        "border" => t.border = col,
                        _ => {}
                    }
                }
        }
        themes.insert(td.name.clone(), t);
    }

    // Pass 3: Index Components
    let mut components: BTreeMap<String, &ComponentDecl> = BTreeMap::new();
    for c in &parsed.doc.components {
        if components.contains_key(&c.name) {
            diagnostics.push(DslDiagnostic::error(
                "VUX-SEM-002",
                c.span,
                format!("Duplicate component definition `{}`.", c.name),
                "Rename one of the components so every Master Component has a unique name.",
                None,
            ));
        } else {
            components.insert(c.name.clone(), c);
        }
    }

    // Pass 4: Compile Every Screen
    let mut screens: BTreeMap<String, CompiledScreen> = BTreeMap::new();
    let mut primary_screen_id: Option<String> = None;
    for sc in &parsed.doc.screens {
        if primary_screen_id.is_none() {
            primary_screen_id = Some(sc.id.clone());
        }
        let compiled = compile_screen(sc, &env, &themes, &components, &mut diagnostics);
        screens.insert(sc.id.clone(), compiled);
    }

    // Pass 5: Validate Global Navigation references against compiled screens & declared viewports
    for nav in &parsed.doc.navigations {
        let vp_ids: BTreeSet<&str> = nav.viewports.iter().map(|v| v.id.as_str()).collect();
        let vp_vec: Vec<&str> = vp_ids.iter().copied().collect();
        if let Some(ref init) = nav.initial_viewport
            && !vp_ids.contains(init.as_str()) {
                let sug = suggest_closest(init, &vp_vec, 3);
                diagnostics.push(DslDiagnostic::error(
                    "VUX-NAV-001",
                    nav.span,
                    format!("Initial viewport `{}` is not declared in `navigation {}`.", init, nav.id),
                    match sug {
                        Some(s) => format!("Did you mean `{}`? Declare it with `viewport {} {{ ... }}`.", s, init),
                        None => format!("Declare `viewport {} {{ ... }}` inside `navigation {}`.", init, nav.id),
                    },
                    None,
                ));
            }
        for vp in &nav.viewports {
            for p in vp.header_props.iter().chain(vp.props.iter()) {
                if p.key == "screen"
                    && let Ok(DslValue::Text(sc_id)) = evaluate_dsl_expr(&p.value, &env)
                        && !screens.contains_key(&sc_id) && !screens.is_empty() {
                            let sc_names: Vec<&str> = screens.keys().map(String::as_str).collect();
                            let fix = suggest_closest(&sc_id, &sc_names, 3).map(|s| {
                                SuggestedFix::single(
                                    format!("Replace screen `{}` with `{}`", sc_id, s),
                                    p.value.span().byte_start,
                                    p.value.span().byte_end,
                                    s,
                                )
                            });
                            diagnostics.push(DslDiagnostic::error(
                                "VUX-NAV-002",
                                p.value.span(),
                                format!("Viewport `{}` references unknown screen `{}`.", vp.id, sc_id),
                                "Reference a declared `screen <id>` or add a matching `screen` block.",
                                fix,
                            ));
                        }
            }
            for tr in &vp.transitions {
                if tr.target != "back()" && tr.target != "forward()" && !vp_ids.contains(tr.target.as_str()) {
                    let fix = suggest_closest(&tr.target, &vp_vec, 3).map(|s| {
                        SuggestedFix::single(
                            format!("Replace target `{}` with `{}`", tr.target, s),
                            tr.span.byte_start,
                            tr.span.byte_end,
                            format!("on \"{}\" -> {}", tr.trigger, s),
                        )
                    });
                    diagnostics.push(DslDiagnostic::error(
                        "VUX-NAV-003",
                        tr.span,
                        format!("Transition `{}` in viewport `{}` points to unknown viewport `{}`.", tr.trigger, vp.id, tr.target),
                        "Declare the target `viewport` inside this `navigation` block or use `back()` / `forward()`.",
                        fix,
                    ));
                }
            }
        }
    }

    // Pass 6: Compute deterministic FIPS 180-4 SHA-256 over the entire compiled bundle
    let mut hasher = Sha256Hasher::new();
    hasher.update(b"vux-dsl-bundle/1.0");
    for (k, v) in &env.tokens {
        hasher.update(k.as_bytes());
        hasher.update(v.to_display_string().as_bytes());
    }
    for (id, sc) in &screens {
        hasher.update(id.as_bytes());
        hasher.update(&sc.sor_sha256);
    }
    for d in &diagnostics {
        hasher.update(d.code.as_bytes());
        hasher.update(&(d.span.line.to_le_bytes()));
    }
    let bundle_sha256 = hasher.finalize();

    CompiledDslBundle {
        doc: parsed.doc,
        highlights: parsed.highlights,
        active_mode: mode.map(String::from),
        tokens: env.tokens,
        themes,
        screens,
        primary_screen_id,
        navigations: Vec::new(), // populated below from doc clone for convenience
        contexts: Vec::new(),
        journeys: Vec::new(),
        diagnostics,
        conformance: ConformanceTier::Certified,
        bundle_sha256,
    }
    .finalize_views()
}

impl CompiledDslBundle {
    fn finalize_views(mut self) -> Self {
        self.navigations = self.doc.navigations.clone();
        self.contexts = self.doc.contexts.clone();
        self.journeys = self.doc.journeys.clone();
        self
    }
}

// ============================================================================
// Single-Screen Lowering Engine
// ============================================================================

struct ScreenBuilder<'a> {
    screen_id: &'a str,
    components: &'a BTreeMap<String, &'a ComponentDecl>,
    diagnostics: &'a mut Vec<DslDiagnostic>,
    theme: ResolvedTheme,
    viewport_w: f64,
    viewport_h: f64,
    next_id: u32,
    used_dom_ids: BTreeSet<String>,
    nodes: Vec<ScreenNode>,
    entities: Vec<EntityBlueprint>,
    contour_segs: Vec<ContourSeg2D>,
    keyframes: Vec<KeyframeTrack>,
    states_map: BTreeMap<String, (u8, Vec<NodeStateOverride>)>,
    component_stack: Vec<String>,
    component_body_depth: usize,
    salt_depth: usize,
    pending_param_provide_count: usize,
}

fn compile_screen(
    sc: &ScreenDecl,
    env: &DslEvalEnv,
    themes: &BTreeMap<String, ResolvedTheme>,
    components: &BTreeMap<String, &ComponentDecl>,
    diagnostics: &mut Vec<DslDiagnostic>,
) -> CompiledScreen {
    let mut title = sc.id.clone();
    let mut vp_w = 1280u32;
    let mut vp_h = 720u32;
    let mut target = RuntimeTarget::AppUi;
    let mut theme_name = String::from("default");
    let mut theme = themes.get("default").copied().unwrap_or_default();
    let mut z_near = 0.1_f64;
    let mut z_far = 500.0_f64;
    let mut fov_deg = 42.0_f64;

    for p in sc.header_props.iter().chain(sc.props.iter()) {
        check_token_refs(&p.value, env, diagnostics);
        let val = evaluate_dsl_expr(&p.value, env).unwrap_or(DslValue::Null);
        match p.key.as_str() {
            "title" => {
                if let Some(s) = val.as_str() {
                    title = String::from(s);
                }
            }
            "viewport" => {
                if let DslValue::Vec2([w, h]) = val {
                    vp_w = (w.clamp(16.0, 7680.0)) as u32;
                    vp_h = (h.clamp(16.0, 4320.0)) as u32;
                }
            }
            "target" => {
                if let Some(s) = val.as_str() {
                    if let Some(rt) = RuntimeTarget::from_name(s) {
                        target = rt;
                    } else {
                        let valid = [
                            "app_ui",
                            "gaming_hud",
                            "cinematic",
                            "physical_oled",
                            "physical_braille",
                            "physical_plotter",
                        ];
                        let fix = suggest_closest(s, &valid, 4).map(|best| {
                            SuggestedFix::single(
                                format!("Replace target `{}` with `{}`", s, best),
                                p.value.span().byte_start,
                                p.value.span().byte_end,
                                best,
                            )
                        });
                        diagnostics.push(DslDiagnostic::error(
                            "VUX-SEM-003",
                            p.value.span(),
                            format!("Unknown runtime target `{}`.", s),
                            "Valid targets: `app_ui`, `gaming_hud`, `cinematic`, `physical_oled`, `physical_braille`, `physical_plotter`.",
                            fix,
                        ));
                    }
                }
            }
            "theme" => {
                if let Some(s) = val.as_str() {
                    theme_name = String::from(s);
                    if let Some(t) = themes.get(s) {
                        theme = *t;
                    } else if let Some(cat) = find_theme(s) {
                        theme = ResolvedTheme {
                            bg: cat.bg,
                            surface: cat.surface,
                            primary: cat.primary,
                            accent: cat.accent,
                            text: cat.text,
                            border: cat.border,
                        };
                    } else {
                        diagnostics.push(DslDiagnostic::warning(
                            "VUX-SEM-004",
                            p.value.span(),
                            format!("Theme `{}` not found; falling back to default palette.", s),
                            "Declare `theme <name> { ... }` or pick a built-in theme like `web-daylight`, `lcars-enterprise`, or `fluent-dark`.",
                            None,
                        ));
                    }
                }
            }
            "bg" | "background" => {
                if let Some(c) = val.as_color() {
                    theme.bg = c;
                }
            }
            "z_near" => {
                if let Some(n) = val.as_f64() {
                    if n <= 0.0 {
                        diagnostics.push(DslDiagnostic::error(
                            "VUX-EQ-001",
                            p.value.span(),
                            format!("Camera `z_near` must be strictly > 0.0 (got {}).", n),
                            "Theorem 1.1 requires `z_near > 0` for positive homogeneous projection weights.",
                            Some(SuggestedFix::single(
                                "Set `z_near` to `0.1`",
                                p.value.span().byte_start,
                                p.value.span().byte_end,
                                "0.1",
                            )),
                        ));
                    } else {
                        z_near = n;
                    }
                }
            }
            "z_far" => {
                if let Some(n) = val.as_f64()
                    && n > z_near {
                        z_far = n;
                    }
            }
            "fov" => {
                if let Some(n) = val.as_f64() {
                    fov_deg = n.clamp(5.0, 150.0);
                }
            }
            _ => {}
        }
    }

    let mut screen_provides = BTreeMap::new();
    for pr in &sc.provides {
        if let Ok(v) = evaluate_dsl_expr(&pr.value, env) {
            screen_provides.insert(pr.key.clone(), v);
        }
    }

    let mut b = ScreenBuilder {
        screen_id: &sc.id,
        components,
        diagnostics,
        theme,
        viewport_w: vp_w as f64,
        viewport_h: vp_h as f64,
        next_id: 1,
        used_dom_ids: BTreeSet::new(),
        nodes: Vec::new(),
        entities: Vec::new(),
        contour_segs: Vec::new(),
        keyframes: Vec::new(),
        states_map: BTreeMap::new(),
        component_stack: Vec::new(),
        component_body_depth: 0,
        salt_depth: 0,
        pending_param_provide_count: 0,
    };

    // Lower top-level children in vertical auto-flow unless explicit coordinates are supplied
    let mut cursor_y = 24.0;
    for child in &sc.children {
        let (_, child_h) = b.lower_node(child, None, 24.0, cursor_y, b.viewport_w - 48.0, None, 0.0, theme.bg, env);
        cursor_y += child_h + 16.0;
    }

    // Build screen-level state definitions
    let mut state_defs = Vec::new();
    for (idx, sb) in sc.states.iter().enumerate() {
        state_defs.push(ScreenStateDef {
            id: (idx as u8).min(254),
            name: sb.name.clone(),
            overrides: Vec::new(),
        });
    }
    for (name, (sid, ovs)) in b.states_map {
        if let Some(existing) = state_defs.iter_mut().find(|s| s.name == name) {
            existing.overrides.extend(ovs);
        } else {
            state_defs.push(ScreenStateDef {
                id: sid,
                name,
                overrides: ovs,
            });
        }
    }
    // Guarantee deterministic state IDs 0..N
    for (i, st) in state_defs.iter_mut().enumerate() {
        st.id = i as u8;
    }

    let camera = Camera3D {
        eye: Vec3::new(0.0, 0.0, 36.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: fov_deg * (PI / 180.0),
        z_near,
        z_far,
        zoom: 1.0,
        orthographic: matches!(target, RuntimeTarget::AppUi | RuntimeTarget::PhysicalOled | RuntimeTarget::PhysicalBraille | RuntimeTarget::PhysicalPlotter),
    };

    let mut graph = VuxScreenGraph {
        schema_version: SCREEN_SOR_SCHEMA_VERSION,
        id: sc.id.clone(),
        title: title.clone(),
        mode_hint: BuilderMode::Engineer,
        camera,
        background: theme.bg,
        design_viewport: Viewport {
            width: vp_w,
            height: vp_h,
            dpi_scale: 1.0,
            bit_depth: 8,
        },
        nodes: b.nodes,
        gradient_stops: Vec::new(),
        contour_segs: b.contour_segs,
        snap_blocks: Vec::new(),
        state_machine: StateMachineSpec {
            initial_state: 0,
            states: state_defs,
            transitions: Vec::new(),
            vars: Vec::new(),
        },
        keyframes: b.keyframes,
        conformance_tier: ConformanceTier::Certified,
        bsp_occlusion_bound: None,
    };
    graph.assign_default_fractional_orders();

    if let Err(err) = graph.validate() {
        b.diagnostics.push(DslDiagnostic::error(
            "VUX-EQ-010",
            sc.span,
            format!("Compiled screen `{}` failed VuxScreenGraph validation: {:?}.", sc.id, err),
            "Ensure all coordinates, radii, colors, and camera parameters are finite and satisfy VectorUX invariants.",
            None,
        ));
    }

    let sor_sha256 = graph.sha256().unwrap_or([0u8; 32]);

    CompiledScreen {
        id: sc.id.clone(),
        title,
        default_target: target,
        theme_name,
        theme,
        graph,
        entities: b.entities,
        screen_provides,
        screen_events: sc.events.clone(),
        screen_context_menu: sc.context_menu.clone(),
        sor_sha256,
    }
}

impl<'a> ScreenBuilder<'a> {
    fn alloc_node_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    fn reserve_dom_id(&mut self, requested: Option<&str>, kind: &str, span: Span) -> String {
        if let Some(req) = requested {
            if !self.used_dom_ids.insert(String::from(req)) {
                let unique = format!("{}_{}", req, self.next_id);
                self.diagnostics.push(DslDiagnostic::error(
                    "VUX-SEM-005",
                    span,
                    format!("Duplicate entity ID `#{}` in screen.", req),
                    format!("Every `#id` inside a screen must be unique; rename one occurrence to `#{}`.", unique),
                    None,
                ));
                self.used_dom_ids.insert(unique.clone());
                return unique;
            }
            String::from(req)
        } else {
            let auto = format!("{}_{}", kind, self.next_id);
            self.used_dom_ids.insert(auto.clone());
            auto
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_node(
        &mut self,
        node: &NodeDecl,
        parent_id: Option<u32>,
        flow_x: f64,
        flow_y: f64,
        avail_w: f64,
        avail_h: Option<f64>,
        depth_z: f64,
        parent_bg: OklchColor,
        local_env: &DslEvalEnv,
    ) -> (f64, f64) {
        let param_provide_count = core::mem::take(&mut self.pending_param_provide_count);
        // 1. User-defined Component Instantiation (with variants + slot + cycle guard)
        if let Some(comp) = self.components.get(&node.kind).copied() {
            if self.component_stack.contains(&comp.name) || self.component_stack.len() >= MAX_COMPONENT_DEPTH {
                self.diagnostics.push(DslDiagnostic::error(
                    "VUX-SEM-006",
                    node.kind_span,
                    format!("Cyclic or over-deep component expansion `{}`.", comp.name),
                    "Break circular component references so the UI equation graph remains a finite DAG.",
                    None,
                ));
                return (0.0, 0.0);
            }
            let mut comp_env = local_env.clone();
            let mut param_exprs: BTreeMap<String, Expr> = BTreeMap::new();
            for (idx, param) in comp.params.iter().enumerate() {
                let mut src_expr = param.default.clone();
                let mut bound = param
                    .default
                    .as_ref()
                    .and_then(|d| evaluate_dsl_expr(d, local_env).ok())
                    .unwrap_or(DslValue::Null);
                if let Some(arg) = node.call_args.get(idx) {
                    src_expr = Some(arg.clone());
                    if let Ok(v) = evaluate_dsl_expr(arg, local_env) {
                        bound = v;
                    }
                }
                for p in &node.props {
                    if p.key == param.name {
                        src_expr = Some(p.value.clone());
                        if let Ok(v) = evaluate_dsl_expr(&p.value, local_env) {
                            bound = v;
                        }
                    }
                }
                if let Some(ex) = src_expr {
                    param_exprs.insert(param.name.clone(), ex);
                }
                comp_env.vars.insert(param.name.clone(), bound);
            }
            // Also bind `variant` selector prop if supplied on the component instance
            for p in &node.props {
                if p.key == "variant" {
                    param_exprs.insert(String::from("variant"), p.value.clone());
                    if let Ok(v) = evaluate_dsl_expr(&p.value, local_env) {
                        comp_env.vars.insert(String::from("variant"), v);
                    }
                }
            }
            // Synthesize wrapper group node combining component props, active variants, and instance overrides
            let mut merged_props = comp.props.clone();
            for var in &comp.variants {
                if let Some(cur_val) = comp_env.vars.get(&var.prop)
                    && let Ok(target_val) = evaluate_dsl_expr(&var.value, &comp_env)
                        && *cur_val == target_val {
                            merged_props.extend(var.props.clone());
                        }
            }
            for p in &node.props {
                let is_param = p.key == "variant" || comp.params.iter().any(|cp| cp.name == p.key);
                if !is_param {
                    merged_props.push(p.clone());
                }
            }
            let merged_children = substitute_slots(&comp.children, &node.children, 0);
            let mut merged_events = comp.events.clone();
            merged_events.extend(node.events.clone());
            let mut merged_cm = comp.context_menu.clone();
            merged_cm.extend(node.context_menu.clone());
            let mut merged_prov = Vec::new();
            // Persist resolved component parameter bindings into the wrapper Group's `provides`
            // while preserving reactive `$var`/`"{$var}"` expressions so parent state updates flow live!
            for param in &comp.params {
                if let Some(bound) = comp_env.vars.get(&param.name) {
                    let prov_expr = match param_exprs.get(&param.name) {
                        Some(ex) if expr_is_reactive(ex) => ex.clone(),
                        _ => Expr::Literal(bound.clone(), node.span),
                    };
                    merged_prov.push(PropAssign {
                        key: param.name.clone(),
                        key_span: param.span,
                        value: prov_expr,
                        span: node.span,
                    });
                }
            }
            if let Some(var_v) = comp_env.vars.get("variant") {
                let prov_expr = match param_exprs.get("variant") {
                    Some(ex) if expr_is_reactive(ex) => ex.clone(),
                    _ => Expr::Literal(var_v.clone(), node.span),
                };
                merged_prov.push(PropAssign {
                    key: String::from("variant"),
                    key_span: node.kind_span,
                    value: prov_expr,
                    span: node.span,
                });
            }
            let param_provide_len = merged_prov.len();
            // Partition `node.provides` across overridden `comp.provides` slots using exact
            // dependency-driven slot pulling: each override defaults to its own `comp.provides`
            // slot (or trailing `comp_len`), and an earlier `node.provides[j]` is pulled forward
            // ONLY when a later `node.provides[k]` transitively references `$key` or redefines
            // the same key — preventing independent later-slot overrides from hoisting ahead of
            // intermediate `comp.provides`!
            let overridden_keys: BTreeSet<&str> = node
                .provides
                .iter()
                .map(|np| np.key.as_str())
                .filter(|k| comp.provides.iter().any(|cp| cp.key.as_str() == *k))
                .collect();
            let comp_len = comp.provides.len();
            let mut emit_slots: Vec<usize> = node
                .provides
                .iter()
                .map(|np| {
                    comp.provides
                        .iter()
                        .position(|cp| cp.key == np.key)
                        .unwrap_or(comp_len)
                })
                .collect();
            let np_deps: Vec<BTreeSet<String>> = node
                .provides
                .iter()
                .map(|np| {
                    let mut set = BTreeSet::new();
                    expr_collect_vars(&np.value, &mut set);
                    set
                })
                .collect();
            let init_slots = emit_slots.clone();
            // Compute per-entry minimum valid slot (`min_slot[j]`):
            // 1) Never hoist ahead of any non-overridden `comp.provides[ci]` read directly or transitively.
            // 2) Never hoist a downstream component slot override (or any caller provide reading it)
            //    ahead of an upstream overridden component slot it reads without a prior caller shadow.
            let mut min_slot: Vec<usize> = vec![0; node.provides.len()];
            for j in 0..node.provides.len() {
                let mut floor = 0usize;
                for (ci, cp) in comp.provides.iter().enumerate() {
                    if !overridden_keys.contains(cp.key.as_str())
                        && np_deps[j].contains(cp.key.as_str())
                    {
                        floor = floor.max(ci + 1);
                    }
                }
                if init_slots[j] < comp_len {
                    for (ci, cp) in comp.provides[..init_slots[j]].iter().enumerate() {
                        if overridden_keys.contains(cp.key.as_str())
                            && np_deps[j].contains(cp.key.as_str())
                            && !node.provides[..j].iter().any(|p| p.key == cp.key)
                        {
                            floor = floor.max(ci + 1);
                        }
                    }
                }
                for (i, &ms) in min_slot.iter().enumerate().take(j) {
                    if node.provides[i].key == node.provides[j].key
                        || np_deps[j].contains(node.provides[i].key.as_str())
                    {
                        floor = floor.max(ms);
                    }
                }
                min_slot[j] = floor;
                emit_slots[j] = emit_slots[j].max(floor);
            }
            for j in (0..node.provides.len()).rev() {
                let jk = node.provides[j].key.as_str();
                for k in (j + 1)..node.provides.len() {
                    let kk = node.provides[k].key.as_str();
                    let is_waw_or_raw = kk == jk || np_deps[k].contains(jk);
                    let is_valid_war = np_deps[j].contains(kk)
                        && !(init_slots[j] < comp_len
                            && init_slots[k] < init_slots[j]
                            && !node.provides[..j].iter().any(|p| p.key == kk))
                        && emit_slots[k] >= min_slot[j];
                    if is_waw_or_raw || is_valid_war {
                        emit_slots[j] = emit_slots[j].min(emit_slots[k]);
                    }
                }
            }
            for (ci, cp) in comp.provides.iter().enumerate() {
                for (j, np) in node.provides.iter().enumerate() {
                    if emit_slots[j] == ci {
                        merged_prov.push(np.clone());
                    }
                }
                if !overridden_keys.contains(cp.key.as_str()) {
                    merged_prov.push(cp.clone());
                }
            }
            for (j, np) in node.provides.iter().enumerate() {
                if emit_slots[j] == comp_len {
                    merged_prov.push(np.clone());
                }
            }

            let expanded = NodeDecl {
                kind: String::from("frame"),
                kind_span: node.kind_span,
                id: node.id.clone(),
                classes: {
                    let mut cls = node.classes.clone();
                    cls.push(comp.name.clone());
                    cls
                },
                label: node.label.clone(),
                label_span: node.label_span,
                call_args: Vec::new(),
                props: merged_props,
                children: merged_children,
                events: merged_events,
                context_menu: merged_cm,
                provides: merged_prov,
                states: node.states.clone(),
                animations: node.animations.clone(),
                salt_rows: Vec::new(),
                body_open_span: node.body_open_span,
                body_close_span: node.body_close_span,
                span: node.span,
            };
            self.component_stack.push(comp.name.clone());
            self.pending_param_provide_count = param_provide_len;
            let res = self.lower_node(
                &expanded, parent_id, flow_x, flow_y, avail_w, avail_h, depth_z, parent_bg, &comp_env,
            );
            self.pending_param_provide_count = 0;
            self.component_stack.pop();
            return res;
        }

        // 2. 14-Spec Catalog Instancing (`atomic`, `artifact`, `template`)
        if matches!(node.kind.as_str(), "atomic" | "artifact" | "template") {
            let spec_id = node
                .label
                .clone()
                .or_else(|| {
                    node.call_args.first().and_then(|e| {
                        evaluate_dsl_expr(e, local_env)
                            .ok()
                            .and_then(|v| v.as_str().map(String::from))
                    })
                })
                .unwrap_or_default();
            return self.lower_catalog_item(
                node, &spec_id, parent_id, flow_x, flow_y, depth_z, local_env,
            );
        }

        // 3. PlantUML Salt Wireframe Shorthand Desugaring (`salt { [OK] | [Cancel] }`)
        if node.kind == "salt" {
            return self.lower_salt_grid(
                node, parent_id, flow_x, flow_y, avail_w, depth_z, parent_bg, local_env,
            );
        }

        // 4. Validate construct kind (typo suggestion!)
        if !is_builtin_construct(&node.kind) {
            let sug = suggest_closest(&node.kind, CONSTRUCT_KEYWORDS, 3);
            let fix = sug.map(|s| {
                SuggestedFix::single(
                    format!("Replace `{}` with `{}`", node.kind, s),
                    node.kind_span.byte_start,
                    node.kind_span.byte_end,
                    s,
                )
            });
            self.diagnostics.push(DslDiagnostic::error(
                "VUX-SEM-007",
                node.kind_span,
                format!("Unknown construct `{}`.", node.kind),
                match sug {
                    Some(s) => format!("Did you mean `{}`? Or define `component {}() {{ ... }}`.", s, node.kind),
                    None => String::from("Use a built-in construct (`panel`, `row`, `col`, `button`, `input`, `rect`, `sphere`, `torus`, `text`, `salt`) or declare a `component`."),
                },
                fix,
            ));
        }

        // 5. Evaluate properties & check typos / unknown tokens
        let mut prop_vals: BTreeMap<String, (DslValue, Span)> = BTreeMap::new();
        for p in &node.props {
            check_token_refs(&p.value, local_env, self.diagnostics);
            if !KNOWN_NODE_PROPS.contains(&p.key.as_str()) {
                let sug = suggest_closest(&p.key, KNOWN_NODE_PROPS, 2);
                let fix = sug.map(|s| {
                    SuggestedFix::single(
                        format!("Rename property `{}` to `{}`", p.key, s),
                        p.key_span.byte_start,
                        p.key_span.byte_end,
                        s,
                    )
                });
                self.diagnostics.push(DslDiagnostic::warning(
                    "VUX-SEM-008",
                    p.key_span,
                    format!("Unknown property `{}` on `{}`.", p.key, node.kind),
                    match sug {
                        Some(s) => format!("Did you mean `{}`?", s),
                        None => String::from("Check parameter docs (Ctrl+Space) for valid properties on this construct."),
                    },
                    fix,
                ));
            }
            if let Ok(v) = evaluate_dsl_expr(&p.value, local_env) {
                prop_vals.insert(p.key.clone(), (v, p.value.span()));
            }
        }
        let mut evaluated_call_args: Vec<DslValue> = Vec::new();
        for ca in &node.call_args {
            if let Ok(v) = evaluate_dsl_expr(ca, local_env) {
                evaluated_call_args.push(v);
            }
        }
        if matches!(node.kind.as_str(), "splat_view" | "data_splat")
            && !prop_vals.contains_key("source")
            && let Some(first) = evaluated_call_args.first()
        {
            prop_vals.insert(String::from("source"), (first.clone(), node.span));
        }

        let is_container = matches!(
            node.kind.as_str(),
            "frame"
                | "group"
                | "row"
                | "col"
                | "grid"
                | "hpanels"
                | "panel"
                | "stack"
                | "scroll"
                | "dialog"
                | "popover"
                | "modal"
                | "nav"
                | "header"
                | "footer"
                | "main"
                | "section"
                | "aside"
                | "form"
                | "table"
                | "card"
                | "tabs"
                | "breadcrumb"
                | "menu"
                | "splat_view"
                | "data_splat"
        );
        let scope_level = if is_container || !node.children.is_empty() {
            ScopeLevel::Group
        } else {
            ScopeLevel::Element
        };

        // Default sizes by construct kind (honoring cross-axis fill when container passes `avail_h`)
        let (def_w, mut def_h, def_depth) = default_dimensions(&node.kind, avail_w);
        if let Some(ah) = avail_h
            && matches!(
                node.kind.as_str(),
                "col" | "panel" | "frame" | "section" | "main" | "form" | "card"
            )
        {
            def_h = ah.max(16.0);
        }
        let explicit_x = prop_vals.get("x").and_then(|(v, _)| v.as_f64());
        let explicit_y = prop_vals.get("y").and_then(|(v, _)| v.as_f64());
        let mut x = explicit_x.unwrap_or(flow_x);
        let mut y = explicit_y.unwrap_or(flow_y);
        let z = prop_vals
            .get("z")
            .and_then(|(v, _)| v.as_f64())
            .unwrap_or(depth_z);
        let w = prop_vals
            .get("w")
            .or_else(|| prop_vals.get("width"))
            .and_then(|(v, _)| v.as_f64())
            .unwrap_or(def_w)
            .max(1.0);
        let h = prop_vals
            .get("h")
            .or_else(|| prop_vals.get("height"))
            .and_then(|(v, _)| v.as_f64())
            .unwrap_or(def_h)
            .max(1.0);
        let depth = prop_vals
            .get("depth")
            .and_then(|(v, _)| v.as_f64())
            .unwrap_or(def_depth)
            .max(0.02);
        let pad = prop_vals
            .get("pad")
            .or_else(|| prop_vals.get("padding"))
            .and_then(|(v, _)| v.as_f64())
            .unwrap_or(if is_container { 12.0 } else { 8.0 })
            .max(0.0);
        let gap = prop_vals
            .get("gap")
            .and_then(|(v, _)| v.as_f64())
            .unwrap_or(10.0)
            .max(0.0);

        // Canva Anchor & Snap resolution
        if let Some((DslValue::Text(anc), _)) = prop_vals.get("anchor") {
            match anc.as_str() {
                "center" => {
                    x = (self.viewport_w - w) * 0.5;
                    y = (self.viewport_h - h) * 0.5;
                }
                "top_right" => {
                    x = (self.viewport_w - w - 24.0).max(0.0);
                    y = 24.0;
                }
                "bottom_left" => {
                    x = 24.0;
                    y = (self.viewport_h - h - 24.0).max(0.0);
                }
                "bottom_right" => {
                    x = (self.viewport_w - w - 24.0).max(0.0);
                    y = (self.viewport_h - h - 24.0).max(0.0);
                }
                "top_center" => {
                    x = (self.viewport_w - w) * 0.5;
                    y = 24.0;
                }
                _ => {}
            }
        }
        if let Some((DslValue::Number(snap_g), _)) = prop_vals.get("snap")
            && *snap_g > 0.0 {
                x = vux_math::round_ties_even_f64(x / snap_g) * snap_g;
                y = vux_math::round_ties_even_f64(y / snap_g) * snap_g;
            }

        // Corner radius check with actionable auto-clamp SuggestedFix!
        let max_r = (w.min(h) * 0.5).max(0.0);
        let mut radius = prop_vals
            .get("radius")
            .or_else(|| prop_vals.get("corner_radius"))
            .and_then(|(v, _)| v.as_f64())
            .unwrap_or(default_radius(&node.kind, max_r));
        if radius > max_r + 1.0e-6 {
            if let Some((_, r_span)) = prop_vals.get("radius").or_else(|| prop_vals.get("corner_radius")) {
                self.diagnostics.push(DslDiagnostic::warning(
                    "VUX-EQ-002",
                    *r_span,
                    format!("`radius` ({:.1}) exceeds half minimum extent ({:.1}); clamped to preserve exact SDF validity.", radius, max_r),
                    "Keep `radius <= min(w, h) / 2` so `ExtrudedRoundedRect` maintains exact 1-Lipschitz SDF boundaries.",
                    Some(SuggestedFix::single(
                        format!("Clamp `radius` to `{:.1}`", max_r),
                        r_span.byte_start,
                        r_span.byte_end,
                        format!("{:.1}", max_r),
                    )),
                ));
            }
            radius = max_r;
        }
        radius = radius.max(0.0);

        // Colors & WCAG 2.1 contrast validation with auto-fix OKLCH luminance suggestion
        let mut fill_col = prop_vals
            .get("fill")
            .or_else(|| prop_vals.get("bg"))
            .and_then(|(v, _)| v.as_color())
            .unwrap_or_else(|| default_fill(&node.kind, self.theme));
        if let Some((DslValue::Number(op), _)) = prop_vals.get("opacity") {
            fill_col.a = op.clamp(0.0, 1.0);
        }
        let stroke_col = prop_vals
            .get("stroke")
            .and_then(|(v, _)| v.as_color())
            .unwrap_or(self.theme.border);
        let stroke_width = prop_vals
            .get("stroke_width")
            .and_then(|(v, _)| v.as_f64())
            .unwrap_or(if node.kind == "text" { 0.0 } else { 1.0 })
            .max(0.0);

        let text_content = prop_vals
            .get("text")
            .or_else(|| prop_vals.get("label"))
            .or_else(|| prop_vals.get("placeholder"))
            .and_then(|(v, _)| v.as_str().map(String::from))
            .or_else(|| {
                node.label.as_ref().map(|lbl| {
                    if lbl.contains("{$") {
                        crate::ast::interpolate_dsl_template(lbl, local_env)
                    } else {
                        lbl.clone()
                    }
                })
            });

        let text_col = prop_vals
            .get("text_color")
            .or_else(|| prop_vals.get("color"))
            .and_then(|(v, _)| v.as_color())
            .unwrap_or_else(|| {
                // Pick high-contrast foreground automatically against fill_col
                if fill_col.a < 0.2 {
                    self.theme.text
                } else if fill_col.l >= 0.56 {
                    OklchColor::new(0.12, 0.015, fill_col.h, 1.0)
                } else {
                    OklchColor::new(0.97, 0.01, fill_col.h, 1.0)
                }
            });

        let effective_bg = if fill_col.a >= 0.5 { fill_col } else { parent_bg };
        let min_wcag_contrast = if text_content.is_some() {
            let ratio = wcag_contrast_ratio(text_col, effective_bg).unwrap_or(1.0);
            if ratio < 4.5 {
                let light_cand = OklchColor::new(0.99, 0.005, text_col.h, 1.0);
                let dark_cand = OklchColor::new(0.05, 0.005, text_col.h, 1.0);
                let r_light = wcag_contrast_ratio(light_cand, effective_bg).unwrap_or(1.0);
                let r_dark = wcag_contrast_ratio(dark_cand, effective_bg).unwrap_or(1.0);
                let target_l = if r_light >= r_dark { 0.99 } else { 0.05 };
                let fix_span = prop_vals
                    .get("text_color")
                    .or_else(|| prop_vals.get("color"))
                    .map(|(_, s)| *s);
                let fix = fix_span.map(|sp| {
                    SuggestedFix::single(
                        format!("Adjust text color lightness to {:.2} for WCAG AA >= 4.5:1", target_l),
                        sp.byte_start,
                        sp.byte_end,
                        format!("oklch({:.2}, 0.005, {:.2}, 1.0)", target_l, text_col.h),
                    )
                });
                self.diagnostics.push(DslDiagnostic::warning(
                    "VUX-A11Y-001",
                    fix_span.unwrap_or(node.kind_span),
                    format!(
                        "Low WCAG contrast ({:.2}:1 < 4.5:1) on `{}`.",
                        ratio,
                        node.id.as_deref().unwrap_or(&node.kind)
                    ),
                    "Increase lightness separation between `text_color` and `fill` in OKLCH to satisfy WCAG 2.1 AA (>= 4.5:1).",
                    fix,
                ));
            }
            Some(ratio)
        } else {
            None
        };

        let node_id = self.alloc_node_id();
        let dom_id = self.reserve_dom_id(node.id.as_deref(), &node.kind, node.kind_span);

        // Compute children layout FIRST if container has children so `hug` heights/widths can adapt!
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let geom = self.build_primitive_geom(&node.kind, cx, cy, z, w, h, depth, radius, &prop_vals);
        let bevel = prop_vals
            .get("bevel")
            .and_then(|(v, _)| v.as_f64())
            .unwrap_or(0.0)
            .clamp(0.0, (depth * 0.5).min(radius));

        let material = MaterialStyle {
            fill: PaintStyle::Solid(fill_col),
            stroke: PaintStyle::Solid(stroke_col),
            stroke_width,
            bevel_radius: bevel,
            sdf_feather: prop_vals
                .get("feather")
                .and_then(|(v, _)| v.as_f64())
                .unwrap_or(0.0)
                .max(0.0),
            clip_id: None,
            mask_id: None,
            opaque: prop_vals
                .get("opaque")
                .map(|(v, _)| v.as_bool())
                .unwrap_or(fill_col.a >= 0.999),
            zero_thickness_cull: false,
        };

        let font_size = prop_vals
            .get("font_size")
            .and_then(|(v, _)| v.as_f64())
            .unwrap_or(if node.kind == "header" { 18.0 } else { 13.0 })
            .clamp(4.0, 256.0);
        let text = text_content.map(|content| ScreenTextSpec {
            content,
            style: FontStyle {
                mode: FontMode::Mode2MultiMasterClosed,
                direction: TextDirection::Ltr,
                size_em: font_size,
                weight: prop_vals
                    .get("weight")
                    .and_then(|(v, _)| v.as_f64())
                    .map(|wv| wv.clamp(100.0, 900.0) as u16)
                    .unwrap_or(400),
                slant_rad: 0.0,
                extrude_depth: 0.0,
                tracking: prop_vals
                    .get("tracking")
                    .and_then(|(v, _)| v.as_f64())
                    .unwrap_or(0.0),
            },
            color: text_col,
            offset: Vec3::new(0.0, 0.0, depth * 0.5 + 0.05),
        });

        let spring = prop_vals.get("spring").and_then(|(v, _)| match v {
            DslValue::Text(s) => parse_spring_spec(s),
            DslValue::Vec2([omega0, zeta]) if *omega0 > 0.0 && *zeta >= 0.0 => {
                Some(SpringBinding {
                    preset: SpringPreset::Snappy,
                    params: SpringParams {
                        omega0: *omega0,
                        zeta: *zeta,
                        eps_pos: 1.0e-4,
                        eps_vel: 1.0e-4,
                    },
                    initial: SpringState::new(Vec3::ZERO, Vec3::ZERO),
                })
            }
            _ => None,
        });

        let field = prop_vals.get("field").and_then(|(v, _)| match v {
            DslValue::Text(s) if s == "vortex" => Some(VectorFieldSpec::LambOseenVortex {
                center: Vec3::new(cx, cy, z),
                axis: Vec3::Z,
                circulation: 2.0,
                core_r0: 4.0,
            }),
            DslValue::Text(s) if s == "gravity" => Some(VectorFieldSpec::PlummerGravity {
                center: Vec3::new(cx, cy, z),
                strength: 4.0,
                softening_r0: 2.0,
            }),
            DslValue::Text(s) if s == "cursor" => Some(VectorFieldSpec::WendlandCursor {
                center: Vec3::new(cx, cy, z),
                radius: 24.0,
                strength: 3.0,
            }),
            _ => None,
        });

        let role = prop_vals
            .get("role")
            .and_then(|(v, _)| v.as_str().map(String::from))
            .unwrap_or_else(|| default_aria_role(&node.kind));
        let aria_label = prop_vals
            .get("aria_label")
            .and_then(|(v, _)| v.as_str().map(String::from))
            .or_else(|| text.as_ref().map(|t| t.content.clone()))
            .unwrap_or_else(|| dom_id.clone());
        let focusable = prop_vals
            .get("focusable")
            .map(|(v, _)| v.as_bool())
            .unwrap_or_else(|| default_focusable(&node.kind));
        let tab_index = prop_vals
            .get("tab_index")
            .and_then(|(v, _)| v.as_f64())
            .map(|n| n as i32);

        let layout = match node.kind.as_str() {
            "row" | "hpanels" => LayoutRule::StackRow {
                x,
                y,
                gap,
                align_y: 0.0,
                depth_z: z,
            },
            "col" => LayoutRule::StackCol {
                x,
                y,
                gap,
                align_x: 0.0,
                depth_z: z,
            },
            _ => LayoutRule::Fixed {
                x,
                y,
                w,
                h,
                depth_z: z,
            },
        };

        let mut transform = Transform3D::IDENTITY;
        if let Some((DslValue::Number(sc), _)) = prop_vals.get("scale") {
            let s = sc.clamp(0.01, 100.0);
            if let Ok(m) = Transform3D::scaling(Vec3::new(s, s, s)) {
                transform = m;
            }
        }

        let smin_k = prop_vals
            .get("smin")
            .and_then(|(v, _)| v.as_f64())
            .filter(|k| *k > 0.0);

        let visible = prop_vals
            .get("visible")
            .map(|(v, _)| v.as_bool())
            .unwrap_or(true);
        let enabled = prop_vals
            .get("disabled")
            .map(|(v, _)| !v.as_bool())
            .or_else(|| prop_vals.get("enabled").map(|(v, _)| v.as_bool()))
            .unwrap_or(true);

        let mut attrs: BTreeMap<String, DslValue> = BTreeMap::new();
        for (k, (v, _)) in &prop_vals {
            attrs.insert(k.clone(), v.clone());
        }
        if !evaluated_call_args.is_empty() {
            attrs.insert(String::from("call_args"), DslValue::List(evaluated_call_args));
        }
        if let Some((v, _)) = prop_vals.get("camera_near")
            && !attrs.contains_key("camera_z_near")
        {
            attrs.insert(String::from("camera_z_near"), v.clone());
        }
        if let Some((v, _)) = prop_vals.get("camera_far")
            && !attrs.contains_key("camera_z_far")
        {
            attrs.insert(String::from("camera_z_far"), v.clone());
        }
        if let Some((v, _)) = prop_vals.get("orthographic")
            && !attrs.contains_key("camera_orthographic")
        {
            attrs.insert(String::from("camera_orthographic"), v.clone());
        }
        if let Some((cam_val, _)) = prop_vals.get("camera") {
            normalize_camera_attr(cam_val, &mut attrs);
        }
        attrs.insert(String::from("x"), DslValue::Number(norm_zero(x)));
        attrs.insert(String::from("y"), DslValue::Number(norm_zero(y)));
        attrs.insert(String::from("w"), DslValue::Number(norm_zero(w)));
        attrs.insert(String::from("h"), DslValue::Number(norm_zero(h)));

        let mut provides: BTreeMap<String, DslValue> = BTreeMap::new();
        let mut seq_env = local_env.clone();
        for (idx, pr) in node.provides.iter().enumerate() {
            let val_opt = if idx < param_provide_count {
                local_env.vars.get(&pr.key).cloned()
            } else {
                evaluate_dsl_expr(&pr.value, &seq_env).ok()
            };
            if let Some(v) = val_opt {
                seq_env.vars.insert(pr.key.clone(), v.clone());
                provides.insert(pr.key.clone(), v);
            }
        }

        // Register animations
        for anim in &node.animations {
            if let Some(ch) = KeyframeChannel::from_name(&anim.channel) {
                let samples = anim
                    .samples
                    .iter()
                    .map(|(t, v, e)| KeyframeSample {
                        time_s: *t,
                        value: *v,
                        easing: match e.as_str() {
                            "step" => KeyframeEasing::Step,
                            "ease_out" => KeyframeEasing::CubicBezier2D {
                                c1x: 0.0,
                                c1y: 0.0,
                                c2x: 0.2,
                                c2y: 1.0,
                            },
                            "ease_in_out" => KeyframeEasing::CubicBezier2D {
                                c1x: 0.42,
                                c1y: 0.0,
                                c2x: 0.58,
                                c2y: 1.0,
                            },
                            _ => KeyframeEasing::Linear,
                        },
                    })
                    .collect();
                self.keyframes.push(KeyframeTrack {
                    node_id,
                    channel: ch,
                    samples,
                });
            }
        }

        // Register per-node state overrides
        for st in &node.states {
            let mut ov = NodeStateOverride {
                node_id,
                visible: None,
                offset: None,
                fill_color: None,
                text_color: None,
                scale: None,
            };
            for p in &st.props {
                if let Ok(v) = evaluate_dsl_expr(&p.value, local_env) {
                    match p.key.as_str() {
                        "visible" => ov.visible = Some(v.as_bool()),
                        "fill" => ov.fill_color = v.as_color(),
                        "text_color" | "color" => ov.text_color = v.as_color(),
                        "scale" => ov.scale = v.as_f64(),
                        _ => {}
                    }
                }
            }
            let next_sid = self.states_map.len() as u8;
            self.states_map
                .entry(st.name.clone())
                .or_insert_with(|| (next_sid, Vec::new()))
                .1
                .push(ov);
        }

        let source_node_id = format!("{}:{}", self.screen_id, dom_id);
        let source_origin = if self.salt_depth > 0 {
            SourceOrigin::SaltCellGrid
        } else if self.component_body_depth > 0 {
            SourceOrigin::ComponentCallSite
        } else if node.props.iter().any(|p| {
            matches!(p.key.as_str(), "x" | "y" | "w" | "h" | "width" | "height")
                && is_computed_layout_expr(&p.value)
        }) {
            SourceOrigin::ComputedExpr
        } else {
            SourceOrigin::DirectSpan
        };
        let explicit_order = prop_vals
            .get("order")
            .and_then(|(v, _)| v.as_str())
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 64
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            })
            .map(String::from);
        let sibling_ord = self.nodes.iter().filter(|n| n.parent == parent_id).count();
        let fractional_order =
            explicit_order.unwrap_or_else(|| fractional_index_for_ordinal(sibling_ord));

        self.nodes.push(ScreenNode {
            id: node_id,
            name: dom_id.clone(),
            role,
            aria_label,
            focusable,
            tab_index,
            parent: parent_id,
            layout,
            geom,
            material,
            transform,
            text,
            spring,
            field,
            smin_k,
            morph_target_center: None,
            visible_in_states: None,
            source_node_id: Some(source_node_id.clone()),
            fractional_order,
        });

        // Whenever a node has at least one reactive `provide`, emit ALL of its `provide` entries
        // in exact declaration order so `recompute_reactive_bindings()` preserves sequential
        // shadowing (including static overrides after earlier reactive provides and static
        // re-assignments bracketing reactive provides) while still preserving live mutated state
        // for final unshadowed static bindings!
        let mut reactive_provides: Vec<(String, Expr, bool)> = Vec::new();
        if node.provides.iter().any(|pr| expr_is_reactive(&pr.value)) {
            for (idx, pr) in node.provides.iter().enumerate() {
                let eval_in_parent = idx < param_provide_count;
                reactive_provides.push((pr.key.clone(), pr.value.clone(), eval_in_parent));
            }
        }
        let mut reactive_props: BTreeMap<String, Expr> = BTreeMap::new();
        for p in &node.props {
            if expr_is_reactive(&p.value) {
                reactive_props.insert(p.key.clone(), p.value.clone());
            }
        }
        if let Some(ref lbl) = node.label
            && lbl.contains("{$")
            && !reactive_props.contains_key("text")
        {
            reactive_props.insert(
                String::from("text"),
                Expr::Literal(DslValue::Text(lbl.clone()), node.span),
            );
        }

        self.entities.push(EntityBlueprint {
            node_id,
            dom_id,
            source_node_id,
            source_origin,
            kind: node.kind.clone(),
            classes: node.classes.clone(),
            scope_level,
            parent_node_id: parent_id,
            visible,
            enabled,
            attrs,
            provides,
            events: node.events.clone(),
            context_menu: node.context_menu.clone(),
            reactive_provides,
            reactive_props,
            source_span: node.span,
            min_wcag_contrast,
        });

        // Lower children according to container layout mode (Figma Auto Layout row/col/hpanels/grid)
        let entered_component_body = !self.component_stack.is_empty();
        if entered_component_body {
            self.component_body_depth += 1;
        }
        let inner_x = x + pad;
        let inner_y = y + pad;
        let inner_w = (w - 2.0 * pad).max(16.0);
        let inner_h = (h - 2.0 * pad).max(16.0);
        let child_z = z + 0.4;

        let child_count = node.children.len();
        if child_count > 0 {
            let is_row = matches!(
                node.kind.as_str(),
                "row" | "hpanels" | "nav" | "header" | "tabs" | "breadcrumb"
            ) || matches!(
                prop_vals.get("layout").and_then(|(v, _)| v.as_str()),
                Some("row")
            );
            let is_grid = node.kind == "grid";

            if is_grid {
                let cols = prop_vals
                    .get("columns")
                    .or_else(|| prop_vals.get("cols"))
                    .and_then(|(v, _)| v.as_f64())
                    .map(|n| (n as usize).clamp(1, 12))
                    .unwrap_or(2);
                let cell_w = ((inner_w - gap * (cols.saturating_sub(1) as f64)) / (cols as f64)).max(20.0);
                let mut row_y = inner_y;
                let mut row_max_h = 0.0_f64;
                for (idx, ch) in node.children.iter().enumerate() {
                    let c_idx = idx % cols;
                    if c_idx == 0 && idx > 0 {
                        row_y += row_max_h + gap;
                        row_max_h = 0.0;
                    }
                    let cx_pos = inner_x + (c_idx as f64) * (cell_w + gap);
                    let (_, ch_h) = self.lower_node(
                        ch,
                        Some(node_id),
                        cx_pos,
                        row_y,
                        cell_w,
                        None,
                        child_z,
                        effective_bg,
                        local_env,
                    );
                    if ch_h > row_max_h {
                        row_max_h = ch_h;
                    }
                }
            } else if is_row {
                // Subtract (child_count - 1) * gap before dividing so rows NEVER overflow container width!
                let slot_w = ((inner_w - gap * (child_count.saturating_sub(1) as f64))
                    / (child_count as f64))
                    .max(20.0);
                let cross_h = if node.kind == "hpanels" || node.kind == "row" {
                    Some(inner_h)
                } else {
                    None
                };
                let mut cur_x = inner_x;
                for ch in &node.children {
                    let (cw, _) = self.lower_node(
                        ch,
                        Some(node_id),
                        cur_x,
                        inner_y,
                        slot_w,
                        cross_h,
                        child_z,
                        effective_bg,
                        local_env,
                    );
                    cur_x += cw + gap;
                }
            } else {
                let mut cur_y = inner_y;
                for ch in &node.children {
                    let (_, ch_h) = self.lower_node(
                        ch,
                        Some(node_id),
                        inner_x,
                        cur_y,
                        inner_w,
                        None,
                        child_z,
                        effective_bg,
                        local_env,
                    );
                    cur_y += ch_h + gap;
                }
            }
        }

        if entered_component_body {
            self.component_body_depth = self.component_body_depth.saturating_sub(1);
        }

        (w, h)
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_salt_grid(
        &mut self,
        node: &NodeDecl,
        parent_id: Option<u32>,
        flow_x: f64,
        flow_y: f64,
        avail_w: f64,
        depth_z: f64,
        parent_bg: OklchColor,
        local_env: &DslEvalEnv,
    ) -> (f64, f64) {
        let row_h = 38.0;
        let pad = 12.0;
        let gap = 8.0;
        let total_h = (node.salt_rows.len().max(1) as f64) * (row_h + gap) + pad * 2.0;
        let synth_frame = NodeDecl {
            kind: String::from("panel"),
            kind_span: node.kind_span,
            id: node.id.clone(),
            classes: {
                let mut c = node.classes.clone();
                c.push(String::from("salt-grid"));
                c
            },
            label: None,
            label_span: None,
            call_args: Vec::new(),
            props: {
                let mut p = vec![
                    PropAssign {
                        key: String::from("x"),
                        key_span: node.span,
                        value: Expr::Literal(DslValue::Number(flow_x), node.span),
                        span: node.span,
                    },
                    PropAssign {
                        key: String::from("y"),
                        key_span: node.span,
                        value: Expr::Literal(DslValue::Number(flow_y), node.span),
                        span: node.span,
                    },
                    PropAssign {
                        key: String::from("w"),
                        key_span: node.span,
                        value: Expr::Literal(DslValue::Number(avail_w.min(560.0)), node.span),
                        span: node.span,
                    },
                    PropAssign {
                        key: String::from("h"),
                        key_span: node.span,
                        value: Expr::Literal(DslValue::Number(total_h), node.span),
                        span: node.span,
                    },
                ];
                p.extend(node.props.iter().cloned());
                p
            },
            children: node
                .salt_rows
                .iter()
                .enumerate()
                .map(|(r_idx, cells)| NodeDecl {
                    kind: String::from("row"),
                    kind_span: node.span,
                    id: Some(format!("salt_row_{}_{}", self.next_id, r_idx)),
                    classes: vec![String::from("salt-row")],
                    label: None,
                    label_span: None,
                    call_args: Vec::new(),
                    props: vec![PropAssign {
                        key: String::from("h"),
                        key_span: node.span,
                        value: Expr::Literal(DslValue::Number(row_h), node.span),
                        span: node.span,
                    }],
                    children: cells
                        .iter()
                        .map(|cell| match cell {
                            SaltCell::Button(lbl) => synth_leaf("button", lbl, node.span, vec![]),
                            SaltCell::Input(ph) => synth_leaf("input", ph, node.span, vec![]),
                            SaltCell::Checkbox { label, checked } => synth_leaf(
                                "checkbox",
                                label,
                                node.span,
                                vec![PropAssign {
                                    key: String::from("checked"),
                                    key_span: node.span,
                                    value: Expr::Literal(DslValue::Bool(*checked), node.span),
                                    span: node.span,
                                }],
                            ),
                            SaltCell::Radio { label, selected } => synth_leaf(
                                "radio",
                                label,
                                node.span,
                                vec![PropAssign {
                                    key: String::from("selected"),
                                    key_span: node.span,
                                    value: Expr::Literal(DslValue::Bool(*selected), node.span),
                                    span: node.span,
                                }],
                            ),
                            SaltCell::Separator => synth_leaf("line", "", node.span, vec![]),
                            SaltCell::Text(t) => synth_leaf("text", t, node.span, vec![]),
                        })
                        .collect(),
                    events: Vec::new(),
                    context_menu: Vec::new(),
                    provides: Vec::new(),
                    states: Vec::new(),
                    animations: Vec::new(),
                    salt_rows: Vec::new(),
                    body_open_span: None,
                    body_close_span: None,
                    span: node.span,
                })
                .collect(),
            events: node.events.clone(),
            context_menu: node.context_menu.clone(),
            provides: node.provides.clone(),
            states: Vec::new(),
            animations: Vec::new(),
            salt_rows: Vec::new(),
            body_open_span: node.body_open_span,
            body_close_span: node.body_close_span,
            span: node.span,
        };
        self.salt_depth += 1;
        let res = self.lower_node(
            &synth_frame,
            parent_id,
            flow_x,
            flow_y,
            avail_w,
            None,
            depth_z,
            parent_bg,
            local_env,
        );
        self.salt_depth = self.salt_depth.saturating_sub(1);
        res
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_catalog_item(
        &mut self,
        node: &NodeDecl,
        spec_id: &str,
        parent_id: Option<u32>,
        flow_x: f64,
        flow_y: f64,
        depth_z: f64,
        local_env: &DslEvalEnv,
    ) -> (f64, f64) {
        let Some(cat_theme) = find_theme("web-daylight")
            .or_else(|| vux_render::all_themes().first())
        else {
            return (120.0, 40.0);
        };
        match node.kind.as_str() {
            "atomic" => {
                if let Some(atom) = find_atomic(spec_id) {
                    let nid = self.alloc_node_id();
                    let mut sn = build_atomic_node(atom, cat_theme, nid, flow_x, flow_y, depth_z);
                    sn.parent = parent_id;
                    let dom_id = self.reserve_dom_id(node.id.as_deref(), atom.id, node.span);
                    let source_node_id = format!("{}:{}", self.screen_id, dom_id);
                    sn.name = dom_id.clone();
                    sn.source_node_id = Some(source_node_id.clone());
                    let w = atom.default_w * 20.0;
                    let h = atom.default_h * 20.0;
                    self.nodes.push(sn);
                    self.entities.push(EntityBlueprint {
                        node_id: nid,
                        dom_id,
                        source_node_id,
                        source_origin: SourceOrigin::DirectSpan,
                        kind: String::from("atomic"),
                        classes: vec![String::from(atom.id)],
                        scope_level: ScopeLevel::Element,
                        parent_node_id: parent_id,
                        visible: true,
                        enabled: true,
                        attrs: BTreeMap::new(),
                        provides: BTreeMap::new(),
                        events: node.events.clone(),
                        context_menu: node.context_menu.clone(),
                        reactive_provides: Vec::new(),
                        reactive_props: BTreeMap::new(),
                        source_span: node.span,
                        min_wcag_contrast: Some(cat_theme.min_wcag_ratio()),
                    });
                    return (w, h);
                }
            }
            "artifact" => {
                if let Some(art) = find_artifact(spec_id) {
                    let base_id = self.next_id;
                    let nodes = build_artifact_nodes(art, cat_theme, base_id, flow_x, flow_y, depth_z);
                    let count = nodes.len() as u32;
                    self.next_id = self.next_id.saturating_add(count);
                    for mut sn in nodes {
                        if sn.parent.is_none() {
                            sn.parent = parent_id;
                        }
                        let nid = sn.id;
                        let dom_id = self.reserve_dom_id(None, &sn.name, node.span);
                        let source_node_id = format!("{}:{}", self.screen_id, dom_id);
                        sn.name = dom_id.clone();
                        sn.source_node_id = Some(source_node_id.clone());
                        self.nodes.push(sn);
                        self.entities.push(EntityBlueprint {
                            node_id: nid,
                            dom_id,
                            source_node_id,
                            source_origin: SourceOrigin::ComponentCallSite,
                            kind: String::from("artifact"),
                            classes: vec![String::from(art.id)],
                            scope_level: ScopeLevel::Group,
                            parent_node_id: parent_id,
                            visible: true,
                            enabled: true,
                            attrs: BTreeMap::new(),
                            provides: BTreeMap::new(),
                            events: Vec::new(),
                            context_menu: Vec::new(),
                            reactive_provides: Vec::new(),
                            reactive_props: BTreeMap::new(),
                            source_span: node.span,
                            min_wcag_contrast: Some(cat_theme.min_wcag_ratio()),
                        });
                    }
                    return (220.0, 96.0);
                }
            }
            "template" => {
                if let Some(tpl) = find_template(spec_id)
                    && let Ok(g) = build_template_graph(tpl.id) {
                        let offset = self.next_id.saturating_sub(1);
                        let max_id = g.nodes.iter().map(|n| n.id).max().unwrap_or(0);
                        self.next_id = self.next_id.saturating_add(max_id);
                        for mut sn in g.nodes {
                            sn.id = sn.id.saturating_add(offset);
                            sn.parent = sn.parent.map(|p| p.saturating_add(offset)).or(parent_id);
                            let nid = sn.id;
                            let dom_id = self.reserve_dom_id(None, &sn.name, node.span);
                            let source_node_id = format!("{}:{}", self.screen_id, dom_id);
                            sn.name = dom_id.clone();
                            sn.source_node_id = Some(source_node_id.clone());
                            self.nodes.push(sn);
                            self.entities.push(EntityBlueprint {
                                node_id: nid,
                                dom_id,
                                source_node_id,
                                source_origin: SourceOrigin::ComponentCallSite,
                                kind: String::from("template"),
                                classes: vec![String::from(tpl.id)],
                                scope_level: ScopeLevel::Group,
                                parent_node_id: parent_id,
                                visible: true,
                                enabled: true,
                                attrs: BTreeMap::new(),
                                provides: BTreeMap::new(),
                                events: Vec::new(),
                                context_menu: Vec::new(),
                                reactive_provides: Vec::new(),
                                reactive_props: BTreeMap::new(),
                                source_span: node.span,
                                min_wcag_contrast: Some(7.0),
                            });
                        }
                        return (320.0, 180.0);
                    }
            }
            _ => {}
        }
        let _ = local_env;
        self.diagnostics.push(DslDiagnostic::error(
            "VUX-SEM-009",
            node.span,
            format!("Unknown catalog {} ID `{}`.", node.kind, spec_id),
            "Run `vux library catalog` or use autocomplete inside `atomic(\"...\")` / `artifact(\"...\")` / `template(\"...\")`.",
            None,
        ));
        (0.0, 0.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn build_primitive_geom(
        &mut self,
        kind: &str,
        cx: f64,
        cy: f64,
        z: f64,
        w: f64,
        h: f64,
        depth: f64,
        radius: f64,
        props: &BTreeMap<String, (DslValue, Span)>,
    ) -> Option<PrimitiveGeom> {
        let hx = w * 0.5;
        let hy = h * 0.5;
        let hz = (depth * 0.5).max(0.01);
        match kind {
            "text" => None,
            "sphere" => Some(PrimitiveGeom::Sphere {
                center: Vec3::new(cx, cy, z),
                radius: hx.min(hy).max(0.5),
            }),
            "box3d" => {
                let r = radius.min(hx.min(hy).min(hz));
                Some(PrimitiveGeom::RoundedBox {
                    center: Vec3::new(cx, cy, z),
                    half_extents: Vec3::new(hx, hy, hz),
                    radius: r,
                })
            }
            "capsule" | "switch" | "slider" | "progress" | "meter" | "badge" | "chip" => {
                let rad = hy.min(hx * 0.5).max(0.5);
                let span = (hx - rad).max(0.0);
                Some(PrimitiveGeom::Capsule {
                    a: Vec3::new(cx - span, cy, z),
                    b: Vec3::new(cx + span, cy, z),
                    radius: rad,
                })
            }
            "torus" | "gauge" => {
                let major_r = props
                    .get("major_r")
                    .and_then(|(v, _)| v.as_f64())
                    .unwrap_or(hx.min(hy) * 0.72)
                    .max(1.0);
                let minor_r = props
                    .get("minor_r")
                    .and_then(|(v, _)| v.as_f64())
                    .unwrap_or((major_r * 0.22).max(0.5))
                    .clamp(0.1, major_r * 0.9);
                Some(PrimitiveGeom::Torus {
                    center: Vec3::new(cx, cy, z),
                    normal: Vec3::Z,
                    major_r,
                    minor_r,
                })
            }
            "superellipse" => {
                let eps = props
                    .get("eps")
                    .and_then(|(v, _)| v.as_f64())
                    .unwrap_or(0.5)
                    .clamp(0.1, 2.0);
                Some(PrimitiveGeom::Superellipse(Superellipse3::new(
                    Vec3::new(cx, cy, z),
                    Vec3::X,
                    Vec3::Y,
                    hx,
                    hy,
                    eps,
                )))
            }
            "superquadric" => {
                let eps1 = props
                    .get("eps1")
                    .and_then(|(v, _)| v.as_f64())
                    .unwrap_or(0.6)
                    .clamp(0.2, 2.0);
                let eps2 = props
                    .get("eps2")
                    .and_then(|(v, _)| v.as_f64())
                    .unwrap_or(0.6)
                    .clamp(0.2, 2.0);
                Some(PrimitiveGeom::Superquadric {
                    center: Vec3::new(cx, cy, z),
                    semi_axes: Vec3::new(hx, hy, hz.max(1.0)),
                    eps1,
                    eps2,
                    leaf_id: self.next_id,
                })
            }
            "quad" => Some(PrimitiveGeom::QuadPanel {
                corners: [
                    Vec3::new(cx - hx, cy - hy, z),
                    Vec3::new(cx + hx, cy - hy, z),
                    Vec3::new(cx + hx, cy + hy, z),
                    Vec3::new(cx - hx, cy + hy, z),
                ],
                corner_radius: radius,
                thickness: depth,
            }),
            "line" => Some(PrimitiveGeom::Line(Line3::new(
                Vec3::new(cx - hx, cy, z),
                Vec3::new(cx + hx, cy, z),
            ))),
            "bezier" => {
                if let Some((DslValue::Vec3(p3), _)) = props.get("p3") {
                    let p0 = props
                        .get("p0")
                        .and_then(|(v, _)| match v {
                            DslValue::Vec3(a) => Some(Vec3::new(a[0], a[1], a[2])),
                            _ => None,
                        })
                        .unwrap_or(Vec3::new(cx - hx, cy, z));
                    let p1 = props
                        .get("p1")
                        .and_then(|(v, _)| match v {
                            DslValue::Vec3(a) => Some(Vec3::new(a[0], a[1], a[2])),
                            _ => None,
                        })
                        .unwrap_or(Vec3::new(cx - hx * 0.3, cy - hy, z));
                    let p2 = props
                        .get("p2")
                        .and_then(|(v, _)| match v {
                            DslValue::Vec3(a) => Some(Vec3::new(a[0], a[1], a[2])),
                            _ => None,
                        })
                        .unwrap_or(Vec3::new(cx + hx * 0.3, cy + hy, z));
                    Some(PrimitiveGeom::CubicBezier(CubicBezier3::new(
                        p0,
                        p1,
                        p2,
                        Vec3::new(p3[0], p3[1], p3[2]),
                    )))
                } else {
                    Some(PrimitiveGeom::QuadBezier(QuadBezier3::new(
                        Vec3::new(cx - hx, cy + hy * 0.4, z),
                        Vec3::new(cx, cy - hy, z),
                        Vec3::new(cx + hx, cy + hy * 0.4, z),
                    )))
                }
            }
            "arc" => Some(PrimitiveGeom::RationalArc(RationalConicArc3::new(
                Vec3::new(cx - hx, cy, z),
                Vec3::new(cx, cy - hy, z),
                Vec3::new(cx + hx, cy, z),
                1.0,
                core::f64::consts::FRAC_1_SQRT_2,
                1.0,
            ))),
            "path" => {
                let d_str = props
                    .get("d")
                    .and_then(|(v, _)| v.as_str())
                    .unwrap_or("M 0 0 L 40 0 L 40 24 L 0 24 Z");
                let seg_offset = self.contour_segs.len() as u32;
                let parsed_segs = parse_svg_path_d(d_str, cx - hx, cy - hy);
                let seg_len = parsed_segs.len() as u32;
                self.contour_segs.extend(parsed_segs);
                Some(PrimitiveGeom::ClosedContour2D {
                    seg_offset,
                    seg_len,
                    z_center: z,
                    half_depth_z: hz,
                    fill_rule_evenodd: false,
                })
            }
            "color_slice" => Some(PrimitiveGeom::ColorSlice2D {
                center: Vec3::new(cx, cy, z),
                half_extents: Vec2::new(hx, hy),
                hue_rad: 4.2,
            }),
            _ => {
                let bevel = (hz * 0.25).min(radius);
                Some(PrimitiveGeom::ExtrudedRoundedRect {
                    center: Vec3::new(cx, cy, z),
                    half_extents_xy: [hx, hy],
                    corner_radius: radius,
                    half_depth_z: hz,
                    bevel_radius: bevel,
                })
            }
        }
    }
}

fn is_computed_layout_expr(expr: &Expr) -> bool {
    match expr {
        Expr::Binary { .. } => true,
        Expr::Unary { op, expr, .. } => {
            !(matches!(op, UnOp::Neg)
                && matches!(expr.as_ref(), Expr::Literal(DslValue::Number(_), _)))
        }
        Expr::Call { name, .. } => !matches!(
            name.as_str(),
            "oklch" | "rgb" | "rgba" | "vec2" | "vec3"
        ),
        _ => false,
    }
}

fn synth_leaf(kind: &str, label: &str, span: Span, props: Vec<PropAssign>) -> NodeDecl {
    NodeDecl {
        kind: String::from(kind),
        kind_span: span,
        id: None,
        classes: vec![String::from("salt-cell")],
        label: if label.is_empty() {
            None
        } else {
            Some(String::from(label))
        },
        label_span: None,
        call_args: Vec::new(),
        props,
        children: Vec::new(),
        events: Vec::new(),
        context_menu: Vec::new(),
        provides: Vec::new(),
        states: Vec::new(),
        animations: Vec::new(),
        salt_rows: Vec::new(),
        body_open_span: None,
        body_close_span: None,
        span,
    }
}

fn substitute_slots(
    nodes: &[NodeDecl],
    slot_children: &[NodeDecl],
    depth: usize,
) -> Vec<NodeDecl> {
    if depth > 64 {
        return nodes.to_vec();
    }
    let mut out = Vec::with_capacity(nodes.len());
    for ch in nodes {
        if ch.kind == "slot" {
            out.extend(slot_children.iter().cloned());
        } else {
            let mut cloned = ch.clone();
            if !cloned.children.is_empty() {
                cloned.children = substitute_slots(&cloned.children, slot_children, depth + 1);
            }
            out.push(cloned);
        }
    }
    out
}

fn check_token_refs(expr: &Expr, env: &DslEvalEnv, diagnostics: &mut Vec<DslDiagnostic>) {
    check_token_refs_depth(expr, env, diagnostics, 0);
}

fn check_token_refs_depth(
    expr: &Expr,
    env: &DslEvalEnv,
    diagnostics: &mut Vec<DslDiagnostic>,
    depth: usize,
) {
    if depth > 128 {
        return;
    }
    match expr {
        Expr::TokenRef(name, sp) => {
            if !env.tokens.contains_key(name) && !env.vars.contains_key(name) {
                let keys: Vec<&str> = env.tokens.keys().map(String::as_str).collect();
                let sug = suggest_closest(name, &keys, 3);
                let fix = sug.map(|s| {
                    SuggestedFix::single(
                        format!("Replace `${}` with `${}`", name, s),
                        sp.byte_start,
                        sp.byte_end,
                        format!("${}", s),
                    )
                });
                diagnostics.push(DslDiagnostic::warning(
                    "VUX-SEM-010",
                    *sp,
                    format!("Unresolved token reference `${}`.", name),
                    match sug {
                        Some(s) => format!("Did you mean `${}`? Or declare `{}: ...` inside a `tokens` block.", s, name),
                        None => format!("Declare `{}` inside a `tokens design {{ {}: ... }}` block or `provide {}: ...`.", name, name, name),
                    },
                    fix,
                ));
            }
        }
        Expr::Call {
            args, named_args, ..
        } => {
            for a in args {
                check_token_refs_depth(a, env, diagnostics, depth + 1);
            }
            for (_, v) in named_args {
                check_token_refs_depth(v, env, diagnostics, depth + 1);
            }
        }
        Expr::List(items, _) | Expr::Tuple(items, _) => {
            for i in items {
                check_token_refs_depth(i, env, diagnostics, depth + 1);
            }
        }
        Expr::Unary { expr, .. } => check_token_refs_depth(expr, env, diagnostics, depth + 1),
        Expr::Binary { lhs, rhs, .. } => {
            check_token_refs_depth(lhs, env, diagnostics, depth + 1);
            check_token_refs_depth(rhs, env, diagnostics, depth + 1);
        }
        _ => {}
    }
}

fn parse_spring_spec(spec: &str) -> Option<SpringBinding> {
    if let Some(p) = SpringPreset::from_name(spec) {
        return Some(SpringBinding::from_preset(
            p,
            SpringState::new(Vec3::ZERO, Vec3::ZERO),
        ));
    }
    let inner = spec.strip_prefix("spring(")?.strip_suffix(')')?.trim();
    if inner.is_empty() {
        return None;
    }
    let mut pos_nums: Vec<f64> = Vec::new();
    let mut omega0_named: Option<f64> = None;
    let mut zeta_named: Option<f64> = None;
    for part in split_top_level_args(inner) {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            let k = k.trim();
            let v = v.trim();
            if k == "preset" {
                let unquoted = v.trim_matches('"');
                if let Some(p) = SpringPreset::from_name(unquoted) {
                    return Some(SpringBinding::from_preset(
                        p,
                        SpringState::new(Vec3::ZERO, Vec3::ZERO),
                    ));
                }
            } else if matches!(k, "omega0" | "stiffness")
                && let Ok(n) = v.parse::<f64>()
            {
                omega0_named = Some(n);
            } else if matches!(k, "zeta" | "damping")
                && let Ok(n) = v.parse::<f64>()
            {
                zeta_named = Some(n);
            }
        } else if trimmed.starts_with('"') && trimmed.ends_with('"') {
            let unquoted = trimmed.trim_matches('"');
            if let Some(p) = SpringPreset::from_name(unquoted) {
                return Some(SpringBinding::from_preset(
                    p,
                    SpringState::new(Vec3::ZERO, Vec3::ZERO),
                ));
            }
        } else if let Ok(n) = trimmed.parse::<f64>() {
            pos_nums.push(n);
        }
    }
    let omega0 = omega0_named.or_else(|| pos_nums.first().copied())?;
    let zeta = zeta_named.or_else(|| pos_nums.get(1).copied()).unwrap_or(0.85);
    if omega0 > 0.0 && zeta >= 0.0 && omega0.is_finite() && zeta.is_finite() {
        Some(SpringBinding {
            preset: SpringPreset::Snappy,
            params: SpringParams {
                omega0,
                zeta,
                eps_pos: 1.0e-4,
                eps_vel: 1.0e-4,
            },
            initial: SpringState::new(Vec3::ZERO, Vec3::ZERO),
        })
    } else {
        None
    }
}

fn split_top_level_args(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut in_str = false;
    let mut prev_bs = false;
    for (i, ch) in s.char_indices() {
        if in_str {
            if prev_bs {
                prev_bs = false;
            } else if ch == '\\' {
                prev_bs = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            ',' if paren == 0 && bracket == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if start <= s.len() {
        out.push(&s[start..]);
    }
    out
}

fn parse_canonical_vec3(s: &str) -> Option<[f64; 3]> {
    let t = s.trim();
    let inner = t
        .strip_prefix("vec3(")
        .and_then(|x| x.strip_suffix(')'))
        .or_else(|| t.strip_prefix('[').and_then(|x| x.strip_suffix(']')))?;
    let mut nums = [0.0_f64; 3];
    let mut count = 0usize;
    for part in inner.split(',') {
        if count >= 3 {
            return None;
        }
        nums[count] = norm_zero(part.trim().parse::<f64>().ok()?);
        if !nums[count].is_finite() {
            return None;
        }
        count += 1;
    }
    if count == 3 { Some(nums) } else { None }
}

fn normalize_camera_attr(cam_val: &DslValue, attrs: &mut BTreeMap<String, DslValue>) {
    match cam_val {
        DslValue::Vec3(v) => {
            attrs
                .entry(String::from("camera_eye"))
                .or_insert(DslValue::Vec3(*v));
        }
        DslValue::Text(s) => {
            let Some(inner) = s.trim().strip_prefix("camera(").and_then(|x| x.strip_suffix(')')) else {
                return;
            };
            let mut pos_idx = 0usize;
            for part in split_top_level_args(inner) {
                let p = part.trim();
                if p.is_empty() {
                    continue;
                }
                if let Some((k, v)) = p.split_once('=') {
                    let k = k.trim();
                    let v = v.trim();
                    match k {
                        "eye" | "camera_eye" => {
                            if let Some(vec3) = parse_canonical_vec3(v) {
                                attrs.entry(String::from("camera_eye")).or_insert(DslValue::Vec3(vec3));
                            }
                        }
                        "target" | "camera_target" => {
                            if let Some(vec3) = parse_canonical_vec3(v) {
                                attrs.entry(String::from("camera_target")).or_insert(DslValue::Vec3(vec3));
                            }
                        }
                        "up" | "camera_up" => {
                            if let Some(vec3) = parse_canonical_vec3(v) {
                                attrs.entry(String::from("camera_up")).or_insert(DslValue::Vec3(vec3));
                            }
                        }
                        "fov" | "camera_fov" => {
                            if let Ok(n) = v.parse::<f64>() {
                                attrs.entry(String::from("camera_fov")).or_insert(DslValue::Number(norm_zero(n)));
                            }
                        }
                        "near" | "camera_near" | "camera_z_near" => {
                            if let Ok(n) = v.parse::<f64>() {
                                attrs.entry(String::from("camera_z_near")).or_insert(DslValue::Number(norm_zero(n)));
                            }
                        }
                        "far" | "camera_far" | "camera_z_far" => {
                            if let Ok(n) = v.parse::<f64>() {
                                attrs.entry(String::from("camera_z_far")).or_insert(DslValue::Number(norm_zero(n)));
                            }
                        }
                        "orthographic" | "camera_orthographic" => {
                            if let Ok(b) = v.parse::<bool>() {
                                attrs.entry(String::from("camera_orthographic")).or_insert(DslValue::Bool(b));
                            }
                        }
                        _ => {}
                    }
                } else {
                    match pos_idx {
                        0 => {
                            if let Some(vec3) = parse_canonical_vec3(p) {
                                attrs.entry(String::from("camera_eye")).or_insert(DslValue::Vec3(vec3));
                            }
                        }
                        1 => {
                            if let Some(vec3) = parse_canonical_vec3(p) {
                                attrs.entry(String::from("camera_target")).or_insert(DslValue::Vec3(vec3));
                            }
                        }
                        2 => {
                            if let Some(vec3) = parse_canonical_vec3(p) {
                                attrs.entry(String::from("camera_up")).or_insert(DslValue::Vec3(vec3));
                            }
                        }
                        _ => {}
                    }
                    pos_idx += 1;
                }
            }
        }
        _ => {}
    }
}

fn default_dimensions(kind: &str, avail_w: f64) -> (f64, f64, f64) {
    match kind {
        "header" | "footer" | "nav" | "breadcrumb" => (avail_w.max(120.0), 48.0, 2.0),
        "row" | "hpanels" => (avail_w.max(120.0), 72.0, 1.5),
        "col" | "panel" | "frame" | "section" | "main" | "form" | "card" | "dialog" | "modal" => {
            (avail_w.clamp(24.0, 540.0), 220.0, 3.0)
        }
        "splat_view" | "data_splat" => (avail_w.clamp(120.0, 640.0), 360.0, 4.0),
        "button" => (132.0, 36.0, 2.5),
        "input" | "select" => (220.0, 36.0, 1.5),
        "checkbox" | "radio" | "switch" => (120.0, 28.0, 2.0),
        "slider" | "progress" | "meter" => (200.0, 22.0, 2.0),
        "badge" | "chip" => (84.0, 24.0, 1.5),
        "sphere" | "torus" | "gauge" => (88.0, 88.0, 24.0),
        "text" => (avail_w.clamp(80.0, 320.0), 22.0, 0.5),
        "line" => (avail_w.clamp(60.0, 320.0), 4.0, 0.5),
        _ => (140.0, 44.0, 2.0),
    }
}

fn default_radius(kind: &str, max_r: f64) -> f64 {
    let want = match kind {
        "button" | "input" | "select" => 8.0,
        "badge" | "chip" | "switch" => max_r,
        "panel" | "card" | "dialog" | "modal" | "frame" => 10.0,
        "lcars_elbow" => 18.0,
        _ => 6.0,
    };
    want.min(max_r)
}

fn default_fill(kind: &str, theme: ResolvedTheme) -> OklchColor {
    match kind {
        "button" => theme.primary,
        "badge" | "chip" | "switch" | "gauge" | "torus" | "sphere" => theme.accent,
        "input" | "select" => OklchColor::new((theme.surface.l - 0.04).clamp(0.05, 0.95), theme.surface.c, theme.surface.h, 1.0),
        "text" => OklchColor::new(theme.bg.l, 0.0, 0.0, 0.0),
        "row" | "col" | "group" => OklchColor::new(theme.surface.l, theme.surface.c, theme.surface.h, 0.35),
        "splat_view" | "data_splat" => OklchColor::new(0.14, 0.015, theme.bg.h, 1.0),
        _ => theme.surface,
    }
}

fn default_aria_role(kind: &str) -> String {
    let r = match kind {
        "button" => "button",
        "input" => "textbox",
        "checkbox" => "checkbox",
        "radio" => "radio",
        "switch" => "switch",
        "slider" => "slider",
        "select" => "combobox",
        "progress" => "progressbar",
        "meter" => "meter",
        "nav" | "breadcrumb" => "navigation",
        "header" => "banner",
        "footer" => "contentinfo",
        "main" => "main",
        "aside" => "complementary",
        "dialog" | "modal" => "dialog",
        "menu" => "menu",
        "tabs" => "tablist",
        "table" => "table",
        "text" => "text",
        _ => "region",
    };
    String::from(r)
}

fn default_focusable(kind: &str) -> bool {
    matches!(
        kind,
        "button" | "input" | "checkbox" | "radio" | "switch" | "slider" | "select" | "tabs" | "menu"
    )
}

/// Deterministic SVG path `d` attribute parser (`M`, `L`, `Q`, `C`, `Z`) into `ContourSeg2D`.
pub fn parse_svg_path_d(d: &str, ox: f64, oy: f64) -> Vec<ContourSeg2D> {
    let mut segs = Vec::new();
    let mut tokens: Vec<&str> = Vec::new();
    let mut cur_start = None;
    for (idx, ch) in d.char_indices() {
        if ch.is_whitespace() || ch == ',' {
            if let Some(s) = cur_start.take() {
                tokens.push(&d[s..idx]);
            }
        } else if ch.is_ascii_alphabetic() {
            if let Some(s) = cur_start.take() {
                tokens.push(&d[s..idx]);
            }
            tokens.push(&d[idx..idx + 1]);
        } else if cur_start.is_none() {
            cur_start = Some(idx);
        }
    }
    if let Some(s) = cur_start {
        tokens.push(&d[s..]);
    }

    let mut i = 0usize;
    let mut cmd = 'M';
    let mut start_pt = Vec2::new(ox, oy);
    let mut cur_pt = Vec2::new(ox, oy);

    let read_f = |toks: &[&str], idx: &mut usize| -> Option<f64> {
        let v = toks.get(*idx)?.parse::<f64>().ok()?;
        *idx += 1;
        if v.is_finite() { Some(v) } else { None }
    };

    while i < tokens.len() {
        if tokens[i].len() == 1 && tokens[i].chars().next().unwrap_or('0').is_ascii_alphabetic() {
            cmd = tokens[i].chars().next().unwrap_or('M');
            i += 1;
        }
        match cmd {
            'M' => {
                if let (Some(x), Some(y)) = (read_f(&tokens, &mut i), read_f(&tokens, &mut i)) {
                    cur_pt = Vec2::new(ox + x, oy + y);
                    start_pt = cur_pt;
                    cmd = 'L';
                } else {
                    break;
                }
            }
            'L' => {
                if let (Some(x), Some(y)) = (read_f(&tokens, &mut i), read_f(&tokens, &mut i)) {
                    let next = Vec2::new(ox + x, oy + y);
                    segs.push(ContourSeg2D::Line { p0: cur_pt, p1: next });
                    cur_pt = next;
                } else {
                    break;
                }
            }
            'Q' => {
                if let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
                    read_f(&tokens, &mut i),
                    read_f(&tokens, &mut i),
                    read_f(&tokens, &mut i),
                    read_f(&tokens, &mut i),
                ) {
                    let p1 = Vec2::new(ox + x1, oy + y1);
                    let p2 = Vec2::new(ox + x2, oy + y2);
                    segs.push(ContourSeg2D::Quad { p0: cur_pt, p1, p2 });
                    cur_pt = p2;
                } else {
                    break;
                }
            }
            'C' => {
                if let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x3), Some(y3)) = (
                    read_f(&tokens, &mut i),
                    read_f(&tokens, &mut i),
                    read_f(&tokens, &mut i),
                    read_f(&tokens, &mut i),
                    read_f(&tokens, &mut i),
                    read_f(&tokens, &mut i),
                ) {
                    let p1 = Vec2::new(ox + x1, oy + y1);
                    let p2 = Vec2::new(ox + x2, oy + y2);
                    let p3 = Vec2::new(ox + x3, oy + y3);
                    segs.push(ContourSeg2D::Cubic {
                        p0: cur_pt,
                        p1,
                        p2,
                        p3,
                    });
                    cur_pt = p3;
                } else {
                    break;
                }
            }
            'Z' | 'z' => {
                if abs_f64(cur_pt.x - start_pt.x) > 1.0e-9 || abs_f64(cur_pt.y - start_pt.y) > 1.0e-9 {
                    segs.push(ContourSeg2D::Line {
                        p0: cur_pt,
                        p1: start_pt,
                    });
                    cur_pt = start_pt;
                }
                cmd = '\0';
            }
            _ => {
                i += 1;
            }
        }
    }
    segs
}

/// Computes exact 2D `(x, y, w, h)` bounding box of a `ScreenNode` from its analytical geometry/layout.
pub fn compute_node_rect_2d(node: &ScreenNode, contour_segs: &[ContourSeg2D]) -> (f64, f64, f64, f64) {
    if let Some(geom) = node.geom {
        let aabb = compute_primitive_aabb(geom, contour_segs);
        let sx = node.transform.m[0][0];
        let sy = node.transform.m[1][1];
        let tx = node.transform.m[0][3];
        let ty = node.transform.m[1][3];
        let cx = (aabb.min.x + aabb.max.x) * 0.5 + tx;
        let cy = (aabb.min.y + aabb.max.y) * 0.5 + ty;
        let w = ((aabb.max.x - aabb.min.x) * abs_f64(sx)).max(0.0);
        let h = ((aabb.max.y - aabb.min.y) * abs_f64(sy)).max(0.0);
        return (norm_zero(cx - w * 0.5), norm_zero(cy - h * 0.5), norm_zero(w), norm_zero(h));
    }
    match node.layout {
        LayoutRule::Fixed { x, y, w, h, .. } => (norm_zero(x), norm_zero(y), norm_zero(w), norm_zero(h)),
        LayoutRule::StackRow { x, y, .. } | LayoutRule::StackCol { x, y, .. } => {
            (norm_zero(x), norm_zero(y), 120.0, 32.0)
        }
        LayoutRule::Anchor {
            anchor_x,
            anchor_y,
            offset_x,
            offset_y,
            ..
        } => (norm_zero(anchor_x + offset_x), norm_zero(anchor_y + offset_y), 120.0, 32.0),
        _ => (0.0, 0.0, 120.0, 24.0),
    }
}

/// Returns `true` if `expr` references a dynamic `$var`/token, an interpolated `"{$var}"` template,
/// or a compound expression depending on runtime state. Static enum identifiers (`row`, `center`, `snappy`)
/// are NOT marked reactive so `set_state(...)` cannot accidentally clobber static layout/preset properties.
pub(crate) fn expr_is_reactive(expr: &Expr) -> bool {
    expr_is_reactive_depth(expr, 0)
}

fn expr_is_reactive_depth(expr: &Expr, depth: usize) -> bool {
    if depth >= crate::ast::MAX_EXPR_DEPTH {
        return false;
    }
    match expr {
        Expr::TokenRef(_, _) => true,
        Expr::Literal(DslValue::Text(s), _) => s.contains("{$"),
        Expr::Literal(_, _) => false,
        Expr::IdentPath(parts, _) => {
            parts.len() > 1
                && matches!(
                    parts[0].as_str(),
                    "viewport" | "route" | "self" | "nav"
                )
        }
        Expr::List(items, _) | Expr::Tuple(items, _) => {
            items.iter().any(|it| expr_is_reactive_depth(it, depth + 1))
        }
        Expr::Call {
            args, named_args, ..
        } => {
            args.iter().any(|it| expr_is_reactive_depth(it, depth + 1))
                || named_args
                    .iter()
                    .any(|(_, it)| expr_is_reactive_depth(it, depth + 1))
        }
        Expr::Unary { expr, .. } => expr_is_reactive_depth(expr, depth + 1),
        Expr::Binary { lhs, rhs, .. } => {
            expr_is_reactive_depth(lhs, depth + 1) || expr_is_reactive_depth(rhs, depth + 1)
        }
    }
}

/// Collects all `$var` identifiers referenced directly or inside `"{$var}"` interpolations.
fn expr_collect_vars(expr: &Expr, out: &mut BTreeSet<String>) {
    expr_collect_vars_depth(expr, out, 0);
}

fn expr_collect_vars_depth(expr: &Expr, out: &mut BTreeSet<String>, depth: usize) {
    if depth >= crate::ast::MAX_EXPR_DEPTH {
        return;
    }
    match expr {
        Expr::TokenRef(name, _) => {
            out.insert(name.clone());
            if let Some((head, _)) = name.split_once('.') {
                out.insert(String::from(head));
            }
        }
        Expr::Literal(DslValue::Text(s), _) => {
            // Exact single-pass O(N) template placeholder scan matching `interpolate_dsl_template`
            // so unclosed `{$` prefixes never swallow subsequent valid `{$var}` dependencies!
            let bytes = s.as_bytes();
            let mut i = 0usize;
            while i < bytes.len() {
                if i + 2 < bytes.len() && bytes[i] == b'{' && bytes[i + 1] == b'$' {
                    let key_start = i + 2;
                    let mut j = key_start;
                    while j < bytes.len()
                        && (bytes[j].is_ascii_alphanumeric()
                            || matches!(bytes[j], b'_' | b'-' | b'.'))
                    {
                        j += 1;
                    }
                    if j > key_start && j < bytes.len() && bytes[j] == b'}' {
                        let var = &s[key_start..j];
                        out.insert(String::from(var));
                        if let Some((head, _)) = var.split_once('.') {
                            out.insert(String::from(head));
                        }
                        i = j + 1;
                        continue;
                    }
                    i += 2;
                    continue;
                }
                i += 1;
            }
        }
        Expr::Literal(_, _) | Expr::IdentPath(_, _) => {}
        Expr::List(items, _) | Expr::Tuple(items, _) => {
            for it in items {
                expr_collect_vars_depth(it, out, depth + 1);
            }
        }
        Expr::Call {
            args, named_args, ..
        } => {
            for it in args {
                expr_collect_vars_depth(it, out, depth + 1);
            }
            for (_, it) in named_args {
                expr_collect_vars_depth(it, out, depth + 1);
            }
        }
        Expr::Unary { expr, .. } => expr_collect_vars_depth(expr, out, depth + 1),
        Expr::Binary { lhs, rhs, .. } => {
            expr_collect_vars_depth(lhs, out, depth + 1);
            expr_collect_vars_depth(rhs, out, depth + 1);
        }
    }
}
