//! Parallel Team 1 (`w1_document_meta.rs`): Document Root, Metadata, Styling, Scripting,
//! Shadow Templates, Slots & Autonomous / Customized Built-In Elements (`VUX-SPEC-03` §3.4.2,
//! `VUX-SPEC-04` §3.1 & §4.1).
//!
//! Disjoint Owned HTML Tags (12):
//! - `T-HTML-W1-001`: `<html>` (`HtmlTag::Html`)
//! - `T-HTML-W1-002`: `<head>` (`HtmlTag::Head`)
//! - `T-HTML-W1-003`: `<title>` (`HtmlTag::Title`)
//! - `T-HTML-W1-004`: `<base>` (`HtmlTag::Base`)
//! - `T-HTML-W1-005`: `<link>` (`HtmlTag::Link`)
//! - `T-HTML-W1-006`: `<meta>` (`HtmlTag::Meta`)
//! - `T-HTML-W1-007`: `<style>` (`HtmlTag::Style`)
//! - `T-HTML-W1-008`: `<script>` (`HtmlTag::Script`)
//! - `T-HTML-W1-009`: `<noscript>` (`HtmlTag::Noscript`)
//! - `T-HTML-W1-010`: `<template>` (`HtmlTag::Template`)
//! - `T-HTML-W1-011`: `<slot>` (`HtmlTag::Slot`)
//! - `T-HTML-W1-012`: `<autonomous-custom-element>` (`HtmlTag::AutonomousCustomElement`)
//!
//! Owned 2025/2026 Interactive API (1):
//! - `T-API-01`: `is="..."` Customized Built-In Elements
//!
//! Architectural invariants:
//! - `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, zero external crates.
//! - Zero `HashMap`/`HashSet` (strictly `BTreeMap`/`BTreeSet` for bit-exact determinism).
//! - Strictly iterative DOM / template / slot traversals (zero recursion).
//! - Zero OS widgets, zero bitmap fonts, zero raster images; all visible text via `vux-font`.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vux_font::{FontMode, FontStyle, TextDirection};
use vux_math::{
    Aabb3D, DisplayClass, OklchColor, PrimitiveGeom, SpringParams, SpringState, Transform3D, Vec3,
    VuxError, VuxWarningCode, sha256,
};

use crate::aria::{AriaStates, VuxAriaNode};
use crate::layout3d::{BASE_Z, CONTROL_Z_BIAS, LayoutBox3D, TEXT_Z_BIAS};
use crate::parser::{DomNode, DomNodeKind, DomTree, NodeId, parse_css_color};
use crate::scene_ir::{ChildControl, CompileCtx, ElementEquations, SemanticElementRecord};
use crate::tags::{HtmlTag, InteractiveApiFlag, VuxElementKind};

/// Hard cycle/nesting cap for `<template>`/`<slot>` instantiation DAGs (`VUX-SPEC-04` E4-S4).
pub const MAX_TEMPLATE_SLOT_DEPTH: usize = 16;

/// Half-depth `eps_z` of the `<html>` root 3D bounding slab at `z = BASE_Z`.
pub const ROOT_SLAB_HALF_DEPTH_Z: f64 = 0.25;

/// Deterministic Z offset elevating `<slot>` projection apertures above parent planes.
pub const SLOT_Z_STEP: f64 = 0.25;

/// Deterministic Z offset elevating `is="..."` customized built-in overlays above built-ins.
pub const CUSTOM_EXT_Z_STEP: f64 = 0.25;

/// Default critically damped spring angular frequency (`rad/s`) for custom elements.
pub const DEFAULT_CUSTOM_SPRING_OMEGA0: f64 = 24.0;

/// Default critically damped ratio (`zeta >= 1.0`) preventing non-negative extent overshoot (`DEF-P4-02`).
pub const DEFAULT_CUSTOM_SPRING_ZETA: f64 = 1.0;

/// Deterministic diagnostic marker (`metric_a`) for invalid non-hyphenated custom element / `is=""` names.
pub const DIAG_INVALID_CUSTOM_ELEMENT_NAME: f64 = 1001.0;

/// Deterministic diagnostic marker (`metric_a`) for malformed `<base href|target>` declarations.
pub const DIAG_MALFORMED_BASE_URI: f64 = 1002.0;

/// Deterministic diagnostic marker (`metric_a`) for duplicate `<base>` elements ignored per WHATWG.
pub const DIAG_DUPLICATE_BASE_IGNORED: f64 = 1003.0;

/// Deterministic diagnostic marker (`metric_a`) for malformed `<meta name="viewport">` tokens.
pub const DIAG_MALFORMED_VIEWPORT_META: f64 = 1004.0;

/// Deterministic diagnostic marker (`metric_a`) for statically blocked untrusted `<script>` sinks.
pub const DIAG_UNTRUSTED_SCRIPT_SINK: f64 = 1005.0;

/// Validated `<base>` URI and default navigable target descriptor (`T-HTML-W1-004`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseUriValidation {
    pub valid: bool,
    pub scheme: String,
    pub canonical_href: String,
    pub target: String,
    pub target_valid: bool,
    pub error: Option<String>,
}

/// Receipt emitted when an inert `<template>` DAG blueprint is instantiated into a host node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateInstanceReceipt {
    pub template_id: NodeId,
    pub host_id: NodeId,
    pub dag_sha256_hex: String,
    pub descendant_count: usize,
    pub slot_bindings: BTreeMap<String, Vec<NodeId>>,
}

/// Result of attaching a `T-API-01` `is="..."` customized built-in descriptor to an element.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomizedBuiltinOverlay {
    pub is_name: String,
    pub valid: bool,
    pub spring_attached: bool,
    pub overlay_prim_id: Option<u32>,
}

/// Compiles a Workstream 1 HTML element (`T-HTML-W1-001`..`T-HTML-W1-012`) or a `T-API-01`
/// `is="..."` customized built-in element into 3D VectorUX primitives, analytical `vux-font`
/// glyph runs, `InteractiveState3D` spring records, `VuxAriaNode`s, and `SemanticElementRecord`s.
pub fn compile_w1(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let Some(tag) = node.html_tag() else {
        return Ok(ChildControl::Descend);
    };

    match tag {
        HtmlTag::Html => compile_html(node, ctx),
        HtmlTag::Head => compile_head(node, ctx),
        HtmlTag::Title => compile_title(node, ctx),
        HtmlTag::Base => compile_base(node, ctx),
        HtmlTag::Link => compile_link(node, ctx),
        HtmlTag::Meta => compile_meta(node, ctx),
        HtmlTag::Style => compile_style(node, ctx),
        HtmlTag::Script => compile_script(node, ctx),
        HtmlTag::Noscript => compile_noscript(node, ctx),
        HtmlTag::Template => compile_template(node, ctx),
        HtmlTag::Slot => compile_slot(node, ctx),
        HtmlTag::AutonomousCustomElement => compile_autonomous_custom_element(node, ctx),
        other => compile_non_w1_customized_builtin(node, other, ctx),
    }
}

/// Validates a custom element name strictly per WHATWG HTML Living Standard §4.13.3:
/// - Starts with ASCII lowercase letter (`a..=z`)
/// - Contains at least one hyphen (`-`)
/// - Contains only valid PCEN ASCII/non-ASCII chars (no uppercase `A..=Z`, whitespace, control chars, or markup delimiters)
/// - Not one of the 8 WHATWG forbidden hyphenated MathML/SVG legacy names.
pub fn is_valid_custom_element_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_lowercase() {
        return false;
    }
    if !bytes.contains(&b'-') {
        return false;
    }
    if matches!(
        name,
        "annotation-xml"
            | "color-profile"
            | "font-face"
            | "font-face-src"
            | "font-face-uri"
            | "font-face-format"
            | "font-face-name"
            | "missing-glyph"
    ) {
        return false;
    }
    for ch in name.chars() {
        let ok = ch.is_ascii_lowercase()
            || ch.is_ascii_digit()
            || matches!(ch, '-' | '.' | '_')
            || (ch as u32) == 0xB7
            || matches!(
                ch as u32,
                0xC0..=0xD6
                    | 0xD8..=0xF6
                    | 0xF8..=0x037D
                    | 0x037F..=0x1FFF
                    | 0x200C..=0x200D
                    | 0x203F..=0x2040
                    | 0x2070..=0x218F
                    | 0x2C00..=0x2FEF
                    | 0x3001..=0xD7FF
                    | 0xF900..=0xFDCF
                    | 0xFDF0..=0xFFFD
                    | 0x10000..=0xEFFFF
            );
        if !ok {
            return false;
        }
    }
    true
}

/// Validates `<base href="..." target="...">` attributes deterministically without panicking.
pub fn validate_base_attributes(href: Option<&str>, target: Option<&str>) -> BaseUriValidation {
    let (target_canonical, target_valid, target_err) = match target {
        None => (String::from("_self"), true, None),
        Some(raw_t) => {
            let t = raw_t.trim();
            if t.is_empty() {
                (String::from("_self"), true, None)
            } else if matches!(t, "_self" | "_blank" | "_parent" | "_top") {
                (String::from(t), true, None)
            } else if t.starts_with('_') {
                (
                    String::from("_self"),
                    false,
                    Some(String::from("unknown underscore-prefixed browsing target")),
                )
            } else if t
                .bytes()
                .any(|b| b < 0x20 || b == 0x7F || b.is_ascii_whitespace())
            {
                (
                    String::from("_self"),
                    false,
                    Some(String::from("control or whitespace character in base target")),
                )
            } else {
                (String::from(t), true, None)
            }
        }
    };

    let Some(raw_href) = href else {
        return BaseUriValidation {
            valid: target_valid,
            scheme: String::from("none"),
            canonical_href: String::new(),
            target: target_canonical,
            target_valid,
            error: target_err,
        };
    };

    let trimmed = raw_href.trim();
    if trimmed.is_empty() {
        return BaseUriValidation {
            valid: target_valid,
            scheme: String::from("relative"),
            canonical_href: String::new(),
            target: target_canonical,
            target_valid,
            error: target_err,
        };
    }

    if trimmed
        .bytes()
        .any(|b| b < 0x20 || b == 0x7F || b == b'<' || b == b'>' || b == b'"')
    {
        return BaseUriValidation {
            valid: false,
            scheme: String::from("invalid"),
            canonical_href: String::new(),
            target: target_canonical,
            target_valid,
            error: Some(String::from("illegal control or markup delimiter in base href")),
        };
    }

    if trimmed.starts_with("://") || trimmed.starts_with(':') {
        return BaseUriValidation {
            valid: false,
            scheme: String::from("invalid"),
            canonical_href: String::new(),
            target: target_canonical,
            target_valid,
            error: Some(String::from("missing URI scheme before colon")),
        };
    }

    // Scheme detection: check for ':' prior to any '/', '?', '#'
    let first_delim = trimmed.find(['/', '?', '#']).unwrap_or(trimmed.len());
    if let Some(colon_idx) = trimmed[..first_delim].find(':') {
        let raw_scheme = &trimmed[..colon_idx];
        if !is_valid_uri_scheme(raw_scheme) {
            return BaseUriValidation {
                valid: false,
                scheme: String::from("invalid"),
                canonical_href: String::new(),
                target: target_canonical,
                target_valid,
                error: Some(String::from("invalid RFC 3986 URI scheme syntax")),
            };
        }
        let scheme = ascii_lower(raw_scheme);
        if matches!(scheme.as_str(), "javascript" | "vbscript" | "data") {
            return BaseUriValidation {
                valid: false,
                scheme,
                canonical_href: String::new(),
                target: target_canonical,
                target_valid,
                error: Some(String::from("disallowed executable or data scheme in <base href>")),
            };
        }

        let after_colon = &trimmed[colon_idx + 1..];
        if matches!(scheme.as_str(), "http" | "https" | "ws" | "wss" | "ftp") {
            let Some(rest) = after_colon.strip_prefix("//") else {
                return BaseUriValidation {
                    valid: false,
                    scheme,
                    canonical_href: String::new(),
                    target: target_canonical,
                    target_valid,
                    error: Some(String::from("hierarchical scheme requires '//' authority prefix")),
                };
            };
            let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            let authority = &rest[..auth_end];
            if let Err(reason) = validate_authority(authority) {
                return BaseUriValidation {
                    valid: false,
                    scheme,
                    canonical_href: String::new(),
                    target: target_canonical,
                    target_valid,
                    error: Some(String::from(reason)),
                };
            }
            let path_and_tail = &rest[auth_end..];
            if path_and_tail.bytes().any(|b| b.is_ascii_whitespace()) {
                return BaseUriValidation {
                    valid: false,
                    scheme,
                    canonical_href: String::new(),
                    target: target_canonical,
                    target_valid,
                    error: Some(String::from("unescaped whitespace in base URI path")),
                };
            }
            let canonical = if path_and_tail.is_empty() {
                format!("{scheme}://{authority}/")
            } else {
                format!("{scheme}://{authority}{path_and_tail}")
            };
            return BaseUriValidation {
                valid: target_valid,
                scheme,
                canonical_href: canonical,
                target: target_canonical,
                target_valid,
                error: target_err,
            };
        }

        // Other RFC 3986 schemes (e.g., `file:///...`, `vux://...`, `urn:...`)
        if after_colon.is_empty() || after_colon.bytes().any(|b| b.is_ascii_whitespace()) {
            return BaseUriValidation {
                valid: false,
                scheme,
                canonical_href: String::new(),
                target: target_canonical,
                target_valid,
                error: Some(String::from("empty or whitespace-containing scheme payload")),
            };
        }
        return BaseUriValidation {
            valid: target_valid,
            scheme: scheme.clone(),
            canonical_href: format!("{scheme}:{after_colon}"),
            target: target_canonical,
            target_valid,
            error: target_err,
        };
    }

    // Protocol-relative or relative path URI
    if trimmed.bytes().any(|b| b.is_ascii_whitespace()) {
        return BaseUriValidation {
            valid: false,
            scheme: String::from("invalid"),
            canonical_href: String::new(),
            target: target_canonical,
            target_valid,
            error: Some(String::from("unescaped whitespace in relative base URI")),
        };
    }
    if let Some(rest) = trimmed.strip_prefix("//") {
        let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        if let Err(reason) = validate_authority(&rest[..auth_end]) {
            return BaseUriValidation {
                valid: false,
                scheme: String::from("invalid"),
                canonical_href: String::new(),
                target: target_canonical,
                target_valid,
                error: Some(String::from(reason)),
            };
        }
    }

    BaseUriValidation {
        valid: target_valid,
        scheme: String::from("relative"),
        canonical_href: String::from(trimmed),
        target: target_canonical,
        target_valid,
        error: target_err,
    }
}

/// Deterministically resolves a relative URI reference against a validated `<base href>`.
pub fn resolve_uri_against_base(base_href: &str, relative: &str) -> Result<String, VuxError> {
    let base_check = validate_base_attributes(Some(base_href), None);
    if !base_check.valid {
        return Err(VuxError::InvalidFormat);
    }
    let rel = relative.trim();
    if rel.is_empty() {
        return Ok(base_check.canonical_href);
    }
    let rel_delim = rel.find(['/', '?', '#']).unwrap_or(rel.len());
    if let Some(c) = rel[..rel_delim].find(':')
        && is_valid_uri_scheme(&rel[..c])
    {
        return Ok(String::from(rel));
    }
    let base = base_check.canonical_href.as_str();
    if base.is_empty() {
        return Ok(String::from(rel));
    }
    if rel.starts_with('/') {
        if let Some(scheme_pos) = base.find("://") {
            let after = &base[scheme_pos + 3..];
            let auth_end = after.find('/').unwrap_or(after.len());
            return Ok(format!("{}{rel}", &base[..scheme_pos + 3 + auth_end]));
        }
        return Ok(String::from(rel));
    }
    let base_no_q = base.split(['?', '#']).next().unwrap_or(base);
    let prefix = match base_no_q.rfind('/') {
        Some(idx) => &base_no_q[..=idx],
        None => "",
    };
    Ok(format!("{prefix}{rel}"))
}

/// Instantiates an inert `<template>` DAG blueprint onto `host_id` strictly iteratively,
/// enforcing cycle detection (`Err(VuxError::CyclicReference)`) and nesting cap
/// (`Err(VuxError::MaxNestingExceeded { limit: 16 })`) while sharing immutable equation-DAG hashes.
pub fn instantiate_template(
    template_id: NodeId,
    host_id: NodeId,
    ctx: &mut CompileCtx<'_>,
) -> Result<TemplateInstanceReceipt, VuxError> {
    let Some(tpl_node) = ctx.dom.get(template_id) else {
        return Err(VuxError::InvalidFormat);
    };
    if tpl_node.html_tag() != Some(HtmlTag::Template) {
        return Err(VuxError::InvalidFormat);
    }

    detect_template_slot_cycles(ctx.dom, template_id)?;

    let (dag_sha256_hex, descendant_count, slot_names) = compute_subtree_dag_hash(ctx.dom, template_id);
    let mut slot_bindings: BTreeMap<String, Vec<NodeId>> = BTreeMap::new();
    for name in &slot_names {
        let assigned = find_assigned_light_dom_nodes(ctx.dom, host_id, name);
        slot_bindings.insert(name.clone(), assigned);
    }

    // Emit an immutable instantiation record attached to host semantics without mutating the inert template
    let lbox = ctx.layout_box(host_id);
    let mut attrs = BTreeMap::new();
    attrs.insert(String::from("vux:instantiated_from"), format!("{}", template_id.0));
    attrs.insert(String::from("vux:template_dag_sha256"), dag_sha256_hex.clone());
    attrs.insert(
        String::from("vux:template_descendant_count"),
        format!("{descendant_count}"),
    );
    attrs.insert(
        String::from("vux:template_slot_count"),
        format!("{}", slot_bindings.len()),
    );

    let rec = SemanticElementRecord {
        node_id: host_id,
        parent_id: ctx.dom.get(host_id).and_then(|n| n.parent),
        kind: VuxElementKind::Html(HtmlTag::Template),
        raw_tag: String::from("template-instance"),
        flags: InteractiveApiFlag::NONE,
        bounds_3d: lbox.aabb(),
        z_layer: lbox.z,
        boundary_equation: format!(
            "DAG_instance(host={}, tpl={}) sharing immutable hash {}",
            host_id.0,
            template_id.0,
            &dag_sha256_hex[..16]
        ),
        sdf_equation: String::from("f_inst(p) = f_dag(T_host^-1(p)) [zero-copy shared equation DAG]"),
        depth_equation: format!("z_inst = {:.2} + dz_slot", lbox.z),
        kinematics_equation: String::from(
            "Static blueprint instance (cycle-guarded immutable DAG sharing)",
        ),
        attributes: attrs,
        text_content: String::new(),
        primitive_range: (ctx.primitives.len() as u32, 0),
        glyph_run_range: (ctx.glyph_runs.len() as u32, 0),
    };
    ctx.emit_semantic_record(rec);

    Ok(TemplateInstanceReceipt {
        template_id,
        host_id,
        dag_sha256_hex,
        descendant_count,
        slot_bindings,
    })
}

/// Applies `T-API-01` `is="..."` customized built-in validation, elevated 3D overlay geometry,
/// and author spring-damper kinematics onto `node`.
///
/// Invalid non-hyphenated `is="..."` values degrade safely to standard element fallback while
/// emitting a deterministic `VuxDiagnostic` (`DIAG_INVALID_CUSTOM_ELEMENT_NAME`).
pub fn apply_customized_builtin_is(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<Option<CustomizedBuiltinOverlay>, VuxError> {
    let Some(raw_is) = node.attr("is") else {
        return Ok(None);
    };
    let is_name = raw_is.trim();
    if is_name.is_empty() {
        ctx.emit_diagnostic(
            VuxWarningCode::UnsupportedCssProperty,
            node.id,
            DIAG_INVALID_CUSTOM_ELEMENT_NAME,
            0.0,
        );
        return Ok(Some(CustomizedBuiltinOverlay {
            is_name: String::new(),
            valid: false,
            spring_attached: false,
            overlay_prim_id: None,
        }));
    }

    if !is_valid_custom_element_name(is_name) {
        ctx.emit_diagnostic(
            VuxWarningCode::UnsupportedCssProperty,
            node.id,
            DIAG_INVALID_CUSTOM_ELEMENT_NAME,
            is_name.len() as f64,
        );
        return Ok(Some(CustomizedBuiltinOverlay {
            is_name: String::from(is_name),
            valid: false,
            spring_attached: false,
            overlay_prim_id: None,
        }));
    }

    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let kind = resolve_element_kind(node);
    let flags = node
        .interactive_flags()
        .union(InteractiveApiFlag::IS_CUSTOMIZED_BUILTIN);

    // Attach author spring-damper state machine (critically damped default for non-negativity).
    let (omega0, zeta) = parse_custom_spring_params(node);
    let spring_params = SpringParams {
        omega0,
        zeta,
        eps_pos: 1.0e-4,
        eps_vel: 1.0e-4,
    };
    let prev_disabled = ctx
        .interactive_states
        .get(&node.id.0)
        .is_some_and(|st| st.disabled);
    let init_state = SpringState::new(Vec3::new(0.0, 0.0, CUSTOM_EXT_Z_STEP), Vec3::ZERO);
    let spring_rec = ctx.emit_spring_state(
        node.id,
        kind,
        flags,
        spring_params,
        init_state,
        CUSTOM_EXT_Z_STEP,
    )?;
    if prev_disabled
        && let Some(st) = ctx.interactive_states.get_mut(&node.id.0)
    {
        st.disabled = true;
    }

    let mut overlay_prim_id = None;
    if can_emit_optical(ctx) && lbox.visible && lbox.width > 0.0 && lbox.height > 0.0 {
        let base_front_z = if node.html_tag() == Some(HtmlTag::AutonomousCustomElement) {
            lbox.z + lbox.depth.max(4.0) + CONTROL_Z_BIAS
        } else {
            lbox.front_z()
        };
        let hz = 0.15;
        let z_ext = base_front_z + CUSTOM_EXT_Z_STEP + spring_rec.spring_current.pos.z.max(0.0);
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let cr = style.border_radius.max(4.0).min(hx.min(hy));
        let br = (0.25 * cr).min(hz);
        let accent = OklchColor::new(0.74, 0.14, 4.15, 0.92);
        let fill = OklchColor::new(0.30, 0.05, 4.15, 0.14);
        let mat = CompileCtx::solid_material(fill, accent, 1.25, br);
        let pid = ctx.emit_extruded_rounded_rect(
            node.id,
            Vec3::new(lbox.x + hx, lbox.y + hy, z_ext),
            [hx, hy],
            cr,
            hz,
            br,
            style.transform,
            mat,
        )?;
        overlay_prim_id = Some(pid);
    }

    Ok(Some(CustomizedBuiltinOverlay {
        is_name: String::from(is_name),
        valid: true,
        spring_attached: true,
        overlay_prim_id,
    }))
}

// ============================================================================
// T-HTML-W1-001: <html>
// ============================================================================

fn compile_html(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let vp_w = ctx.viewport.width as f64;
    let vp_h = ctx.viewport.height as f64;
    let w = if lbox.width > 0.0 { lbox.width } else { vp_w };
    let h = if lbox.height > 0.0 { lbox.height } else { vp_h };
    let hx = 0.5 * w;
    let hy = 0.5 * h;
    let cx = lbox.x + hx;
    let cy = lbox.y + hy;

    if can_emit_optical(ctx) && lbox.visible && w > 0.0 && h > 0.0 {
        let root_fill = if style.background.a > 0.01 {
            style.background
        } else {
            OklchColor::new(0.14, 0.015, 4.5, 1.0)
        };
        let frame_stroke = if style.border_width > 0.0 {
            style.border_color
        } else {
            OklchColor::new(0.45, 0.04, 4.4, 0.85)
        };
        let stroke_w = style.border_width.max(1.0);
        let cr = style.border_radius.clamp(0.0, hx.min(hy));
        let br = (0.25 * cr).min(ROOT_SLAB_HALF_DEPTH_Z);
        let mut mat = CompileCtx::solid_material(root_fill, frame_stroke, stroke_w, br);
        mat.zero_thickness_cull = false;

        ctx.emit_extruded_rounded_rect(
            node.id,
            Vec3::new(cx, cy, BASE_Z),
            [hx, hy],
            cr,
            ROOT_SLAB_HALF_DEPTH_Z,
            br,
            Transform3D::IDENTITY,
            mat,
        )?;
    }

    let is_overlay = apply_customized_builtin_is(node, ctx)?;

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "T_root = I_4; B_root(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w); frustum [0,{:.0}]x[0,{:.0}]x[0.25,10000.0]",
        lbox.x,
        lbox.y,
        BASE_Z,
        w,
        h,
        2.0 * ROOT_SLAB_HALF_DEPTH_Z,
        vp_w,
        vp_h
    );
    let sdf_eq = format!(
        "f_slab(p - ({:.2},{:.2},{:.2}); ({:.2},{:.2}), r_xy={:.2}, eps_z={:.2}, r_b=0.00)",
        cx,
        cy,
        BASE_Z,
        hx,
        hy,
        style.border_radius.clamp(0.0, hx.min(hy)),
        ROOT_SLAB_HALF_DEPTH_Z
    );
    let depth_eq = format!(
        "z_root = BASE_Z = {:.2} (T_3D^static root frame)",
        BASE_Z
    );

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Html),
        LayoutBox3D {
            x: lbox.x,
            y: lbox.y,
            z: BASE_Z,
            width: w,
            height: h,
            depth: 2.0 * ROOT_SLAB_HALF_DEPTH_Z,
            content_rect: [lbox.x, lbox.y, w, h],
            visible: lbox.visible,
        },
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "Static root container (no spring; viewport resize triggers deterministic re-layout)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.attributes.insert(
        String::from("vux:viewport"),
        format!(
            "{}x{}@{:.2}",
            ctx.viewport.width, ctx.viewport.height, ctx.viewport.dpi_scale
        ),
    );
    rec.attributes.insert(
        String::from("vux:lang"),
        String::from(node.attr("lang").unwrap_or("und")),
    );
    rec.attributes.insert(
        String::from("vux:dir"),
        String::from(node.attr("dir").unwrap_or("auto")),
    );
    attach_is_metadata(&mut rec.attributes, is_overlay.as_ref());
    ctx.emit_semantic_record(rec);

    let doc_title = find_first_nonempty_title(ctx.dom);
    ctx.emit_aria_node(VuxAriaNode {
        dom_node_id: node.id,
        role: "document",
        name: doc_title,
        value: String::new(),
        states: AriaStates::default(),
        bounds_3d: Aabb3D {
            min: Vec3::new(lbox.x, lbox.y, BASE_Z - ROOT_SLAB_HALF_DEPTH_Z),
            max: Vec3::new(lbox.x + w, lbox.y + h, BASE_Z + ROOT_SLAB_HALF_DEPTH_Z),
        },
        tab_index: None,
        live_region: None,
        is_password_masked: false,
        wcag_contrast: None,
        children: Vec::new(),
    });

    Ok(ChildControl::Descend)
}

// ============================================================================
// T-HTML-W1-002: <head>
// ============================================================================

fn compile_head(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let mut meta_count = 0usize;
    let mut link_count = 0usize;
    let mut style_count = 0usize;
    let mut script_count = 0usize;
    let mut base_count = 0usize;
    let mut title_count = 0usize;
    let mut template_count = 0usize;

    // Iteratively compile metadata children inside `<head>` while returning `SkipChildren`
    // so stray visual content inside `<head>` never leaks into the main 3D scene.
    let mut child_stack: Vec<NodeId> = Vec::with_capacity(node.children.len());
    for &cid in node.children.iter().rev() {
        child_stack.push(cid);
    }

    while let Some(cid) = child_stack.pop() {
        let Some(child) = ctx.dom.get(cid) else {
            continue;
        };
        let Some(child_tag) = child.html_tag() else {
            continue;
        };
        match child_tag {
            HtmlTag::Title => {
                title_count += 1;
                let _ = compile_title(child, ctx)?;
            }
            HtmlTag::Base => {
                base_count += 1;
                let _ = compile_base(child, ctx)?;
            }
            HtmlTag::Link => {
                link_count += 1;
                let _ = compile_link(child, ctx)?;
            }
            HtmlTag::Meta => {
                meta_count += 1;
                let _ = compile_meta(child, ctx)?;
            }
            HtmlTag::Style => {
                style_count += 1;
                let _ = compile_style(child, ctx)?;
            }
            HtmlTag::Script => {
                script_count += 1;
                let _ = compile_script(child, ctx)?;
            }
            HtmlTag::Template => {
                template_count += 1;
                let _ = compile_template(child, ctx)?;
            }
            HtmlTag::Noscript => {
                let ctrl = compile_noscript(child, ctx)?;
                if ctrl == ChildControl::Descend {
                    // In `<head>`, `<noscript>` when scripting disabled may contain `<link>`/`<meta>`/`<style>`
                    for &grand in child.children.iter().rev() {
                        child_stack.push(grand);
                    }
                }
            }
            _ => {}
        }
    }

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Head),
        LayoutBox3D::default(),
        ElementEquations {
            boundary: "G_EQ = empty (non-visual document metadata graph node)",
            sdf: "f_head(p) = +Inf (empty geometric support)",
            depth: "z = empty (excluded from 3D BSP spatial planes)",
            kinematics: "Static metadata container (no spring)",
        },
        (prim_start, 0),
        (run_start, 0),
    );
    rec.attributes
        .insert(String::from("vux:meta_count"), format!("{meta_count}"));
    rec.attributes
        .insert(String::from("vux:link_count"), format!("{link_count}"));
    rec.attributes
        .insert(String::from("vux:style_count"), format!("{style_count}"));
    rec.attributes
        .insert(String::from("vux:script_count"), format!("{script_count}"));
    rec.attributes
        .insert(String::from("vux:base_count"), format!("{base_count}"));
    rec.attributes
        .insert(String::from("vux:title_count"), format!("{title_count}"));
    rec.attributes.insert(
        String::from("vux:template_count"),
        format!("{template_count}"),
    );
    ctx.emit_semantic_record(rec);
    emit_hidden_aria_node(ctx, node.id);

    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// T-HTML-W1-003: <title>
// ============================================================================

fn compile_title(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let raw_title = ctx.dom.collect_text_content(node.id);
    let title_text = collapse_ascii_whitespace(&raw_title);

    let already_has_hud_title = ctx.semantic_nodes.iter().any(|r| {
        r.kind == VuxElementKind::Html(HtmlTag::Title)
            && r.attributes.get("vux:hud_chrome_emitted").map(String::as_str) == Some("true")
    });

    let mut hud_emitted = false;
    let mut hud_plate_box = LayoutBox3D::default();
    let mut z_hud = 0.0f64;

    // Non-empty `<title>` renders a floating 3D HUD bezel/title plate in `top_layer_primitives`
    // plus an analytical `vux-font` glyph run, while keeping main-scene `ctx.primitives` at 0.
    if !title_text.is_empty() && !already_has_hud_title && can_emit_optical(ctx) {
        let vp_w = ctx.viewport.width as f64;
        let vp_h = ctx.viewport.height as f64;
        let font_size = 13.0_f64.min((vp_h * 0.25).max(5.0));
        let plate_h = (font_size * 1.85).min(vp_h * 0.5).max(1.0);
        let char_count = title_text.chars().count().max(1) as f64;
        let est_text_w = char_count * font_size * 0.62;
        let desired_w = est_text_w + 24.0;
        let min_w = 48.0_f64.min(vp_w);
        let max_w = (vp_w - 16.0).max(min_w).min(vp_w);
        let plate_w = desired_w.clamp(min_w, max_w);

        let hx = 0.5 * plate_w;
        let hy = 0.5 * plate_h;
        let cx = 0.5 * vp_w;
        let margin_top = 6.0_f64.min(0.25 * (vp_h - plate_h).max(0.0));
        let cy = (vp_h - hy - margin_top).clamp(hy, (vp_h - hy).max(hy));
        let hz: f64 = 1.5;
        let cr = (0.35 * plate_h).clamp(0.0, hx.min(hy));
        let br = (0.25 * cr).clamp(0.0, hz.min(cr));
        z_hud = ctx.z_allocator.alloc_top_layer_z();

        let plate_fill = OklchColor::new(0.20, 0.025, 4.5, 0.92);
        let plate_stroke = OklchColor::new(0.72, 0.10, 3.8, 1.0);
        let mat = CompileCtx::solid_material(plate_fill, plate_stroke, 1.2, br);
        let plate_aabb = Aabb3D {
            min: Vec3::new(cx - hx, cy - hy, z_hud - hz),
            max: Vec3::new(cx + hx, cy + hy, z_hud + hz),
        };
        ctx.emit_top_layer_primitive(
            node.id,
            PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(cx, cy, z_hud),
                half_extents_xy: [hx, hy],
                corner_radius: cr,
                half_depth_z: hz,
                bevel_radius: br,
            },
            Transform3D::IDENTITY,
            plate_aabb,
            mat,
        );

        let mode = match ctx.display_class {
            DisplayClass::Class0BrailleTty | DisplayClass::Class1AMono1Bit => {
                FontMode::Mode1MinkowskiStroke
            }
            DisplayClass::Class1BRgbRaster
            | DisplayClass::Class2Vector
            | DisplayClass::Class3GpuSdf => FontMode::Mode2MultiMasterClosed,
        };
        let font_style = FontStyle {
            size_em: font_size,
            weight: 600,
            slant_rad: 0.0,
            extrude_depth: 0.0,
            tracking: 0.0,
            mode,
            direction: TextDirection::Auto,
        };
        let text_x = (cx - 0.5 * est_text_w).max(cx - hx + 6.0);
        let text_y = cy - 0.30 * font_size;
        let text_origin = Vec3::new(text_x, text_y, z_hud + hz + TEXT_Z_BIAS);
        let title_color = OklchColor::new(0.96, 0.015, 3.8, 1.0);
        let _ = ctx.emit_text_run(node.id, &title_text, text_origin, font_style, title_color)?;

        hud_emitted = true;
        hud_plate_box = LayoutBox3D {
            x: cx - hx,
            y: cy - hy,
            z: z_hud - hz,
            width: plate_w,
            height: plate_h,
            depth: 2.0 * hz,
            content_rect: [cx - hx + 6.0, cy - hy + 2.0, (plate_w - 12.0).max(0.0), (plate_h - 4.0).max(0.0)],
            visible: true,
        };
    }

    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let (boundary_eq, sdf_eq, depth_eq) = if hud_emitted {
        (
            format!(
                "HUD_bezel B_title(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w); main scene G_EQ = empty",
                hud_plate_box.x,
                hud_plate_box.y,
                z_hud,
                hud_plate_box.width,
                hud_plate_box.height,
                hud_plate_box.depth
            ),
            format!(
                "f_title_hud(p) = min(f_slab(p - c_hud; ({:.2},{:.2}), r_xy, 1.50, r_b), f_glyph(p; s_chr, 600, 0, 0)); main scene +Inf",
                0.5 * hud_plate_box.width,
                0.5 * hud_plate_box.height
            ),
            format!(
                "z_main = empty; z_hud = {:.2} (Top-Layer window-chrome bezel), z_glyph = {:.2}",
                z_hud,
                z_hud + 1.5 + TEXT_Z_BIAS
            ),
        )
    } else {
        (
            String::from("G_EQ = empty (non-visual or empty <title>)"),
            String::from("f_title(p) = +Inf (empty geometric support)"),
            String::from("z = empty"),
        )
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Title),
        hud_plate_box,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "Static text sink (no spring; updates document.title atomically on mutation)",
        },
        (prim_start, 0),
        (run_start, run_len),
    );
    rec.text_content = title_text.clone();
    rec.attributes.insert(
        String::from("vux:title_empty"),
        String::from(if title_text.is_empty() { "true" } else { "false" }),
    );
    rec.attributes.insert(
        String::from("vux:hud_chrome_emitted"),
        String::from(if hud_emitted { "true" } else { "false" }),
    );
    ctx.emit_semantic_record(rec);

    ctx.emit_aria_node(VuxAriaNode {
        dom_node_id: node.id,
        role: "document",
        name: title_text.clone(),
        value: title_text,
        states: AriaStates {
            hidden: !hud_emitted,
            ..AriaStates::default()
        },
        bounds_3d: hud_plate_box.aabb(),
        tab_index: None,
        live_region: None,
        is_password_masked: false,
        wcag_contrast: None,
        children: Vec::new(),
    });

    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// T-HTML-W1-004: <base>
// ============================================================================

fn compile_base(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let href_attr = node.attr("href");
    let target_attr = node.attr("target");
    let validation = validate_base_attributes(href_attr, target_attr);

    let prior_href_exists = ctx.semantic_nodes.iter().any(|r| {
        r.kind == VuxElementKind::Html(HtmlTag::Base)
            && r.attributes
                .get("vux:base_has_effective_href")
                .map(String::as_str)
                == Some("true")
    });
    let prior_target_exists = ctx.semantic_nodes.iter().any(|r| {
        r.kind == VuxElementKind::Html(HtmlTag::Base)
            && r.attributes
                .get("vux:base_has_effective_target")
                .map(String::as_str)
                == Some("true")
    });

    let effective_href = href_attr.is_some() && validation.valid && !prior_href_exists;
    let effective_target = target_attr.is_some() && validation.target_valid && !prior_target_exists;

    if !validation.valid {
        ctx.emit_diagnostic(
            VuxWarningCode::UnsupportedCssProperty,
            node.id,
            DIAG_MALFORMED_BASE_URI,
            href_attr.map_or(0.0, |s| s.len() as f64),
        );
    } else if (href_attr.is_some() && prior_href_exists)
        || (target_attr.is_some() && prior_target_exists)
    {
        ctx.emit_diagnostic(
            VuxWarningCode::UnsupportedCssProperty,
            node.id,
            DIAG_DUPLICATE_BASE_IGNORED,
            1.0,
        );
    }

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Base),
        LayoutBox3D::default(),
        ElementEquations {
            boundary: "G_EQ = empty (non-visual URI resolution anchor)",
            sdf: "f_base(p) = +Inf (empty geometric support)",
            depth: "z = empty (excluded from 3D BSP)",
            kinematics: "Static immutable context binding (no spring)",
        },
        (prim_start, 0),
        (run_start, 0),
    );
    rec.attributes.insert(
        String::from("vux:base_valid"),
        String::from(if validation.valid { "true" } else { "false" }),
    );
    rec.attributes
        .insert(String::from("vux:base_scheme"), validation.scheme);
    rec.attributes.insert(
        String::from("vux:base_href_canonical"),
        if effective_href {
            validation.canonical_href
        } else {
            String::new()
        },
    );
    rec.attributes
        .insert(String::from("vux:base_target"), validation.target);
    rec.attributes.insert(
        String::from("vux:base_has_effective_href"),
        String::from(if effective_href { "true" } else { "false" }),
    );
    rec.attributes.insert(
        String::from("vux:base_has_effective_target"),
        String::from(if effective_target { "true" } else { "false" }),
    );
    if let Some(err) = validation.error {
        rec.attributes.insert(String::from("vux:base_error"), err);
    }
    ctx.emit_semantic_record(rec);
    emit_hidden_aria_node(ctx, node.id);

    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// T-HTML-W1-005: <link>
// ============================================================================

fn compile_link(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let rel_raw = node.attr("rel").unwrap_or("").trim();
    let rel_lower = ascii_lower(rel_raw);
    let href = node.attr("href").unwrap_or("").trim();
    let media = node.attr("media").unwrap_or("all").trim();

    let mut rel_tokens: Vec<&str> = rel_lower.split_ascii_whitespace().collect();
    rel_tokens.sort_unstable();
    rel_tokens.dedup();

    let (link_kind, asset_format) = if rel_tokens.contains(&"stylesheet") {
        ("stylesheet", "vux-css-3d")
    } else if rel_tokens.contains(&"icon") || rel_tokens.contains(&"apple-touch-icon") {
        ("vux-image-icon", ".vux-img")
    } else if rel_tokens
        .iter()
        .any(|t| matches!(*t, "preload" | "modulepreload" | "prefetch" | "preconnect" | "dns-prefetch"))
    {
        ("resource-hint", "offline-hint")
    } else if rel_tokens
        .iter()
        .any(|t| matches!(*t, "canonical" | "alternate" | "manifest" | "license" | "author"))
    {
        ("document-relation", "semantic-rel")
    } else {
        ("generic", "none")
    };

    let fingerprint_input = format!("link|{}|{}|{}", rel_tokens.join(" "), href, media);
    let resource_hash = sha256_hex(fingerprint_input.as_bytes());

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Link),
        LayoutBox3D::default(),
        ElementEquations {
            boundary: "G_EQ = empty (non-visual offline resource descriptor)",
            sdf: "f_link(p) = +Inf (empty geometric support)",
            depth: "z = empty (excluded from 3D BSP)",
            kinematics: "Static link loader (offline deterministic registry, zero raster fetch)",
        },
        (prim_start, 0),
        (run_start, 0),
    );
    rec.attributes
        .insert(String::from("vux:link_kind"), String::from(link_kind));
    rec.attributes
        .insert(String::from("vux:asset_format"), String::from(asset_format));
    rec.attributes
        .insert(String::from("vux:zero_raster_fetch"), String::from("true"));
    rec.attributes
        .insert(String::from("vux:resource_sha256"), resource_hash);
    if link_kind == "stylesheet" {
        rec.attributes
            .insert(String::from("vux:css_cascade_bound"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    emit_hidden_aria_node(ctx, node.id);

    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// T-HTML-W1-006: <meta>
// ============================================================================

fn compile_meta(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Meta),
        LayoutBox3D::default(),
        ElementEquations {
            boundary: "G_EQ = empty (non-visual pragma/metadata tuple)",
            sdf: "f_meta(p) = +Inf (empty geometric support)",
            depth: "z = empty (excluded from 3D BSP)",
            kinematics: "Static configuration directive (no spring)",
        },
        (prim_start, 0),
        (run_start, 0),
    );

    if let Some(charset) = node.attr("charset") {
        rec.attributes
            .insert(String::from("vux:meta_kind"), String::from("charset"));
        rec.attributes.insert(
            String::from("vux:charset_normalized"),
            ascii_lower(charset.trim()),
        );
    } else if let Some(http_equiv) = node.attr("http-equiv") {
        rec.attributes
            .insert(String::from("vux:meta_kind"), String::from("pragma"));
        rec.attributes.insert(
            String::from("vux:pragma_directive"),
            ascii_lower(http_equiv.trim()),
        );
    } else if let Some(name) = node.attr("name") {
        let lower_name = ascii_lower(name.trim());
        let content = node.attr("content").unwrap_or("").trim();
        match lower_name.as_str() {
            "viewport" => {
                rec.attributes
                    .insert(String::from("vux:meta_kind"), String::from("viewport"));
                parse_viewport_meta_content(content, node.id, ctx, &mut rec.attributes);
            }
            "color-scheme" => {
                rec.attributes
                    .insert(String::from("vux:meta_kind"), String::from("color-scheme"));
                let polarity = parse_color_scheme_polarity(content);
                rec.attributes
                    .insert(String::from("vux:oklch_polarity"), String::from(polarity));
            }
            "theme-color" => {
                rec.attributes
                    .insert(String::from("vux:meta_kind"), String::from("theme-color"));
                if let Some(c) = parse_css_color(content) {
                    rec.attributes.insert(
                        String::from("vux:theme_oklch"),
                        format!("oklch({:.4} {:.4} {:.4} / {:.4})", c.l, c.c, c.h, c.a),
                    );
                }
            }
            _ => {
                rec.attributes.insert(
                    String::from("vux:meta_kind"),
                    String::from("document-metadata"),
                );
            }
        }
    } else {
        rec.attributes
            .insert(String::from("vux:meta_kind"), String::from("generic"));
    }

    ctx.emit_semantic_record(rec);
    emit_hidden_aria_node(ctx, node.id);

    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// T-HTML-W1-007: <style>
// ============================================================================

fn compile_style(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let css_src = ctx.dom.collect_text_content(node.id);
    let rule_count = count_css_rule_blocks(&css_src);
    let css_hash = sha256_hex(css_src.as_bytes());
    let media = node.attr("media").unwrap_or("all").trim();

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Style),
        LayoutBox3D::default(),
        ElementEquations {
            boundary: "G_EQ = empty (non-visual VUX-CSS-3D constraint sheet)",
            sdf: "f_style(p) = +Inf (empty geometric support; modulates target primitive SDF parameters)",
            depth: "z = empty (excluded from 3D BSP)",
            kinematics: "Static cascade update (style mutations trigger deterministic re-solve of affected RenderPrimitive params)",
        },
        (prim_start, 0),
        (run_start, 0),
    );
    rec.text_content = css_src.clone();
    rec.attributes.insert(
        String::from("vux:css_cascade_engine"),
        String::from("VUX-CSS-3D"),
    );
    rec.attributes
        .insert(String::from("vux:css_rule_count"), format!("{rule_count}"));
    rec.attributes
        .insert(String::from("vux:css_bytes"), format!("{}", css_src.len()));
    rec.attributes
        .insert(String::from("vux:css_media"), String::from(media));
    rec.attributes
        .insert(String::from("vux:css_sha256"), css_hash);
    rec.attributes.insert(
        String::from("vux:document_stylesheet_rules_total"),
        format!("{}", ctx.dom.stylesheet_rules.len()),
    );
    ctx.emit_semantic_record(rec);
    emit_hidden_aria_node(ctx, node.id);

    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// T-HTML-W1-008: <script>
// ============================================================================

fn compile_script(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let raw_src = ctx.dom.collect_text_content(node.id);
    let src_attr = node.attr("src").unwrap_or("").trim();
    let type_raw = node.attr("type").unwrap_or("").trim();
    let type_lower = ascii_lower(type_raw);

    let script_mode = if type_lower.is_empty()
        || type_lower == "text/javascript"
        || type_lower == "application/javascript"
    {
        "classic"
    } else if type_lower == "module" {
        "module"
    } else if type_lower == "importmap" {
        "importmap"
    } else if type_lower == "application/vux-fsm+json" || type_lower == "text/vux-tick" {
        "vux-declarative"
    } else {
        "data-block"
    };

    // Pure static lexical inspection — ZERO execution of arbitrary untrusted code!
    let untrusted_sink = contains_untrusted_script_sink(&raw_src);
    if untrusted_sink {
        ctx.emit_diagnostic(
            VuxWarningCode::UnsupportedCssProperty,
            node.id,
            DIAG_UNTRUSTED_SCRIPT_SINK,
            raw_src.len() as f64,
        );
    }

    let declarative_ticks = count_declarative_tick_directives(&raw_src);
    let tick_phase: u64 = if ctx.time_sec >= 0.0 {
        (ctx.time_sec * 60.0) as u64
    } else {
        0
    };
    let digest_input = format!("script|{script_mode}|{src_attr}|{raw_src}");
    let script_sha256 = sha256_hex(digest_input.as_bytes());

    let kin_eq = format!(
        "Deterministic headless event-tick FSM: s(k+1) = T_tick(s(k), dt=1/60s) at phase k={tick_phase} (zero untrusted eval)"
    );

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Script),
        LayoutBox3D::default(),
        ElementEquations {
            boundary: "G_EQ = empty (non-visual sandboxed script descriptor)",
            sdf: "f_script(p) = +Inf (empty geometric support)",
            depth: "z = empty (excluded from 3D BSP)",
            kinematics: &kin_eq,
        },
        (prim_start, 0),
        (run_start, 0),
    );
    rec.text_content = raw_src;
    rec.attributes
        .insert(String::from("vux:script_mode"), String::from(script_mode));
    rec.attributes.insert(
        String::from("vux:script_exec_policy"),
        String::from("sandboxed-headless-no-eval"),
    );
    rec.attributes.insert(
        String::from("vux:script_enabled"),
        String::from(if ctx.scripting_enabled { "true" } else { "false" }),
    );
    rec.attributes.insert(
        String::from("vux:script_async"),
        String::from(if node.has_attr("async") { "true" } else { "false" }),
    );
    rec.attributes.insert(
        String::from("vux:script_defer"),
        String::from(if node.has_attr("defer") { "true" } else { "false" }),
    );
    rec.attributes.insert(
        String::from("vux:headless_tick_phase"),
        format!("{tick_phase}"),
    );
    rec.attributes.insert(
        String::from("vux:headless_time_sec"),
        format!("{:.6}", ctx.time_sec),
    );
    rec.attributes.insert(
        String::from("vux:declarative_rule_count"),
        format!("{declarative_ticks}"),
    );
    rec.attributes.insert(
        String::from("vux:untrusted_sink_blocked"),
        String::from(if untrusted_sink { "true" } else { "false" }),
    );
    rec.attributes
        .insert(String::from("vux:script_sha256"), script_sha256);
    ctx.emit_semantic_record(rec);
    emit_hidden_aria_node(ctx, node.id);

    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// T-HTML-W1-009: <noscript>
// ============================================================================

fn compile_noscript(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if ctx.scripting_enabled {
        let mut rec = SemanticElementRecord::from_dom_node(
            node,
            VuxElementKind::Html(HtmlTag::Noscript),
            LayoutBox3D::default(),
            ElementEquations {
                boundary: "G_EQ = empty (scripting enabled; <noscript> inert)",
                sdf: "f_noscript(p) = +Inf (empty geometric support)",
                depth: "z = empty (excluded from 3D BSP)",
                kinematics: "Static conditional branch (scripts enabled -> SkipChildren)",
            },
            (prim_start, 0),
            (run_start, 0),
        );
        rec.attributes
            .insert(String::from("vux:noscript_active"), String::from("false"));
        rec.attributes
            .insert(String::from("vux:scripting_enabled"), String::from("true"));
        ctx.emit_semantic_record(rec);
        emit_hidden_aria_node(ctx, node.id);
        return Ok(ChildControl::SkipChildren);
    }

    // Scripts DISABLED: emit vectorized 3D fallback notice banner (when visible outside `<head>`)
    // and return `ChildControl::Descend` so child fallback elements compile cleanly!
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let mut banner_emitted = false;

    if can_emit_optical(ctx) && lbox.visible && lbox.width > 0.0 && lbox.height > 0.0 {
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let hz = (0.5 * lbox.depth).max(1.0);
        let cr = style.border_radius.max(6.0).min(hx.min(hy));
        let br = (0.25 * cr).min(hz);

        let notice_fill = if style.background.a > 0.01 {
            style.background
        } else {
            OklchColor::new(0.24, 0.05, 1.35, 0.92)
        };
        let notice_stroke = if style.border_width > 0.0 {
            style.border_color
        } else {
            OklchColor::new(0.76, 0.14, 1.35, 1.0)
        };
        let mat = CompileCtx::solid_material(notice_fill, notice_stroke, style.border_width.max(1.5), br);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [hx, hy],
            cr,
            hz,
            br,
            style.transform,
            mat,
        )?;

        // Left vertical analytical accent capsule signaling scripts-disabled notice
        if lbox.height >= 6.0 && lbox.width >= 12.0 {
            let cap_r = 2.0_f64.min(0.25 * lbox.height).min(0.1 * lbox.width);
            let pad_y = (4.0_f64).min(0.2 * lbox.height);
            let z_cap = lbox.front_z() + 0.10;
            let x_cap = lbox.x + cap_r + 3.0_f64.min(0.2 * lbox.width);
            let accent_mat = CompileCtx::solid_material(
                OklchColor::new(0.80, 0.16, 1.35, 1.0),
                OklchColor::new(0.80, 0.16, 1.35, 1.0),
                0.0,
                0.0,
            );
            ctx.emit_capsule(
                node.id,
                Vec3::new(x_cap, lbox.y + pad_y, z_cap),
                Vec3::new(x_cap, lbox.top() - pad_y, z_cap),
                cap_r,
                accent_mat,
            )?;
        }

        // If `<noscript>` has no child nodes/text at all, emit a vectorized default notice run via `vux-font`.
        let child_text = ctx.dom.collect_text_content(node.id);
        if node.children.is_empty() || child_text.trim().is_empty() {
            let font_style = ctx.font_style_from_computed(&style);
            let origin = Vec3::new(
                lbox.x + 12.0_f64.min(0.25 * lbox.width),
                lbox.y + 0.3 * lbox.height,
                lbox.front_z() + TEXT_Z_BIAS,
            );
            let _ = ctx.emit_text_run(
                node.id,
                "Scripting disabled",
                origin,
                font_style,
                OklchColor::new(0.95, 0.04, 1.35, 1.0),
            )?;
        }
        banner_emitted = true;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_noscript(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w) [active fallback notice container]",
        lbox.x, lbox.y, lbox.z, lbox.width, lbox.height, lbox.depth
    );
    let sdf_eq = format!(
        "f_noscript(p) = min(f_slab(p - c; ({:.2},{:.2}), r_xy, hz, r_b), f_cap(p; a_L, b_L, r_accent))",
        0.5 * lbox.width,
        0.5 * lbox.height
    );
    let depth_eq = format!("z_noscript = {:.2} (active scripts-disabled fallback plane)", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Noscript),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "Static conditional branch (scripts disabled -> Descend)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.attributes
        .insert(String::from("vux:noscript_active"), String::from("true"));
    rec.attributes
        .insert(String::from("vux:scripting_enabled"), String::from("false"));
    rec.attributes.insert(
        String::from("vux:notice_banner_emitted"),
        String::from(if banner_emitted { "true" } else { "false" }),
    );
    ctx.emit_semantic_record(rec);

    ctx.emit_aria_node(VuxAriaNode {
        dom_node_id: node.id,
        role: "region",
        name: String::from("Fallback notice"),
        value: String::new(),
        states: AriaStates {
            hidden: !lbox.visible,
            ..AriaStates::default()
        },
        bounds_3d: lbox.aabb(),
        tab_index: None,
        live_region: Some("polite"),
        is_password_masked: false,
        wcag_contrast: None,
        children: Vec::new(),
    });

    Ok(ChildControl::Descend)
}

// ============================================================================
// T-HTML-W1-010: <template>
// ============================================================================

fn compile_template(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    // Detect cyclic `<template id="a"><slot name="a"/></template>` or mutual cycles `a -> b -> a`
    detect_template_slot_cycles(ctx.dom, node.id)?;

    let (dag_hash, descendant_count, slot_names) = compute_subtree_dag_hash(ctx.dom, node.id);

    let boundary_eq = format!(
        "G_EQ = empty (inert immutable Equation-DAG fragment; sha256={})",
        &dag_hash[..16]
    );
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Template),
        LayoutBox3D::default(),
        ElementEquations {
            boundary: &boundary_eq,
            sdf: "f_template(p) = +Inf (inert blueprint until instantiated)",
            depth: "z = empty (excluded from 3D BSP until cloned)",
            kinematics: "Static blueprint (instantiation clones DOM semantics + shares immutable equation DAG; cycle-guarded)",
        },
        (prim_start, 0),
        (run_start, 0),
    );
    rec.attributes
        .insert(String::from("vux:template_inert"), String::from("true"));
    rec.attributes
        .insert(String::from("vux:template_dag_sha256"), dag_hash);
    rec.attributes.insert(
        String::from("vux:template_descendant_count"),
        format!("{descendant_count}"),
    );
    rec.attributes.insert(
        String::from("vux:template_slot_names"),
        slot_names.join(","),
    );
    if let Some(srm) = node.attr("shadowrootmode") {
        rec.attributes.insert(
            String::from("vux:declarative_shadow_root"),
            ascii_lower(srm.trim()),
        );
    }
    ctx.emit_semantic_record(rec);
    emit_hidden_aria_node(ctx, node.id);

    // Strictly inert: NEVER descend into `<template>` children during primary scene compilation!
    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// T-HTML-W1-011: <slot>
// ============================================================================

fn compile_slot(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let slot_name = node.attr("name").unwrap_or("").trim();

    // Guard 1: self-slotting cycle `<slot name="x" slot="x">`
    if !slot_name.is_empty() && node.attr("slot").map(str::trim) == Some(slot_name) {
        return Err(VuxError::CyclicReference);
    }

    // Guard 2: iterative ancestor scan for cyclic `<template id="x"><slot name="x"/>` or
    // duplicate-named nested `<slot name="x"><slot name="x"/>` and nesting depth cap <= 16.
    let mut slot_nesting_depth = 0usize;
    let mut cur_parent = node.parent;
    let mut guard_steps = 0usize;
    let max_steps = ctx.dom.nodes.len() + 1;
    let mut shadow_host_id: Option<NodeId> = None;

    while let Some(pid) = cur_parent {
        guard_steps += 1;
        if guard_steps > max_steps {
            return Err(VuxError::CyclicReference);
        }
        let Some(pnode) = ctx.dom.get(pid) else {
            break;
        };
        match pnode.html_tag() {
            Some(HtmlTag::Slot) => {
                slot_nesting_depth += 1;
                if slot_nesting_depth > MAX_TEMPLATE_SLOT_DEPTH {
                    return Err(VuxError::MaxNestingExceeded {
                        limit: MAX_TEMPLATE_SLOT_DEPTH as u16,
                    });
                }
                if !slot_name.is_empty() && pnode.attr("name").map(str::trim) == Some(slot_name) {
                    return Err(VuxError::CyclicReference);
                }
            }
            Some(HtmlTag::Template) => {
                if !slot_name.is_empty() && pnode.attr("id").map(str::trim) == Some(slot_name) {
                    return Err(VuxError::CyclicReference);
                }
            }
            Some(HtmlTag::AutonomousCustomElement) if shadow_host_id.is_none() => {
                shadow_host_id = Some(pid);
            }
            _ => {}
        }
        cur_parent = pnode.parent;
    }

    // Guard 3: if slot references a `<template id="slot_name">` that loops back to this slot
    if !slot_name.is_empty()
        && let Some(target_tpl) = ctx.dom.get_by_html_id(slot_name)
        && target_tpl.html_tag() == Some(HtmlTag::Template)
    {
        detect_template_slot_cycles(ctx.dom, target_tpl.id)?;
    }

    // Resolve assigned light-DOM children inside host element (or direct parent container)
    let lookup_host = shadow_host_id.or(node.parent);
    let assigned_nodes = match lookup_host {
        Some(hid) => find_assigned_light_dom_nodes_for_slot(ctx.dom, hid, node.id, slot_name, shadow_host_id.is_some()),
        None => Vec::new(),
    };
    let is_assigned = !assigned_nodes.is_empty();
    let mode_str = if is_assigned { "assigned" } else { "fallback" };

    // Compute immutable DAG hash over assigned light-DOM nodes (if assigned) or fallback children
    let dag_hash = if is_assigned {
        compute_nodes_dag_hash(ctx.dom, &assigned_nodes)
    } else {
        compute_subtree_dag_hash(ctx.dom, node.id).0
    };

    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let z_slot = lbox.z + SLOT_Z_STEP * ((slot_nesting_depth + 1) as f64);

    // Emit 3D shadow-tree projection aperture frame (`T_slot`) when visible on admissible viewport
    if can_emit_optical(ctx) && lbox.visible && lbox.width > 0.0 && lbox.height > 0.0 {
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let hz = (0.5 * lbox.depth).max(0.5);
        let cr = style.border_radius.max(4.0).min(hx.min(hy));
        let br = (0.25 * cr).min(hz);

        let (fill, stroke) = if is_assigned {
            (
                if style.background.a > 0.01 {
                    style.background
                } else {
                    OklchColor::new(0.22, 0.03, 3.6, 0.16)
                },
                OklchColor::new(0.70, 0.12, 3.6, 0.80),
            )
        } else {
            (
                if style.background.a > 0.01 {
                    style.background
                } else {
                    OklchColor::new(0.20, 0.025, 1.5, 0.12)
                },
                OklchColor::new(0.68, 0.09, 1.5, 0.72),
            )
        };
        let mat = CompileCtx::solid_material(fill, stroke, style.border_width.max(1.0), br);
        ctx.emit_extruded_rounded_rect(
            node.id,
            Vec3::new(lbox.x + hx, lbox.y + hy, z_slot),
            [hx, hy],
            cr,
            hz,
            br,
            style.transform,
            mat,
        )?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "T_slot(p) = I_3*p + ({:.2},{:.2},{:.2}); aperture B_slot(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w) [mode={}]",
        lbox.x, lbox.y, z_slot, lbox.x, lbox.y, z_slot, lbox.width, lbox.height, lbox.depth, mode_str
    );
    let sdf_eq = format!(
        "f_slot(p) = f_slab(T_slot^-1(p) - c; ({:.2},{:.2}), r_xy, hz, r_b)",
        0.5 * lbox.width,
        0.5 * lbox.height
    );
    let depth_eq = format!(
        "z_slot = {:.2} + {:.2}*{} = {:.2}",
        lbox.z,
        SLOT_Z_STEP,
        slot_nesting_depth + 1,
        z_slot
    );

    let assigned_ids_csv: String = assigned_nodes
        .iter()
        .enumerate()
        .map(|(i, id)| {
            if i == 0 {
                format!("{}", id.0)
            } else {
                format!(",{}", id.0)
            }
        })
        .collect();

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Slot),
        LayoutBox3D {
            z: z_slot,
            ..lbox
        },
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "Static projection routing (slot assignment changes trigger deterministic subtree re-layout)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.attributes.insert(
        String::from("vux:slot_name"),
        String::from(if slot_name.is_empty() {
            "default"
        } else {
            slot_name
        }),
    );
    rec.attributes
        .insert(String::from("vux:slot_mode"), String::from(mode_str));
    rec.attributes.insert(
        String::from("vux:slot_assigned_count"),
        format!("{}", assigned_nodes.len()),
    );
    rec.attributes
        .insert(String::from("vux:slot_assigned_ids"), assigned_ids_csv);
    rec.attributes.insert(
        String::from("vux:slot_fallback_child_count"),
        format!("{}", node.children.len()),
    );
    rec.attributes.insert(
        String::from("vux:slot_nesting_depth"),
        format!("{slot_nesting_depth}"),
    );
    rec.attributes
        .insert(String::from("vux:slot_dag_sha256"), dag_hash);
    ctx.emit_semantic_record(rec);

    // Table 3.1: ARIA `role="none"` (transparent semantic composition)
    ctx.emit_aria_node(VuxAriaNode {
        dom_node_id: node.id,
        role: "none",
        name: String::new(),
        value: String::new(),
        states: AriaStates::default(),
        bounds_3d: lbox.aabb(),
        tab_index: None,
        live_region: None,
        is_password_masked: false,
        wcag_contrast: None,
        children: Vec::new(),
    });

    // Render fallback children ONLY when no light-DOM nodes are assigned to this `<slot>`.
    if is_assigned {
        Ok(ChildControl::SkipChildren)
    } else {
        Ok(ChildControl::Descend)
    }
}

// ============================================================================
// T-HTML-W1-012: <autonomous-custom-element> (+ T-API-01 `is="..."`)
// ============================================================================

fn compile_autonomous_custom_element(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let raw_tag = node.raw_tag().unwrap_or("autonomous-custom-element");
    let raw_tag_lower = ascii_lower(raw_tag);
    let tag_valid = is_valid_custom_element_name(&raw_tag_lower);

    if !tag_valid {
        ctx.emit_diagnostic(
            VuxWarningCode::UnsupportedCssProperty,
            node.id,
            DIAG_INVALID_CUSTOM_ELEMENT_NAME,
            raw_tag.len() as f64,
        );
    }

    // Author-bound spring-damper kinematics (`(omega0, zeta)`, default critically damped `zeta = 1.0`).
    let (omega0, zeta) = parse_custom_spring_params(node);
    let spring_params = SpringParams {
        omega0,
        zeta,
        eps_pos: 1.0e-4,
        eps_vel: 1.0e-4,
    };
    let z_lift_init = if tag_valid { CONTROL_Z_BIAS } else { 0.0 };
    let spring_rec = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::AutonomousCustomElement),
        node.interactive_flags(),
        spring_params,
        SpringState::new(Vec3::new(0.0, 0.0, z_lift_init), Vec3::ZERO),
        z_lift_init,
    )?;

    let z_spring_delta = spring_rec.spring_current.pos.z.max(0.0);

    // Emit 3D beveled card + custom tag badge + analytical `vux-font` tag label
    let mut badge_emitted = false;
    let mut badge_label = String::new();

    if can_emit_optical(ctx) && lbox.visible && lbox.width > 0.0 && lbox.height > 0.0 {
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let hz = (0.5 * lbox.depth).max(2.0);
        let cr = if style.border_radius > 0.0 {
            style.border_radius
        } else if tag_valid {
            8.0
        } else {
            0.0
        }
        .clamp(0.0, hx.min(hy));
        let br = if tag_valid {
            (0.25 * cr).max(0.5_f64.min(hz).min(cr)).clamp(0.0, hz.min(cr))
        } else {
            0.0
        };

        let card_fill = if style.background.a > 0.01 {
            style.background
        } else {
            OklchColor::new(0.22, 0.025, 4.45, 0.96)
        };
        let card_stroke = if style.border_width > 0.0 {
            style.border_color
        } else {
            OklchColor::new(0.66, 0.11, 3.9, 0.95)
        };
        let card_mat =
            CompileCtx::solid_material(card_fill, card_stroke, style.border_width.max(1.5), br);
        let card_center = Vec3::new(lbox.x + hx, lbox.y + hy, lbox.z + hz + z_spring_delta);
        ctx.emit_extruded_rounded_rect(
            node.id,
            card_center,
            [hx, hy],
            cr,
            hz,
            br,
            style.transform,
            card_mat,
        )?;

        // Optional author custom SDF descriptor (`data-vux-sdf="sphere"|"torus"`)
        if tag_valid && let Some(sdf_kind) = node.attr("data-vux-sdf") {
            let accent_mat = CompileCtx::solid_material(
                OklchColor::new(0.72, 0.14, 3.9, 0.95),
                OklchColor::new(0.92, 0.04, 3.9, 1.0),
                1.0,
                0.5,
            );
            let badge_r = (0.12 * lbox.width.min(lbox.height)).clamp(2.0, 12.0);
            let marker_center = Vec3::new(
                lbox.right() - badge_r - 6.0,
                lbox.top() - badge_r - 6.0,
                lbox.z + 2.0 * hz + z_spring_delta + 0.4,
            );
            if sdf_kind.eq_ignore_ascii_case("sphere") {
                ctx.emit_sphere(node.id, marker_center, badge_r, accent_mat)?;
            } else if sdf_kind.eq_ignore_ascii_case("torus") {
                ctx.emit_torus(
                    node.id,
                    marker_center,
                    Vec3::Z,
                    badge_r,
                    (0.28 * badge_r).max(0.5),
                    accent_mat,
                )?;
            }
        }

        // Custom tag badge pill + analytical `vux-font` glyph label
        if tag_valid && lbox.width >= 24.0 && lbox.height >= 16.0 {
            let valid_is = node
                .attr("is")
                .map(str::trim)
                .filter(|v| is_valid_custom_element_name(v));
            badge_label = match valid_is {
                Some(is_v) => format!("{raw_tag_lower}:{is_v}"),
                None => raw_tag_lower.clone(),
            };

            let badge_font_size = 10.0_f64.min((0.35 * lbox.height).max(6.0));
            let badge_h = (badge_font_size * 1.65).min(0.45 * lbox.height).max(8.0);
            let est_w = (badge_label.chars().count() as f64) * badge_font_size * 0.62;
            let max_w = (lbox.width - 8.0).max(16.0).min(lbox.width);
            let min_w = 20.0_f64.min(max_w);
            let badge_w = (est_w + 12.0).clamp(min_w, max_w);
            let bhx = 0.5 * badge_w;
            let bhy = 0.5 * badge_h;
            let bhz: f64 = 0.6;
            let bcr = (0.4 * badge_h).clamp(0.0, bhx.min(bhy));
            let bbr = (0.25 * bcr).clamp(0.0, bhz.min(bcr));

            let pad_x = 6.0_f64.min(0.5 * (lbox.width - badge_w).max(0.0));
            let pad_y = 4.0_f64.min(0.5 * (lbox.height - badge_h).max(0.0));
            let bcx = lbox.x + pad_x + bhx;
            let bcy = lbox.top() - pad_y - bhy;
            // Strictly in front of both card surface and any `is="..."` overlay rim (zero Z-fighting!)
            let bz = lbox.z + 2.0 * hz + z_spring_delta + CONTROL_Z_BIAS + CUSTOM_EXT_Z_STEP + bhz + 0.35;

            let badge_mat = CompileCtx::solid_material(
                OklchColor::new(0.32, 0.09, 3.9, 0.96),
                OklchColor::new(0.76, 0.13, 3.9, 1.0),
                1.0,
                bbr,
            );
            ctx.emit_extruded_rounded_rect(
                node.id,
                Vec3::new(bcx, bcy, bz),
                [bhx, bhy],
                bcr,
                bhz,
                bbr,
                style.transform,
                badge_mat,
            )?;

            let mut font_style = ctx.font_style_from_computed(&style);
            font_style.size_em = badge_font_size;
            font_style.weight = 600;
            font_style.slant_rad = 0.0;
            let text_origin = Vec3::new(
                bcx - bhx + 5.0_f64.min(0.2 * badge_w),
                bcy - 0.30 * badge_font_size,
                bz + bhz + TEXT_Z_BIAS,
            );
            let _ = ctx.emit_text_run(
                node.id,
                &badge_label,
                text_origin,
                font_style,
                OklchColor::new(0.97, 0.015, 3.9, 1.0),
            )?;
            badge_emitted = true;
        }
    }

    // Apply `is="..."` customized built-in descriptor if authored on this custom element (e.g. `<vux-panel is="vux-card">`)
    let is_overlay = apply_customized_builtin_is(node, ctx)?;

    if let Some(ti) = parse_tabindex_attr(node)
        && ti >= 0
        && !node.has_attr("disabled")
    {
        ctx.register_focusable(node.id);
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_custom(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w); badge_pill + optional is-overlay",
        lbox.x,
        lbox.y,
        lbox.z + z_spring_delta,
        lbox.width,
        lbox.height,
        lbox.depth.max(4.0)
    );
    let sdf_eq = format!(
        "f_custom(p) = min(f_slab(p - c_card; ({:.2},{:.2}), r_xy, hz, r_b), f_slab(p - c_badge; b_badge, r_b, 0.60, r_bb))",
        0.5 * lbox.width,
        0.5 * lbox.height
    );
    let depth_eq = format!(
        "z = {:.2} + dz_spring({:.4}) = {:.4} (+ dz_ext={:.2} when is=\"...\" active)",
        lbox.z,
        z_spring_delta,
        lbox.z + z_spring_delta,
        CUSTOM_EXT_Z_STEP
    );
    let kin_eq = format!(
        "u''(t) + 2*{:.2}*{:.2}*u'(t) + {:.2}^2*u(t) = 0 (T_settle={:.4}s, t={:.4}s)",
        zeta, omega0, omega0, spring_rec.settle_time_sec, ctx.time_sec
    );

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::AutonomousCustomElement),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: &kin_eq,
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.attributes.insert(
        String::from("vux:custom_element_valid"),
        String::from(if tag_valid { "true" } else { "false" }),
    );
    rec.attributes
        .insert(String::from("vux:custom_tag"), raw_tag_lower);
    rec.attributes.insert(
        String::from("vux:custom_badge_emitted"),
        String::from(if badge_emitted { "true" } else { "false" }),
    );
    if !badge_label.is_empty() {
        rec.attributes
            .insert(String::from("vux:custom_badge_label"), badge_label);
    }
    attach_is_metadata(&mut rec.attributes, is_overlay.as_ref());
    ctx.emit_semantic_record(rec);

    let role = resolve_custom_aria_role(node, "generic");
    let accessible_name = node
        .attr("aria-label")
        .map(String::from)
        .unwrap_or_else(|| String::from(raw_tag));
    let tab_index = parse_tabindex_attr(node);
    ctx.emit_aria_node(VuxAriaNode {
        dom_node_id: node.id,
        role,
        name: accessible_name,
        value: String::new(),
        states: AriaStates {
            focusable: tab_index.is_some_and(|t| t >= 0) && !node.has_attr("disabled"),
            disabled: node.has_attr("disabled"),
            hidden: node.has_attr("hidden"),
            ..AriaStates::default()
        },
        bounds_3d: lbox.aabb(),
        tab_index,
        live_region: None,
        is_password_masked: false,
        wcag_contrast: None,
        children: Vec::new(),
    });

    Ok(ChildControl::Descend)
}

// ============================================================================
// T-API-01: Direct `compile_w1` handler for built-in elements carrying `is="..."`
// ============================================================================

fn compile_non_w1_customized_builtin(
    node: &DomNode,
    tag: HtmlTag,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    // Emit baseline built-in volumetric slab when visible
    if can_emit_optical(ctx) && lbox.visible && lbox.width > 0.0 && lbox.height > 0.0 {
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let hz = (0.5 * lbox.depth).max(1.0);
        let cr = style.border_radius.clamp(0.0, hx.min(hy));
        let br = (0.25 * cr).clamp(0.0, hz.min(cr));
        let fill = if style.background.a > 0.01 {
            style.background
        } else {
            OklchColor::new(0.24, 0.03, 4.4, 0.94)
        };
        let stroke = if style.border_width > 0.0 {
            style.border_color
        } else {
            OklchColor::new(0.60, 0.06, 4.4, 0.90)
        };
        let mat = CompileCtx::solid_material(fill, stroke, style.border_width.max(1.0), br);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [hx, hy],
            cr,
            hz,
            br,
            style.transform,
            mat,
        )?;
    }

    let is_overlay = apply_customized_builtin_is(node, ctx)?;

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let kind = resolve_element_kind(node);
    let boundary_eq = format!(
        "B_builtin_is(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w); overlay at z_builtin + {:.2}",
        lbox.x, lbox.y, lbox.z, lbox.width, lbox.height, lbox.depth, CUSTOM_EXT_Z_STEP
    );
    let sdf_eq = format!(
        "f_is(p) = min(f_slab_builtin(p - c; ({:.2},{:.2}), r_xy, hz, r_b), f_slab_ext(p - c_ext))",
        0.5 * lbox.width,
        0.5 * lbox.height
    );
    let depth_eq = format!("z = {:.2} + dz_ext({:.2})", lbox.z, CUSTOM_EXT_Z_STEP);
    let kin_eq = match is_overlay.as_ref() {
        Some(ov) if ov.valid => format!(
            "Customized built-in is=\"{}\": inherited FSM + spring-damper (w0={:.2}, zeta={:.2})",
            ov.is_name, DEFAULT_CUSTOM_SPRING_OMEGA0, DEFAULT_CUSTOM_SPRING_ZETA
        ),
        Some(_) => String::from("Invalid is=\"\" degraded safely to standard built-in element"),
        None => String::from("Standard built-in element"),
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        kind,
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: &kin_eq,
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    attach_is_metadata(&mut rec.attributes, is_overlay.as_ref());
    ctx.emit_semantic_record(rec);

    // Preserve built-in ARIA role unless cleanly overridden via `role="..."`
    let builtin_role = match tag {
        HtmlTag::Button => "button",
        HtmlTag::A => "link",
        HtmlTag::Input => "textbox",
        HtmlTag::Select => "combobox",
        HtmlTag::Textarea => "textbox",
        HtmlTag::Form => "form",
        HtmlTag::Table => "table",
        _ => "generic",
    };
    let role = resolve_custom_aria_role(node, builtin_role);
    let focusable = matches!(
        tag,
        HtmlTag::Button | HtmlTag::A | HtmlTag::Input | HtmlTag::Select | HtmlTag::Textarea
    ) && !node.has_attr("disabled");
    if focusable {
        ctx.register_focusable(node.id);
    }
    let name = node
        .attr("aria-label")
        .map(String::from)
        .unwrap_or_else(|| collapse_ascii_whitespace(&ctx.dom.collect_text_content(node.id)));
    ctx.emit_aria_node(VuxAriaNode {
        dom_node_id: node.id,
        role,
        name,
        value: String::new(),
        states: AriaStates {
            focusable,
            disabled: node.has_attr("disabled"),
            hidden: node.has_attr("hidden"),
            ..AriaStates::default()
        },
        bounds_3d: lbox.aabb(),
        tab_index: parse_tabindex_attr(node),
        live_region: None,
        is_password_masked: false,
        wcag_contrast: None,
        children: Vec::new(),
    });

    Ok(ChildControl::Descend)
}

// ============================================================================
// Internal Deterministic Helpers (Strictly Iterative, Zero Recursion)
// ============================================================================

#[inline]
fn can_emit_optical(ctx: &CompileCtx<'_>) -> bool {
    !ctx.viewport.is_degenerate_zero() && !ctx.viewport.is_semantic_only()
}

#[inline]
fn emit_hidden_aria_node(ctx: &mut CompileCtx<'_>, id: NodeId) {
    ctx.emit_aria_node(VuxAriaNode {
        dom_node_id: id,
        role: "none",
        name: String::new(),
        value: String::new(),
        states: AriaStates {
            hidden: true,
            ..AriaStates::default()
        },
        bounds_3d: Aabb3D::from_point(Vec3::ZERO),
        tab_index: None,
        live_region: None,
        is_password_masked: false,
        wcag_contrast: None,
        children: Vec::new(),
    });
}

fn resolve_element_kind(node: &DomNode) -> VuxElementKind {
    if let Some(it) = node.input_type() {
        return VuxElementKind::Input(it);
    }
    match node.html_tag() {
        Some(tag) => VuxElementKind::Html(tag),
        None => VuxElementKind::Html(HtmlTag::Span),
    }
}

pub(crate) fn attach_is_metadata(
    attrs: &mut BTreeMap<String, String>,
    overlay: Option<&CustomizedBuiltinOverlay>,
) {
    let Some(ov) = overlay else {
        return;
    };
    attrs.insert(
        String::from("vux:is_valid"),
        String::from(if ov.valid { "true" } else { "false" }),
    );
    attrs.insert(String::from("vux:is_target"), ov.is_name.clone());
    if ov.valid {
        attrs.insert(
            String::from("vux:is_spring_attached"),
            String::from(if ov.spring_attached { "true" } else { "false" }),
        );
    } else {
        attrs.insert(
            String::from("vux:is_fallback"),
            String::from("standard-element"),
        );
        attrs.insert(
            String::from("vux:is_error"),
            String::from("invalid custom element name (must be lowercase and hyphenated)"),
        );
    }
}

fn parse_custom_spring_params(node: &DomNode) -> (f64, f64) {
    let omega0 = node
        .attr("data-vux-omega0")
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .map_or(DEFAULT_CUSTOM_SPRING_OMEGA0, |v| v.clamp(1.0, 200.0));
    let zeta = node
        .attr("data-vux-zeta")
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map_or(DEFAULT_CUSTOM_SPRING_ZETA, |v| v.clamp(0.1, 10.0));
    (omega0, zeta)
}

fn parse_tabindex_attr(node: &DomNode) -> Option<i32> {
    node.attr("tabindex")?.trim().parse::<i32>().ok()
}

fn resolve_custom_aria_role(node: &DomNode, default_role: &'static str) -> &'static str {
    let Some(raw) = node.attr("role") else {
        return default_role;
    };
    let first = raw.split_ascii_whitespace().next().unwrap_or("");
    if first.eq_ignore_ascii_case("button") {
        "button"
    } else if first.eq_ignore_ascii_case("dialog") {
        "dialog"
    } else if first.eq_ignore_ascii_case("region") {
        "region"
    } else if first.eq_ignore_ascii_case("group") {
        "group"
    } else if first.eq_ignore_ascii_case("switch") {
        "switch"
    } else if first.eq_ignore_ascii_case("checkbox") {
        "checkbox"
    } else if first.eq_ignore_ascii_case("link") {
        "link"
    } else if first.eq_ignore_ascii_case("navigation") {
        "navigation"
    } else if first.eq_ignore_ascii_case("status") {
        "status"
    } else if first.eq_ignore_ascii_case("alert") {
        "alert"
    } else if first.eq_ignore_ascii_case("tablist") {
        "tablist"
    } else if first.eq_ignore_ascii_case("tab") {
        "tab"
    } else if first.eq_ignore_ascii_case("tabpanel") {
        "tabpanel"
    } else if first.eq_ignore_ascii_case("none") || first.eq_ignore_ascii_case("presentation") {
        "none"
    } else {
        default_role
    }
}

fn find_first_nonempty_title(dom: &DomTree) -> String {
    for n in &dom.nodes {
        if n.html_tag() == Some(HtmlTag::Title) {
            let collapsed = collapse_ascii_whitespace(&dom.collect_text_content(n.id));
            if !collapsed.is_empty() {
                return collapsed;
            }
        }
    }
    String::new()
}

/// Strictly iterative cycle and nesting-depth verifier for `<template>` / `<slot>` DAGs.
///
/// Detects:
/// - Direct self-cycle: `<template id="a"><slot name="a"/></template>`
/// - Mutual cycles: `<template id="a"><slot name="b"/></template><template id="b"><slot name="a"/></template>`
/// - Declarative template ref cycles: `data-template="#a"` / `template="a"`
/// - Excessive template instantiation chain depth `> MAX_TEMPLATE_SLOT_DEPTH` (16)
fn detect_template_slot_cycles(dom: &DomTree, root_template_id: NodeId) -> Result<(), VuxError> {
    struct DfsFrame {
        tpl_id: NodeId,
        next_edge_idx: usize,
        edges: Vec<NodeId>,
    }

    let mut path_set: BTreeSet<NodeId> = BTreeSet::new();
    let mut stack: Vec<DfsFrame> = Vec::with_capacity(8);

    path_set.insert(root_template_id);
    stack.push(DfsFrame {
        tpl_id: root_template_id,
        next_edge_idx: 0,
        edges: collect_template_outgoing_refs(dom, root_template_id),
    });

    while let Some(top) = stack.last_mut() {
        if top.next_edge_idx >= top.edges.len() {
            let finished = stack.pop().map(|f| f.tpl_id);
            if let Some(fid) = finished {
                path_set.remove(&fid);
            }
            continue;
        }
        let target_id = top.edges[top.next_edge_idx];
        top.next_edge_idx += 1;

        if path_set.contains(&target_id) {
            return Err(VuxError::CyclicReference);
        }
        if stack.len() >= MAX_TEMPLATE_SLOT_DEPTH {
            return Err(VuxError::MaxNestingExceeded {
                limit: MAX_TEMPLATE_SLOT_DEPTH as u16,
            });
        }
        path_set.insert(target_id);
        stack.push(DfsFrame {
            tpl_id: target_id,
            next_edge_idx: 0,
            edges: collect_template_outgoing_refs(dom, target_id),
        });
    }

    Ok(())
}

/// Iteratively collects all `<template>` NodeIds referenced by `<slot name="...">`,
/// `data-template="..."`, or `template="..."` inside `template_id`.
fn collect_template_outgoing_refs(dom: &DomTree, template_id: NodeId) -> Vec<NodeId> {
    let mut refs: Vec<NodeId> = Vec::new();
    let mut seen: BTreeSet<NodeId> = BTreeSet::new();
    let mut walk: Vec<NodeId> = Vec::with_capacity(16);

    if let Some(root) = dom.get(template_id) {
        for &cid in root.children.iter().rev() {
            walk.push(cid);
        }
    }

    while let Some(cur_id) = walk.pop() {
        let Some(node) = dom.get(cur_id) else {
            continue;
        };
        if let Some(tag) = node.html_tag() {
            if tag == HtmlTag::Slot
                && let Some(sname) = node.attr("name")
            {
                let key = sname.trim();
                if !key.is_empty()
                    && let Some(target) = dom.get_by_html_id(key)
                    && target.html_tag() == Some(HtmlTag::Template)
                    && seen.insert(target.id)
                {
                    refs.push(target.id);
                }
            }
            for attr_key in ["data-template", "template"] {
                if let Some(tref) = node.attr(attr_key) {
                    let key = tref.trim().strip_prefix('#').unwrap_or(tref.trim());
                    if !key.is_empty()
                        && let Some(target) = dom.get_by_html_id(key)
                        && target.html_tag() == Some(HtmlTag::Template)
                        && seen.insert(target.id)
                    {
                        refs.push(target.id);
                    }
                }
            }
        }
        for &cid in node.children.iter().rev() {
            walk.push(cid);
        }
    }

    refs
}

/// Computes a deterministic SHA-256 blueprint hash, descendant count, and sorted slot name list
/// for an inert subtree strictly iteratively (zero recursion!).
fn compute_subtree_dag_hash(dom: &DomTree, root_id: NodeId) -> (String, usize, Vec<String>) {
    let mut buf: Vec<u8> = Vec::with_capacity(128);
    let mut descendant_count = 0usize;
    let mut slot_names: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<(NodeId, u32)> = Vec::with_capacity(32);

    if let Some(root) = dom.get(root_id) {
        for &cid in root.children.iter().rev() {
            stack.push((cid, 1));
        }
    }

    while let Some((nid, depth)) = stack.pop() {
        let Some(node) = dom.get(nid) else {
            continue;
        };
        descendant_count += 1;
        buf.extend_from_slice(&depth.to_le_bytes());
        match &node.kind {
            DomNodeKind::Element { tag, raw_tag, attrs } => {
                buf.push(1);
                buf.extend_from_slice(raw_tag.as_bytes());
                buf.push(0);
                for (k, v) in attrs {
                    buf.extend_from_slice(k.as_bytes());
                    buf.push(b'=');
                    buf.extend_from_slice(v.as_bytes());
                    buf.push(0);
                }
                if *tag == HtmlTag::Slot {
                    let sname = attrs.get("name").map_or("", String::as_str).trim();
                    slot_names.insert(String::from(sname));
                }
            }
            DomNodeKind::SvgElement { raw_tag, attrs, .. } => {
                buf.push(2);
                buf.extend_from_slice(raw_tag.as_bytes());
                buf.push(0);
                for (k, v) in attrs {
                    buf.extend_from_slice(k.as_bytes());
                    buf.push(b'=');
                    buf.extend_from_slice(v.as_bytes());
                    buf.push(0);
                }
            }
            DomNodeKind::MathElement { raw_tag, attrs, .. } => {
                buf.push(3);
                buf.extend_from_slice(raw_tag.as_bytes());
                buf.push(0);
                for (k, v) in attrs {
                    buf.extend_from_slice(k.as_bytes());
                    buf.push(b'=');
                    buf.extend_from_slice(v.as_bytes());
                    buf.push(0);
                }
            }
            DomNodeKind::Text(t) => {
                buf.push(4);
                buf.extend_from_slice(t.as_bytes());
                buf.push(0);
            }
            DomNodeKind::Document => {
                buf.push(0);
            }
        }
        for &cid in node.children.iter().rev() {
            stack.push((cid, depth.saturating_add(1)));
        }
    }

    (
        sha256_hex(&buf),
        descendant_count,
        slot_names.into_iter().collect(),
    )
}

fn compute_nodes_dag_hash(dom: &DomTree, node_ids: &[NodeId]) -> String {
    let mut buf: Vec<u8> = Vec::with_capacity(node_ids.len() * 32);
    for &nid in node_ids {
        let (sub_hash, cnt, _) = compute_subtree_dag_hash(dom, nid);
        buf.extend_from_slice(&nid.0.to_le_bytes());
        buf.extend_from_slice(&(cnt as u64).to_le_bytes());
        buf.extend_from_slice(sub_hash.as_bytes());
    }
    sha256_hex(&buf)
}

fn find_assigned_light_dom_nodes(dom: &DomTree, host_id: NodeId, slot_name: &str) -> Vec<NodeId> {
    find_assigned_light_dom_nodes_for_slot(dom, host_id, NodeId(u32::MAX), slot_name, true)
}

fn find_assigned_light_dom_nodes_for_slot(
    dom: &DomTree,
    host_id: NodeId,
    slot_node_id: NodeId,
    slot_name: &str,
    in_custom_shadow_host: bool,
) -> Vec<NodeId> {
    let mut out = Vec::new();
    let Some(host) = dom.get(host_id) else {
        return out;
    };
    for &cid in &host.children {
        if cid == slot_node_id {
            continue;
        }
        let Some(child) = dom.get(cid) else {
            continue;
        };
        if matches!(
            child.html_tag(),
            Some(HtmlTag::Slot | HtmlTag::Template | HtmlTag::Style | HtmlTag::Script)
        ) {
            continue;
        }
        match child.attr("slot") {
            Some(assigned_name) => {
                if assigned_name.trim() == slot_name {
                    out.push(cid);
                }
            }
            None => {
                if slot_name.is_empty() && in_custom_shadow_host {
                    let is_ws_text = child.text().is_some_and(|t| t.trim().is_empty());
                    if !is_ws_text {
                        out.push(cid);
                    }
                }
            }
        }
    }
    out
}

fn parse_viewport_meta_content(
    content: &str,
    node_id: NodeId,
    ctx: &mut CompileCtx<'_>,
    attrs: &mut BTreeMap<String, String>,
) {
    let mut malformed = false;
    for raw_part in content.split([',', ';']) {
        let part = raw_part.trim();
        if part.is_empty() {
            continue;
        }
        let Some(eq) = part.find('=') else {
            malformed = true;
            continue;
        };
        let key = ascii_lower(part[..eq].trim());
        let val = part[eq + 1..].trim();
        match key.as_str() {
            "width" => {
                if val.eq_ignore_ascii_case("device-width") {
                    attrs.insert(String::from("vux:viewport_width"), String::from("device-width"));
                } else if let Ok(v) = val.parse::<f64>()
                    && v.is_finite()
                    && v > 0.0
                {
                    attrs.insert(
                        String::from("vux:viewport_width"),
                        format!("{:.0}", v.clamp(1.0, 65_535.0)),
                    );
                } else {
                    malformed = true;
                }
            }
            "height" => {
                if val.eq_ignore_ascii_case("device-height") {
                    attrs.insert(
                        String::from("vux:viewport_height"),
                        String::from("device-height"),
                    );
                } else if let Ok(v) = val.parse::<f64>()
                    && v.is_finite()
                    && v > 0.0
                {
                    attrs.insert(
                        String::from("vux:viewport_height"),
                        format!("{:.0}", v.clamp(1.0, 65_535.0)),
                    );
                } else {
                    malformed = true;
                }
            }
            "initial-scale" | "minimum-scale" | "maximum-scale" => {
                if let Ok(s) = val.parse::<f64>()
                    && s.is_finite()
                    && s > 0.0
                {
                    attrs.insert(
                        format!("vux:viewport_{key}"),
                        format!("{:.4}", s.clamp(0.1, 10.0)),
                    );
                } else {
                    malformed = true;
                }
            }
            "user-scalable" => {
                let lv = ascii_lower(val);
                let norm = match lv.as_str() {
                    "yes" | "1" | "true" => "true",
                    "no" | "0" | "false" => "false",
                    _ => {
                        malformed = true;
                        "true"
                    }
                };
                attrs.insert(
                    String::from("vux:viewport_user_scalable"),
                    String::from(norm),
                );
            }
            _ => {}
        }
    }
    if malformed {
        ctx.emit_diagnostic(
            VuxWarningCode::UnsupportedCssProperty,
            node_id,
            DIAG_MALFORMED_VIEWPORT_META,
            content.len() as f64,
        );
    }
}

fn parse_color_scheme_polarity(content: &str) -> &'static str {
    let lower = ascii_lower(content);
    let tokens: Vec<&str> = lower.split_ascii_whitespace().collect();
    let has_only = tokens.contains(&"only");
    let first_dark = tokens.iter().position(|t| *t == "dark");
    let first_light = tokens.iter().position(|t| *t == "light");
    match (first_dark, first_light) {
        (Some(_), None) => {
            if has_only {
                "only-dark"
            } else {
                "dark"
            }
        }
        (None, Some(_)) => {
            if has_only {
                "only-light"
            } else {
                "light"
            }
        }
        (Some(d), Some(l)) => {
            if d < l {
                "adaptive-dark"
            } else {
                "adaptive-light"
            }
        }
        (None, None) => "normal",
    }
}

fn count_css_rule_blocks(css: &str) -> usize {
    let mut depth = 0usize;
    let mut blocks = 0usize;
    let bytes = css.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b'{' {
            if depth == 0 {
                blocks += 1;
            }
            depth = depth.saturating_add(1);
        } else if bytes[i] == b'}' {
            depth = depth.saturating_sub(1);
        }
        i += 1;
    }
    blocks
}

fn contains_untrusted_script_sink(src: &str) -> bool {
    let lower = ascii_lower(src);
    lower.contains(concat!("ev", "al("))
        || lower.contains("new function(")
        || lower.contains("document.write(")
        || lower.contains("innerhtml")
}

fn count_declarative_tick_directives(src: &str) -> usize {
    let mut count = 0usize;
    for line in src.lines() {
        let t = line.trim();
        if t.starts_with("@tick")
            || t.starts_with("@on ")
            || t.starts_with("vux.tick(")
            || t.starts_with("vux.spring(")
            || t.starts_with("vux.set(")
        {
            count += 1;
        }
    }
    count
}

fn is_valid_uri_scheme(scheme: &str) -> bool {
    let bytes = scheme.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_alphabetic() {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'+' | b'-' | b'.'))
}

fn validate_authority(authority: &str) -> Result<(), &'static str> {
    if authority.is_empty() {
        return Err("empty URI authority host");
    }
    if authority.bytes().any(|b| b.is_ascii_whitespace()) {
        return Err("whitespace inside URI authority");
    }
    // Strip optional userinfo (`user@host`)
    let host_port = match authority.rfind('@') {
        Some(at) => &authority[at + 1..],
        None => authority,
    };
    if host_port.is_empty() {
        return Err("empty host after userinfo");
    }
    if host_port.starts_with('[') {
        let Some(close) = host_port.find(']') else {
            return Err("unclosed IPv6 bracket in authority");
        };
        let ipv6 = &host_port[1..close];
        if ipv6.is_empty()
            || !ipv6
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        {
            return Err("invalid IPv6 literal in authority");
        }
        let after = &host_port[close + 1..];
        if !after.is_empty() {
            let Some(port_str) = after.strip_prefix(':') else {
                return Err("unexpected characters after IPv6 literal");
            };
            validate_port(port_str)?;
        }
        return Ok(());
    }

    if host_port.contains('[') || host_port.contains(']') {
        return Err("stray IPv6 bracket in host");
    }

    let (host, port) = match host_port.rfind(':') {
        Some(c) => (&host_port[..c], Some(&host_port[c + 1..])),
        None => (host_port, None),
    };
    if host.is_empty() {
        return Err("empty hostname");
    }
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
    {
        return Err("illegal character in hostname");
    }
    if let Some(p) = port {
        validate_port(p)?;
    }
    Ok(())
}

fn validate_port(port_str: &str) -> Result<(), &'static str> {
    if port_str.is_empty() {
        return Ok(());
    }
    if !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err("non-numeric URI port");
    }
    if port_str.parse::<u16>().is_err() {
        return Err("URI port out of 0..=65535 range");
    }
    Ok(())
}

fn collapse_ascii_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = true;
    for ch in s.chars() {
        if ch.is_ascii_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn ascii_lower(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        out.push(ch.to_ascii_lowercase());
    }
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_element_name_validation_matches_whatwg() {
        assert!(is_valid_custom_element_name("vux-panel"));
        assert!(is_valid_custom_element_name("vux-card"));
        assert!(is_valid_custom_element_name("autonomous-custom-element"));
        assert!(is_valid_custom_element_name("a-1.2_3"));

        assert!(!is_valid_custom_element_name(""));
        assert!(!is_valid_custom_element_name("panel"));
        assert!(!is_valid_custom_element_name("Vux-Panel"));
        assert!(!is_valid_custom_element_name("-vux"));
        assert!(!is_valid_custom_element_name("1-vux"));
        assert!(!is_valid_custom_element_name("vux panel"));
        assert!(!is_valid_custom_element_name("font-face"));
        assert!(!is_valid_custom_element_name("annotation-xml"));
        assert!(!is_valid_custom_element_name("missing-glyph"));
    }

    #[test]
    fn base_uri_validation_and_resolution() {
        let ok = validate_base_attributes(Some("https://vectorux.dev/docs/"), Some("_blank"));
        assert!(ok.valid && ok.target_valid);
        assert_eq!(ok.scheme, "https");
        assert_eq!(ok.canonical_href, "https://vectorux.dev/docs/");
        assert_eq!(
            resolve_uri_against_base("https://vectorux.dev/docs/index.html", "guide.html").unwrap(),
            "https://vectorux.dev/docs/guide.html"
        );
        assert_eq!(
            resolve_uri_against_base("https://vectorux.dev/docs/index.html", "/root.html").unwrap(),
            "https://vectorux.dev/root.html"
        );

        let bad_js = validate_base_attributes(Some("javascript:alert(1)"), None);
        assert!(!bad_js.valid);
        let bad_port = validate_base_attributes(Some("https://example.com:99999/"), None);
        assert!(!bad_port.valid);
        let bad_host = validate_base_attributes(Some("https:///missing-host"), None);
        assert!(!bad_host.valid);
        let bad_target = validate_base_attributes(Some("https://example.com/"), Some("_invalid"));
        assert!(!bad_target.valid);
    }
}
