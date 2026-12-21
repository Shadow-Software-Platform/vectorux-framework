//! Parallel Team 4 (`w4_forms_inputs.rs`): Forms, All 22 `<input>` Type State Machines,
//! `<input type="checkbox" switch>`, Full-sRGB OKLCH Color Picker, ISO-8601 Calendar,
//! `<select>`/`<selectedcontent>` & Constraint Validation (`VUX-SPEC-03` §3.4.2, `VUX-SPEC-04` §3.4).
//!
//! Disjoint Owned HTML Tags (15 + all 22 `InputType` states + `switch`):
//! `Form`, `Label`, `Input`, `Button`, `Select`, `SelectedContent`, `Datalist`,
//! `Optgroup`, `Option`, `Textarea`, `Output`, `Progress`, `Meter`, `Fieldset`, `Legend`.
//!
//! Hard Invariants:
//! - `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, zero `HashMap`, zero recursion.
//! - Zero OS widgets, zero bitmap fonts (`vux-font` analytical runs only), zero runtime rasters.
//! - Zero cleartext password leakage across `primitives`, `glyph_runs`, `semantic_nodes`, `forms`,
//!   and `VuxAriaTree`.
//! - Strictly critically damped (`zeta >= 1.0`) + non-negative clamps on all radius/height/scale
//!   springs; bounded `PeriodicOscillator` on indeterminate `<progress>` (never `zeta == 0` spring!).
//! - Explicit div-by-zero & degenerate guards on `step == 0`, `min >= max`, `max <= 0`, leap years
//!   (`2026-02-29`, `2100-02-29`), and 52/53-week ISO-8601 years (`iso_weeks_in_year`).

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vux_font::FontStyle;
use vux_math::{
    Aabb3D, ContourSeg2D, DisplayClass, FRAC_PI_2, MaterialStyle, OklchColor, PI,
    PeriodicOscillator, PrimitiveGeom, SpringParams, SpringState, TAU, Transform3D, Vec2, Vec3,
    VuxError, floor_f64, oklch_lc_slice_sdf, oklch_srgb_max_chroma, sincos_f64, spring_eval_f64,
};

use crate::aria::VuxAriaNode;
use crate::layout3d::{
    CONTROL_Z_BIAS, IsoDate, LayoutBox3D, TEXT_Z_BIAS, date_to_iso_week, iso_week_to_monday,
    iso_weeks_in_year, month_calendar_grid, parse_iso_date, parse_iso_week,
};
use crate::parser::{
    ComputedStyle3D, DomNode, DomNodeKind, DomTree, NodeId, parse_css_color, parse_finite_f64,
};
use crate::scene_ir::{
    ChildControl, CompileCtx, ElementEquations, FormControlValue, FormState, HostCapabilityKind,
    SemanticElementRecord,
};
use crate::tags::{HtmlTag, InputType, InteractiveApiFlag, VuxElementKind};
use crate::vectorizer::vectorize_raster_rgba;

// ============================================================================
// Canonical VectorUX OKLCH Form Palette (Strictly Inside sRGB Gamut)
// ============================================================================

const COL_TRAY_BG: OklchColor = OklchColor::new(0.20, 0.015, 4.45, 1.0);
const COL_TRAY_DISABLED_BG: OklchColor = OklchColor::new(0.24, 0.005, 4.45, 0.85);
const COL_BORDER_DEFAULT: OklchColor = OklchColor::new(0.55, 0.03, 4.45, 1.0);
const COL_BORDER_FOCUS: OklchColor = OklchColor::new(0.74, 0.14, 4.20, 1.0);
const COL_BORDER_INVALID: OklchColor = OklchColor::new(0.62, 0.17, 0.45, 1.0);
const COL_BORDER_VALID: OklchColor = OklchColor::new(0.72, 0.14, 2.48, 1.0);
const COL_BORDER_DISABLED: OklchColor = OklchColor::new(0.42, 0.01, 4.45, 0.7);
const COL_ACCENT_PRIMARY: OklchColor = OklchColor::new(0.62, 0.16, 4.35, 1.0);
const COL_ACCENT_SECONDARY: OklchColor = OklchColor::new(0.32, 0.025, 4.45, 1.0);
const COL_TRACK_BG: OklchColor = OklchColor::new(0.28, 0.015, 4.45, 1.0);
const COL_THUMB: OklchColor = OklchColor::new(0.92, 0.02, 4.35, 1.0);
const COL_TEXT_PRIMARY: OklchColor = OklchColor::new(0.95, 0.01, 0.0, 1.0);
const COL_TEXT_MUTED: OklchColor = OklchColor::new(0.66, 0.015, 4.45, 1.0);
const COL_TEXT_DISABLED: OklchColor = OklchColor::new(0.54, 0.01, 4.45, 1.0);
const COL_PANEL_TOP_LAYER: OklchColor = OklchColor::new(0.18, 0.02, 4.45, 0.98);
const COL_TILE_IDLE: OklchColor = OklchColor::new(0.25, 0.015, 4.45, 1.0);
const COL_METER_OPTIMAL: OklchColor = OklchColor::new(0.72, 0.14, 2.48, 1.0);
const COL_METER_SUBOPTIMAL: OklchColor = OklchColor::new(0.78, 0.14, 1.35, 1.0);
const COL_METER_CRITICAL: OklchColor = OklchColor::new(0.62, 0.17, 0.45, 1.0);
const COL_TRANSPARENT: OklchColor = OklchColor::new(0.0, 0.0, 0.0, 0.0);

const MONTH_ABBR: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Semantic OKLCH health band for `<meter>` (`T-HTML-W4-013`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeterBand {
    Optimal,
    Suboptimal,
    Critical,
}

impl MeterBand {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Optimal => "optimal",
            Self::Suboptimal => "suboptimal",
            Self::Critical => "critical",
        }
    }

    #[inline]
    pub const fn oklch_color(self) -> OklchColor {
        match self {
            Self::Optimal => COL_METER_OPTIMAL,
            Self::Suboptimal => COL_METER_SUBOPTIMAL,
            Self::Critical => COL_METER_CRITICAL,
        }
    }
}

/// Classifies `<meter>` value against `(min, max, low, high, optimum)` per WHATWG HTML §4.10.14.
pub fn classify_meter_band(
    value: f64,
    min: f64,
    max: f64,
    low: f64,
    high: f64,
    optimum: f64,
) -> MeterBand {
    let _ = (min, max);
    let region = |v: f64| -> i8 {
        if v < low {
            0
        } else if v > high {
            2
        } else {
            1
        }
    };
    let opt_r = region(optimum);
    let val_r = region(value);
    let diff = (opt_r - val_r).abs();
    match diff {
        0 => MeterBand::Optimal,
        1 => MeterBand::Suboptimal,
        _ => MeterBand::Critical,
    }
}

/// Exact iterative WHATWG disabled predicate (`<fieldset disabled>` first-`<legend>` exemption
/// & `<optgroup disabled>` propagation, zero recursion).
pub fn is_control_effectively_disabled(dom: &DomTree, node_id: NodeId) -> bool {
    let Some(node) = dom.get(node_id) else {
        return false;
    };
    if node.has_attr("disabled")
        || node
            .attr("aria-disabled")
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    {
        return true;
    }

    let is_option = node.html_tag() == Some(HtmlTag::Option);
    let mut prev = node_id;
    let mut cur_opt = node.parent;
    let mut steps = 0usize;
    let max_steps = dom.nodes.len();

    while let Some(cur_id) = cur_opt {
        if steps >= max_steps {
            break;
        }
        steps += 1;
        let Some(anc) = dom.get(cur_id) else {
            break;
        };
        if is_option && anc.html_tag() == Some(HtmlTag::Optgroup) && anc.has_attr("disabled") {
            return true;
        }
        if anc.html_tag() == Some(HtmlTag::Fieldset) && anc.has_attr("disabled") {
            // WHATWG §4.10.16: descendants of the FIRST direct `<legend>` child are EXEMPT.
            let first_legend = anc.children.iter().copied().find(|&cid| {
                dom.get(cid)
                    .is_some_and(|c| c.html_tag() == Some(HtmlTag::Legend))
            });
            if first_legend != Some(prev) {
                return true;
            }
        }
        prev = cur_id;
        cur_opt = anc.parent;
    }

    false
}

/// Parses a strict ISO-8601 `YYYY-MM` month string (`month in 1..=12`).
pub fn validate_iso_month(s: &str) -> Option<(i32, u8)> {
    let trimmed = s.trim();
    let (y_str, m_str) = trimmed.split_once('-')?;
    if y_str.len() < 4 || m_str.len() != 2 || !y_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year = y_str.parse::<i32>().ok()?;
    let month = m_str.parse::<u8>().ok()?;
    if year >= 1 && (1..=12).contains(&month) {
        Some((year, month))
    } else {
        None
    }
}

/// Parses an ISO-8601 `HH:MM` or `HH:MM:SS` (optional fractional seconds) time string.
pub fn validate_iso_time(s: &str) -> Option<(u8, u8, u8)> {
    let trimmed = s.trim();
    let mut parts = trimmed.split(':');
    let h_str = parts.next()?;
    let m_str = parts.next()?;
    if h_str.len() != 2 || m_str.len() != 2 {
        return None;
    }
    let hour = h_str.parse::<u8>().ok()?;
    let minute = m_str.parse::<u8>().ok()?;
    let second = if let Some(sec_raw) = parts.next() {
        if parts.next().is_some() {
            return None;
        }
        let sec_int = sec_raw.split('.').next().unwrap_or(sec_raw);
        if sec_int.len() != 2 {
            return None;
        }
        sec_int.parse::<u8>().ok()?
    } else {
        0u8
    };
    if hour <= 23 && minute <= 59 && second <= 59 {
        Some((hour, minute, second))
    } else {
        None
    }
}

/// Parses a timezone-free WHATWG `datetime-local` string (`YYYY-MM-DDTHH:MM[:SS]` or space sep).
pub fn validate_iso_datetime_local(s: &str) -> Option<(IsoDate, u8, u8, u8)> {
    let trimmed = s.trim();
    let (d_str, t_str) = trimmed
        .split_once('T')
        .or_else(|| trimmed.split_once('t'))
        .or_else(|| trimmed.split_once(' '))?;
    let date = parse_iso_date(d_str)?;
    let (hour, minute, second) = validate_iso_time(t_str)?;
    Some((date, hour, minute, second))
}

/// Validates a WHATWG `<input type="email">` value (supporting `multiple` comma-separated emails).
pub fn validate_email_value(raw: &str, multiple: bool) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    let validate_single = |addr: &str| -> bool {
        let a = addr.trim();
        if a.is_empty() || a.bytes().any(|b| b.is_ascii_whitespace()) {
            return false;
        }
        let Some((local, domain)) = a.split_once('@') else {
            return false;
        };
        if local.is_empty() || domain.is_empty() || domain.contains('@') {
            return false;
        }
        if domain.starts_with('.') || domain.ends_with('.') || domain.contains("..") {
            return false;
        }
        domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    };

    if multiple {
        trimmed.split(',').all(validate_single)
    } else {
        validate_single(trimmed)
    }
}

/// Validates a WHATWG absolute URL (`scheme://host...`).
pub fn validate_url_value(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.bytes().any(|b| b.is_ascii_whitespace()) {
        return false;
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return false;
    };
    let sbytes = scheme.as_bytes();
    if sbytes.is_empty() || !sbytes[0].is_ascii_alphabetic() {
        return false;
    }
    if !sbytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        return false;
    }
    !rest.is_empty() && !rest.starts_with('/')
}

/// Validates an HTML `<input type="color">` simple hex color (`#RRGGBB`, exact 6 hex digits).
pub fn validate_html_color_hex(raw: &str) -> Option<OklchColor> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    parse_css_color(trimmed)
}

// ============================================================================
// Primary Workstream 4 Exhaustive Dispatcher
// ============================================================================

/// Compiles a Workstream 4 HTML form/input element into 3D VectorUX primitives,
/// `vux-font` glyph runs, spring-damper kinematics, form state, and Semantic AST records.
pub fn compile_w4(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let Some(tag) = node.html_tag() else {
        return Ok(ChildControl::Descend);
    };

    match tag {
        HtmlTag::Form => compile_form(node, ctx),
        HtmlTag::Label => compile_label(node, ctx),
        HtmlTag::Input => compile_input(node, ctx),
        HtmlTag::Button => compile_button(node, ctx),
        HtmlTag::Select => compile_select(node, ctx),
        HtmlTag::SelectedContent => compile_selectedcontent_standalone(node, ctx),
        HtmlTag::Datalist => compile_datalist(node, ctx),
        HtmlTag::Optgroup => compile_optgroup_standalone(node, ctx),
        HtmlTag::Option => compile_option_standalone(node, ctx),
        HtmlTag::Textarea => compile_textarea(node, ctx),
        HtmlTag::Output => compile_output(node, ctx),
        HtmlTag::Progress => compile_progress(node, ctx),
        HtmlTag::Meter => compile_meter(node, ctx),
        HtmlTag::Fieldset => compile_fieldset(node, ctx),
        HtmlTag::Legend => compile_legend(node, ctx),
        _ => {
            ctx.emit_default_box_and_semantics(node, tag)?;
            Ok(ChildControl::Descend)
        }
    }
}

// ============================================================================
// Form State, Ancestor Lookup & Geometry Helpers
// ============================================================================

fn resolve_owner_form_id(dom: &DomTree, node: &DomNode) -> NodeId {
    if let Some(form_attr) = node.attr("form")
        && let Some(target) = dom.get_by_html_id(form_attr)
        && target.html_tag() == Some(HtmlTag::Form)
    {
        return target.id;
    }
    let mut cur = node.parent;
    let mut steps = 0usize;
    let max_steps = dom.nodes.len();
    while let Some(cid) = cur {
        if steps >= max_steps {
            break;
        }
        steps += 1;
        let Some(anc) = dom.get(cid) else {
            break;
        };
        if anc.html_tag() == Some(HtmlTag::Form) {
            return cid;
        }
        cur = anc.parent;
    }
    dom.root
}

fn ensure_form_state<'a>(ctx: &'a mut CompileCtx<'_>, form_id: NodeId) -> &'a mut FormState {
    ctx.forms.entry(form_id).or_insert_with(|| FormState {
        form_id,
        controls: alloc::collections::BTreeMap::new(),
        validation_errors: alloc::collections::BTreeMap::new(),
    })
}

fn record_form_value(ctx: &mut CompileCtx<'_>, node: &DomNode, value: FormControlValue) {
    let form_id = resolve_owner_form_id(ctx.dom, node);
    let fs = ensure_form_state(ctx, form_id);
    fs.controls.insert(node.id, value);
}

fn record_validation_error(ctx: &mut CompileCtx<'_>, node: &DomNode, err_msg: &str) {
    let form_id = resolve_owner_form_id(ctx.dom, node);
    let fs = ensure_form_state(ctx, form_id);
    fs.validation_errors.insert(node.id, String::from(err_msg));
}

#[inline]
fn can_draw(ctx: &CompileCtx<'_>, lbox: LayoutBox3D) -> bool {
    lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 1.0e-4 && lbox.height > 1.0e-4
}

#[inline]
fn critical_spring(omega0: f64) -> SpringParams {
    SpringParams {
        omega0,
        zeta: 1.0,
        eps_pos: 1.0e-4,
        eps_vel: 1.0e-4,
    }
}

#[inline]
fn snappy_tap_spring() -> SpringParams {
    SpringParams {
        omega0: 28.0,
        zeta: 0.85,
        eps_pos: 1.0e-4,
        eps_vel: 1.0e-4,
    }
}

fn set_interactive_state_flags(
    ctx: &mut CompileCtx<'_>,
    node_id: NodeId,
    disabled: bool,
    checked: bool,
    expanded: bool,
    focused: bool,
) {
    if let Some(st) = ctx.interactive_states.get_mut(&node_id.0) {
        st.disabled = disabled;
        st.checked = checked;
        st.expanded = expanded;
        st.focused = focused;
    }
}

fn has_element_children(dom: &DomTree, node: &DomNode) -> bool {
    node.children.iter().any(|&cid| {
        dom.get(cid)
            .is_some_and(|c| !matches!(c.kind, DomNodeKind::Text(_)))
    })
}

fn strip_newlines(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch != '\r' && ch != '\n' {
            out.push(ch);
        }
    }
    out
}

fn truncate_to_fit(s: &str, avail_w: f64, font_size: f64) -> String {
    let char_w = (font_size * 0.58).max(4.0);
    let max_chars = floor_f64((avail_w / char_w).max(1.0)) as usize;
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max_chars {
            break;
        }
        out.push(ch);
    }
    out
}

fn scaled_font_style(ctx: &CompileCtx<'_>, style: &ComputedStyle3D, size_em: f64, weight: u16) -> FontStyle {
    let mut fs = ctx.font_style_from_computed(style);
    fs.size_em = size_em.max(6.0);
    fs.weight = weight.clamp(100, 900);
    fs
}

/// Emits a recessed 3D input tray (`ExtrudedRoundedRect`) + optional focus halo ring.
#[allow(clippy::too_many_arguments)]
fn emit_input_tray(
    ctx: &mut CompileCtx<'_>,
    node: &DomNode,
    lbox: LayoutBox3D,
    style: &ComputedStyle3D,
    corner_radius: f64,
    disabled: bool,
    invalid: bool,
    focused: bool,
) -> Result<(), VuxError> {
    if !can_draw(ctx, lbox) {
        return Ok(());
    }
    let fill = if disabled {
        COL_TRAY_DISABLED_BG
    } else if style.background.a > 0.05 {
        style.background
    } else {
        COL_TRAY_BG
    };
    let border = if disabled {
        COL_BORDER_DISABLED
    } else if invalid {
        COL_BORDER_INVALID
    } else if focused {
        COL_BORDER_FOCUS
    } else if style.border_width > 0.0 {
        style.border_color
    } else {
        COL_BORDER_DEFAULT
    };

    let hz = (0.5 * lbox.depth.max(2.0)).max(1.0);
    let hx = 0.5 * lbox.width;
    let hy = 0.5 * lbox.height;
    let cr = corner_radius.clamp(0.0, hx.min(hy));
    let br = (cr * 0.25).min(hz * 0.5);
    let mat = CompileCtx::solid_material(fill, border, style.border_width.max(1.25), br);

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

    if focused && !disabled {
        let halo_mat = CompileCtx::solid_material(COL_TRANSPARENT, COL_BORDER_FOCUS, 2.0, br);
        let halo_hx = hx + 2.0;
        let halo_hy = hy + 2.0;
        let halo_cr = (cr + 2.0).min(halo_hx.min(halo_hy));
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center() + Vec3::new(0.0, 0.0, 0.2),
            [halo_hx, halo_hy],
            halo_cr,
            (hz * 0.5).max(0.5),
            0.0,
            style.transform,
            halo_mat,
        )?;
    }

    Ok(())
}

/// Emits a vertical 3D analytical text caret `Capsule` inside an input field.
fn emit_caret_capsule(
    ctx: &mut CompileCtx<'_>,
    node_id: NodeId,
    x: f64,
    y_bot: f64,
    y_top: f64,
    z: f64,
    color: OklchColor,
) -> Result<(), VuxError> {
    let mat = CompileCtx::solid_material(color, color, 0.0, 0.0);
    ctx.emit_capsule(
        node_id,
        Vec3::new(x, y_bot, z),
        Vec3::new(x, y_top, z),
        0.75,
        mat,
    )?;
    Ok(())
}

/// Emits a Top-Layer `ExtrudedRoundedRect` panel (clamped SDF invariants + exact AABB).
#[allow(clippy::too_many_arguments)]
fn emit_top_layer_slab(
    ctx: &mut CompileCtx<'_>,
    node_id: NodeId,
    center: Vec3,
    half_xy: [f64; 2],
    corner_radius: f64,
    half_depth_z: f64,
    material: MaterialStyle,
) -> u32 {
    let hx = half_xy[0].max(1.0e-4);
    let hy = half_xy[1].max(1.0e-4);
    let hz = half_depth_z.max(0.5);
    let cr = corner_radius.clamp(0.0, hx.min(hy));
    let br = (cr * 0.25).min(hz);
    let aabb = Aabb3D {
        min: Vec3::new(center.x - hx, center.y - hy, center.z - hz),
        max: Vec3::new(center.x + hx, center.y + hy, center.z + hz),
    };
    ctx.emit_top_layer_primitive(
        node_id,
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy: [hx, hy],
            corner_radius: cr,
            half_depth_z: hz,
            bevel_radius: br,
        },
        Transform3D::IDENTITY,
        aabb,
        material,
    )
}

/// Emits an analytical 3D ISO-8601 proleptic Gregorian calendar grid using `layout3d::month_calendar_grid`.
fn emit_calendar_grid_3d(
    ctx: &mut CompileCtx<'_>,
    node_id: NodeId,
    style: &ComputedStyle3D,
    anchor_x: f64,
    anchor_top_y: f64,
    z_top: f64,
    date: IsoDate,
) -> Result<(), VuxError> {
    let Some(grid) = month_calendar_grid(date.year, date.month) else {
        return Ok(());
    };

    let cell_w = 24.0;
    let cell_h = 20.0;
    let pad = 8.0;
    let header_h = 22.0;
    let panel_w = 7.0 * cell_w + 2.0 * pad;
    let panel_h = 6.0 * cell_h + header_h + 2.0 * pad;
    let panel_cx = anchor_x + 0.5 * panel_w;
    let panel_cy = anchor_top_y - 0.5 * panel_h;

    let panel_mat = CompileCtx::solid_material(COL_PANEL_TOP_LAYER, COL_BORDER_DEFAULT, 1.25, 1.5);
    emit_top_layer_slab(
        ctx,
        node_id,
        Vec3::new(panel_cx, panel_cy, z_top),
        [0.5 * panel_w, 0.5 * panel_h],
        6.0,
        2.0,
        panel_mat,
    );

    // Header label `YYYY-MM`
    let hdr = format!("{:04}-{:02}", date.year, date.month);
    let hdr_fs = scaled_font_style(ctx, style, 11.0, 600);
    let _ = ctx.emit_text_run(
        node_id,
        &hdr,
        Vec3::new(anchor_x + pad, anchor_top_y - pad - 14.0, z_top + 2.5),
        hdr_fs,
        COL_TEXT_PRIMARY,
    )?;

    // 6 x 7 Monday-first day cells
    let day_fs = scaled_font_style(ctx, style, 9.5, 400);
    for (r, row) in grid.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let Some(day_num) = *cell else {
                continue;
            };
            let cx = anchor_x + pad + (c as f64 + 0.5) * cell_w;
            let cy = anchor_top_y - pad - header_h - (r as f64 + 0.5) * cell_h;
            let is_selected = day_num == date.day;
            let cell_fill = if is_selected {
                COL_ACCENT_PRIMARY
            } else {
                COL_TILE_IDLE
            };
            let cell_mat = CompileCtx::solid_material(cell_fill, COL_BORDER_DEFAULT, 0.5, 0.5);
            ctx.emit_extruded_rounded_rect(
                node_id,
                Vec3::new(cx, cy, z_top + 1.0),
                [0.44 * cell_w, 0.42 * cell_h],
                3.0,
                0.75,
                0.25,
                Transform3D::IDENTITY,
                cell_mat,
            )?;
            let label = format!("{day_num}");
            let _ = ctx.emit_text_run(
                node_id,
                &label,
                Vec3::new(cx - 5.0, cy - 3.5, z_top + 2.2),
                day_fs,
                COL_TEXT_PRIMARY,
            )?;
        }
    }

    Ok(())
}

/// Emits a 3D radial clock dial (`Torus` face + 12 radial tick capsules + hour/minute `Capsule` hands + center `Sphere`).
fn emit_radial_clock_3d(
    ctx: &mut CompileCtx<'_>,
    node_id: NodeId,
    center: Vec3,
    radius: f64,
    hour: u8,
    minute: u8,
) -> Result<(), VuxError> {
    let r = radius.max(12.0);
    let dial_mat = CompileCtx::solid_material(COL_PANEL_TOP_LAYER, COL_BORDER_FOCUS, 1.0, 0.5);
    ctx.emit_torus(node_id, center, Vec3::Z, r, (r * 0.08).max(1.0), dial_mat)?;

    // 12 radial tick marks around the clock torus
    let tick_mat = CompileCtx::solid_material(COL_TEXT_MUTED, COL_TEXT_MUTED, 0.0, 0.0);
    for k in 0..12u8 {
        let angle = FRAC_PI_2 - TAU * ((k as f64) / 12.0);
        let (sa, ca) = sincos_f64(angle);
        let inner = r * 0.78;
        let outer = r * 0.90;
        ctx.emit_capsule(
            node_id,
            Vec3::new(center.x + ca * inner, center.y + sa * inner, center.z + 1.0),
            Vec3::new(center.x + ca * outer, center.y + sa * outer, center.z + 1.0),
            0.7,
            tick_mat,
        )?;
    }

    // Hour hand capsule
    let hour_frac = (((hour % 12) as f64) + (minute as f64) / 60.0) / 12.0;
    let hour_ang = FRAC_PI_2 - TAU * hour_frac;
    let (sh, ch) = sincos_f64(hour_ang);
    let hour_mat = CompileCtx::solid_material(COL_TEXT_PRIMARY, COL_TEXT_PRIMARY, 0.0, 0.0);
    ctx.emit_capsule(
        node_id,
        center + Vec3::new(0.0, 0.0, 1.5),
        Vec3::new(
            center.x + ch * r * 0.48,
            center.y + sh * r * 0.48,
            center.z + 1.5,
        ),
        1.4,
        hour_mat,
    )?;

    // Minute hand capsule
    let min_ang = FRAC_PI_2 - TAU * ((minute as f64) / 60.0);
    let (sm, cm) = sincos_f64(min_ang);
    let min_mat = CompileCtx::solid_material(COL_BORDER_FOCUS, COL_BORDER_FOCUS, 0.0, 0.0);
    ctx.emit_capsule(
        node_id,
        center + Vec3::new(0.0, 0.0, 2.0),
        Vec3::new(
            center.x + cm * r * 0.72,
            center.y + sm * r * 0.72,
            center.z + 2.0,
        ),
        1.0,
        min_mat,
    )?;

    // Center axle pin sphere
    let pin_mat = CompileCtx::solid_material(COL_ACCENT_PRIMARY, COL_THUMB, 0.5, 0.0);
    ctx.emit_sphere(node_id, center + Vec3::new(0.0, 0.0, 2.5), 2.2, pin_mat)?;

    Ok(())
}

// ============================================================================
// 15 Form Container & Control Element Compilers (T-HTML-W4-001 .. 015)
// ============================================================================

fn compile_form(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    ensure_form_state(ctx, node.id);

    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        let fill = if style.background.a > 0.02 {
            style.background
        } else {
            OklchColor::new(0.16, 0.012, 4.45, 0.92)
        };
        let border = if style.border_width > 0.0 {
            style.border_color
        } else {
            COL_BORDER_DEFAULT
        };
        let mat = CompileCtx::solid_material(fill, border, style.border_width.max(1.0), 1.0);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [0.5 * lbox.width, 0.5 * lbox.height],
            style.border_radius.max(6.0),
            (0.5 * lbox.depth.max(2.0)).max(1.0),
            1.0,
            style.transform,
            mat,
        )?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_form(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w)",
        lbox.x, lbox.y, lbox.z, lbox.width, lbox.height, lbox.depth
    );
    let sdf_eq = format!(
        "f_slab(p - c; [{:.2},{:.2}], r={:.2}, hz={:.2})",
        0.5 * lbox.width,
        0.5 * lbox.height,
        style.border_radius.max(6.0),
        0.5 * lbox.depth.max(2.0)
    );
    let depth_eq = format!("z_form = {:.2} + dz_0", lbox.z);

    let rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Form),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "FSM(Pristine->Dirty->Valid/Invalid->Submitted)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::Descend)
}

fn compile_label(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        let fill = if style.background.a > 0.02 {
            style.background
        } else {
            OklchColor::new(0.18, 0.01, 4.45, 0.15)
        };
        let mat = CompileCtx::solid_material(fill, COL_TRANSPARENT, 0.0, 0.0);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [0.5 * lbox.width, 0.5 * lbox.height],
            style.border_radius,
            (0.5 * lbox.depth.max(1.0)).max(0.5),
            0.0,
            style.transform,
            mat,
        )?;
    }

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Label),
        node.interactive_flags(),
        SpringParams {
            omega0: 24.0,
            zeta: 0.90,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::default(),
        0.0,
    )?;

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_label(u,v) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,0)",
        lbox.x, lbox.y, lbox.z, lbox.width, lbox.height
    );
    let sdf_eq = format!(
        "min(f_slab(p; [{:.2},{:.2}]), f_glyph(p; s={:.2}))",
        0.5 * lbox.width,
        0.5 * lbox.height,
        style.font_size
    );
    let depth_eq = format!("z_label = {:.2}", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Label),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(0.90)*(24)*u' + 24^2*u = 0 (pointer-forward)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    if let Some(target_id) = node.attr("for")
        && let Some(target) = ctx.dom.get_by_html_id(target_id)
    {
        rec.attributes
            .insert(String::from("data-vux-target-node"), format!("{}", target.id.0));
    }
    rec.text_content = String::from(ctx.dom.collect_text_content(node.id).trim());
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::Descend)
}

fn compile_button(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let pressed = node
        .attr("aria-pressed")
        .is_some_and(|v| v.eq_ignore_ascii_case("true"));
    let init_dz = if pressed { -0.8 } else { 0.0 };
    let spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Button),
        node.interactive_flags(),
        snappy_tap_spring(),
        SpringState::new(Vec3::new(0.0, 0.0, init_dz), Vec3::ZERO),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, pressed, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let dz = spring.spring_current.pos.z;
    let btn_type = node.attr("type").unwrap_or("submit");
    let is_primary = btn_type.eq_ignore_ascii_case("submit");
    let fill = if disabled {
        COL_TRAY_DISABLED_BG
    } else if style.background.a > 0.05 {
        style.background
    } else if is_primary {
        COL_ACCENT_PRIMARY
    } else {
        COL_ACCENT_SECONDARY
    };
    let border = if disabled {
        COL_BORDER_DISABLED
    } else {
        COL_BORDER_FOCUS
    };

    if can_draw(ctx, lbox) {
        let hz = (0.5 * lbox.depth.max(4.0)).max(1.5);
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let cr = style.border_radius.max(6.0).min(hx.min(hy));
        let br = (cr * 0.3).min(hz * 0.5);
        let mat = CompileCtx::solid_material(fill, border, style.border_width.max(1.25), br);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center() + Vec3::new(0.0, 0.0, CONTROL_Z_BIAS + dz),
            [hx, hy],
            cr,
            hz,
            br,
            style.transform,
            mat,
        )?;
    }

    let elem_children = has_element_children(ctx.dom, node);
    let label_txt = String::from(ctx.dom.collect_text_content(node.id).trim());
    if !elem_children && !label_txt.is_empty() && can_draw(ctx, lbox) {
        let fs = scaled_font_style(ctx, &style, (style.font_size * 0.92).min(lbox.height * 0.65), 600);
        let fitted = truncate_to_fit(&label_txt, (lbox.width - 12.0).max(8.0), fs.size_em);
        let text_col = if disabled {
            COL_TEXT_DISABLED
        } else {
            COL_TEXT_PRIMARY
        };
        let _ = ctx.emit_text_run(
            node.id,
            &fitted,
            Vec3::new(
                lbox.x + 8.0,
                lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                lbox.front_z() + CONTROL_Z_BIAS + TEXT_Z_BIAS + dz,
            ),
            fs,
            text_col,
        )?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_btn(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w)",
        lbox.x, lbox.y, lbox.z, lbox.width, lbox.height, lbox.depth
    );
    let sdf_eq = format!(
        "f_slab(p - c; [{:.2},{:.2}], r={:.2}, hz={:.2}, rb={:.2})",
        0.5 * lbox.width,
        0.5 * lbox.height,
        style.border_radius.max(6.0),
        0.5 * lbox.depth.max(4.0),
        1.0
    );
    let depth_eq = format!(
        "z_btn = {:.2} + 2*dz_0 + dz_press(t={:.3})",
        lbox.z, ctx.time_sec
    );

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Button),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(0.85)*(28)*u' + 28^2*u = 0 (Snappy Tap)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = label_txt;
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);

    if elem_children {
        Ok(ChildControl::Descend)
    } else {
        Ok(ChildControl::SkipChildren)
    }
}

/// Iteratively collects all `<option>`, `<optgroup>`, and `<selectedcontent>` descendants of `<select>`.
struct SelectParts {
    options: Vec<NodeId>,
    optgroups: Vec<NodeId>,
    selectedcontent: Option<NodeId>,
}

fn collect_select_parts(dom: &DomTree, select_id: NodeId) -> SelectParts {
    let mut parts = SelectParts {
        options: Vec::new(),
        optgroups: Vec::new(),
        selectedcontent: None,
    };
    let mut stack: Vec<NodeId> = Vec::with_capacity(16);
    if let Some(sel) = dom.get(select_id) {
        for &cid in sel.children.iter().rev() {
            stack.push(cid);
        }
    }
    while let Some(id) = stack.pop() {
        let Some(n) = dom.get(id) else {
            continue;
        };
        match n.html_tag() {
            Some(HtmlTag::Option) => {
                parts.options.push(id);
                continue;
            }
            Some(HtmlTag::Optgroup) => {
                parts.optgroups.push(id);
            }
            Some(HtmlTag::SelectedContent) => {
                if parts.selectedcontent.is_none() {
                    parts.selectedcontent = Some(id);
                }
                continue;
            }
            _ => {}
        }
        for &cid in n.children.iter().rev() {
            stack.push(cid);
        }
    }
    parts
}

fn resolve_selected_option(dom: &DomTree, options: &[NodeId]) -> Option<(usize, NodeId)> {
    // WHATWG: last `<option selected>` wins for single select; else first non-disabled option; else first option.
    let mut selected: Option<(usize, NodeId)> = None;
    for (i, &oid) in options.iter().enumerate() {
        if let Some(opt) = dom.get(oid)
            && opt.has_attr("selected")
        {
            selected = Some((i, oid));
        }
    }
    if selected.is_some() {
        return selected;
    }
    for (i, &oid) in options.iter().enumerate() {
        if !is_control_effectively_disabled(dom, oid) {
            return Some((i, oid));
        }
    }
    options.first().copied().map(|oid| (0, oid))
}

fn option_display_label(dom: &DomTree, opt_id: NodeId) -> String {
    let Some(opt) = dom.get(opt_id) else {
        return String::new();
    };
    if let Some(lbl) = opt.attr("label")
        && !lbl.trim().is_empty()
    {
        return String::from(lbl.trim());
    }
    let txt = dom.collect_text_content(opt_id);
    let trimmed = txt.trim();
    if !trimmed.is_empty() {
        String::from(trimmed)
    } else {
        String::from(opt.attr("value").unwrap_or(""))
    }
}

/// Clones the active `<option>`'s semantic text and child sub-elements into `<selectedcontent>`'s
/// local coordinate frame (strictly semantic clone, zero pointer aliasing).
fn emit_selectedcontent_clone(
    ctx: &mut CompileCtx<'_>,
    sc_node: &DomNode,
    active_opt_id: Option<NodeId>,
    trigger_box: LayoutBox3D,
    style: &ComputedStyle3D,
    disabled: bool,
) -> Result<(), VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let mut cloned_text = String::new();
    let mut cloned_sub_tags: Vec<String> = Vec::new();

    if let Some(opt_id) = active_opt_id {
        cloned_text = option_display_label(ctx.dom, opt_id);
        // Iteratively inspect sub-elements inside the active `<option>` to clone rich badges/spans
        let mut stack: Vec<NodeId> = Vec::new();
        if let Some(opt_node) = ctx.dom.get(opt_id) {
            for &cid in opt_node.children.iter().rev() {
                stack.push(cid);
            }
        }
        let mut badge_offset_x = 0.0f64;
        while let Some(cid) = stack.pop() {
            let Some(child) = ctx.dom.get(cid) else {
                continue;
            };
            if let Some(ctag) = child.html_tag() {
                cloned_sub_tags.push(String::from(ctag.tag_name()));
                if can_draw(ctx, trigger_box) {
                    // Emit compact cloned semantic accent chip inside `<selectedcontent>` frame
                    let chip_x = trigger_box.x + 12.0 + badge_offset_x;
                    let chip_y = trigger_box.y + 0.5 * trigger_box.height;
                    let chip_mat = CompileCtx::solid_material(
                        COL_ACCENT_SECONDARY,
                        COL_BORDER_FOCUS,
                        0.75,
                        0.5,
                    );
                    ctx.emit_extruded_rounded_rect(
                        sc_node.id,
                        Vec3::new(chip_x, chip_y, trigger_box.front_z() + 0.25),
                        [4.0, 4.0],
                        2.0,
                        0.5,
                        0.2,
                        Transform3D::IDENTITY,
                        chip_mat,
                    )?;
                    badge_offset_x += 10.0;
                }
            }
            for &gc in child.children.iter().rev() {
                stack.push(gc);
            }
        }

        if !cloned_text.is_empty() && can_draw(ctx, trigger_box) {
            let fs = scaled_font_style(ctx, style, (style.font_size * 0.9).min(trigger_box.height * 0.6), 500);
            let text_x = trigger_box.x + 10.0 + badge_offset_x;
            let avail_w = (trigger_box.width - 32.0 - badge_offset_x).max(8.0);
            let fitted = truncate_to_fit(&cloned_text, avail_w, fs.size_em);
            let col = if disabled {
                COL_TEXT_DISABLED
            } else {
                COL_TEXT_PRIMARY
            };
            let _ = ctx.emit_text_run(
                sc_node.id,
                &fitted,
                Vec3::new(
                    text_x,
                    trigger_box.y + 0.5 * (trigger_box.height - fs.size_em * 0.7),
                    trigger_box.front_z() + CONTROL_Z_BIAS + TEXT_Z_BIAS,
                ),
                fs,
                col,
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_selectedcontent(u,v) = clone_local(option_active -> ({:.2},{:.2},{:.2}))",
        trigger_box.x, trigger_box.y, trigger_box.front_z()
    );
    let sdf_eq = "f_selectedcontent(p) = f_cloned_option_local(T_select^-1 * p)";
    let depth_eq = format!("z_selectedcontent = {:.2} + 0.5*dz_0", trigger_box.front_z());

    let mut rec = SemanticElementRecord::from_dom_node(
        sc_node,
        VuxElementKind::Html(HtmlTag::SelectedContent),
        trigger_box,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "Atomic clone update on <option> selection change",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = cloned_text.clone();
    rec.attributes
        .insert(String::from("data-vux-cloned-text"), cloned_text);
    if let Some(oid) = active_opt_id {
        rec.attributes
            .insert(String::from("data-vux-cloned-option-id"), format!("{}", oid.0));
    }
    if !cloned_sub_tags.is_empty() {
        rec.attributes.insert(
            String::from("data-vux-cloned-subtags"),
            cloned_sub_tags.join(","),
        );
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

fn compile_select(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);
    let is_open = node.has_attr("open")
        || node.has_attr("multiple")
        || node
            .attr("size")
            .and_then(|s| s.trim().parse::<u32>().ok())
            .is_some_and(|n| n > 1);

    let parts = collect_select_parts(ctx.dom, node.id);
    let selected = resolve_selected_option(ctx.dom, &parts.options);
    record_form_value(
        ctx,
        node,
        FormControlValue::SelectedIndex(selected.map(|(idx, _)| idx)),
    );

    if node.has_attr("required") && selected.is_none() {
        record_validation_error(ctx, node, "selection required");
    }

    // Critically damped (zeta == 1.0) drawer spring -> GUARANTEED non-negative height!
    let drawer_spring = critical_spring(22.0);
    let init_u = if is_open { Vec3::new(0.0, -1.0, 0.0) } else { Vec3::ZERO };
    let spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Select),
        node.interactive_flags(),
        drawer_spring,
        SpringState::new(init_u, Vec3::ZERO),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, is_open, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let open_frac = if is_open {
        (1.0 + spring.spring_current.pos.y).clamp(0.05, 1.0)
    } else {
        0.0
    };

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        emit_input_tray(ctx, node, lbox, &style, style.border_radius.max(6.0), disabled, false, is_open)?;

        // Analytical chevron polyline (rotated by theta in [0, PI] via critically damped open_frac)
        let theta = PI * open_frac;
        let (st, ct) = sincos_f64(theta);
        let chev_c = Vec3::new(
            lbox.right() - 14.0,
            lbox.y + 0.5 * lbox.height,
            lbox.front_z() + CONTROL_Z_BIAS + 0.3,
        );
        let rot = |dx: f64, dy: f64| -> Vec3 {
            Vec3::new(
                chev_c.x + dx * ct - dy * st,
                chev_c.y + dx * st + dy * ct,
                chev_c.z,
            )
        };
        let chev_col = if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY };
        let chev_mat = CompileCtx::solid_material(chev_col, chev_col, 1.5, 0.0);
        ctx.emit_capsule(node.id, rot(-4.0, 2.0), rot(0.0, -2.5), 0.8, chev_mat)?;
        ctx.emit_capsule(node.id, rot(0.0, -2.5), rot(4.0, 2.0), 0.8, chev_mat)?;
    }

    // Clone into `<selectedcontent>` if present, otherwise emit active option text directly
    if let Some(sc_id) = parts.selectedcontent {
        if let Some(sc_node) = ctx.dom.get(sc_id) {
            emit_selectedcontent_clone(ctx, sc_node, selected.map(|(_, id)| id), lbox, &style, disabled)?;
        }
    } else if let Some((_, opt_id)) = selected {
        let lbl = option_display_label(ctx.dom, opt_id);
        if !lbl.is_empty() && can_draw(ctx, lbox) {
            let fs = scaled_font_style(ctx, &style, (style.font_size * 0.9).min(lbox.height * 0.6), 400);
            let fitted = truncate_to_fit(&lbl, (lbox.width - 32.0).max(8.0), fs.size_em);
            let col = if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY };
            let _ = ctx.emit_text_run(
                node.id,
                &fitted,
                Vec3::new(
                    lbox.x + 10.0,
                    lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                    lbox.front_z() + CONTROL_Z_BIAS + TEXT_Z_BIAS,
                ),
                fs,
                col,
            )?;
        }
    }

    // Emit Top-Layer dropdown menu when open & emit SemanticElementRecords for optgroups/options
    let row_h = 26.0;
    let total_rows = (parts.optgroups.len() + parts.options.len()).max(1);
    let full_menu_h = (total_rows as f64) * row_h + 8.0;
    let menu_h = (full_menu_h * open_frac).max(1.0e-4);
    let z_top = if is_open && can_draw(ctx, lbox) {
        let zt = ctx.z_allocator.alloc_top_layer_z();
        let panel_mat = CompileCtx::solid_material(COL_PANEL_TOP_LAYER, COL_BORDER_FOCUS, 1.25, 1.5);
        emit_top_layer_slab(
            ctx,
            node.id,
            Vec3::new(lbox.x + 0.5 * lbox.width, lbox.y - 4.0 - 0.5 * menu_h, zt),
            [0.5 * lbox.width, 0.5 * menu_h],
            6.0,
            2.0,
            panel_mat,
        );
        Some(zt)
    } else {
        None
    };

    // Emit optgroup & option semantic records (and Top-Layer row primitives when open)
    let mut row_cursor_y = lbox.y - 8.0;
    for &og_id in &parts.optgroups {
        if let Some(og_node) = ctx.dom.get(og_id) {
            emit_optgroup_record_and_geom(ctx, og_node, lbox, row_cursor_y, row_h, z_top, &style)?;
            row_cursor_y -= row_h;
        }
    }
    for (idx, &opt_id) in parts.options.iter().enumerate() {
        if let Some(opt_node) = ctx.dom.get(opt_id) {
            let is_sel = selected.is_some_and(|(sidx, _)| sidx == idx);
            emit_option_record_and_geom(ctx, opt_node, lbox, row_cursor_y, row_h, z_top, is_sel, &style)?;
            row_cursor_y -= row_h;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_select(u,v) = trigger({:.2},{:.2}) U drawer_top(h={:.4} >= 1e-4)",
        lbox.width, lbox.height, menu_h
    );
    let sdf_eq = format!(
        "min(f_slab_trigger, f_slab_drawer(hy=max(1e-4, {:.4})))",
        0.5 * menu_h
    );
    let depth_eq = match z_top {
        Some(zt) => format!("z_trigger={:.2}, z_top={:.2}", lbox.z, zt),
        None => format!("z_trigger={:.2}", lbox.z),
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Select),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(22)*u' + 22^2*u = 0 (critically damped >= 0)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    if let Some((_, oid)) = selected {
        rec.text_content = option_display_label(ctx.dom, oid);
    }
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}

fn compile_selectedcontent_standalone(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    // Walk up iteratively to find enclosing `<select>`
    let mut cur = node.parent;
    let mut active_opt = None;
    let mut steps = 0usize;
    while let Some(pid) = cur {
        if steps >= ctx.dom.nodes.len() {
            break;
        }
        steps += 1;
        if let Some(anc) = ctx.dom.get(pid) {
            if anc.html_tag() == Some(HtmlTag::Select) {
                let parts = collect_select_parts(ctx.dom, pid);
                active_opt = resolve_selected_option(ctx.dom, &parts.options).map(|(_, id)| id);
                break;
            }
            cur = anc.parent;
        } else {
            break;
        }
    }
    emit_selectedcontent_clone(ctx, node, active_opt, lbox, &style, false)?;
    Ok(ChildControl::SkipChildren)
}

fn compile_datalist(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let mut suggestions: Vec<String> = Vec::new();
    for &cid in &node.children {
        if let Some(child) = ctx.dom.get(cid)
            && child.html_tag() == Some(HtmlTag::Option)
        {
            let val = child
                .attr("value")
                .map(String::from)
                .unwrap_or_else(|| option_display_label(ctx.dom, cid));
            if !val.is_empty() {
                suggestions.push(val);
            }
        }
    }

    let is_open = node.has_attr("open");
    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Datalist),
        node.interactive_flags(),
        critical_spring(20.0),
        SpringState::default(),
        0.0,
    )?;

    if is_open && !suggestions.is_empty() && !ctx.viewport.is_degenerate_zero() {
        let z_top = ctx.z_allocator.alloc_top_layer_z();
        let w = lbox.width.max(160.0);
        let h = ((suggestions.len() as f64) * 24.0 + 8.0).max(28.0);
        let mat = CompileCtx::solid_material(COL_PANEL_TOP_LAYER, COL_BORDER_DEFAULT, 1.0, 1.0);
        emit_top_layer_slab(
            ctx,
            node.id,
            Vec3::new(lbox.x + 0.5 * w, lbox.y - 0.5 * h, z_top),
            [0.5 * w, 0.5 * h],
            5.0,
            1.5,
            mat,
        );
        let fs = scaled_font_style(ctx, &style, 12.0, 400);
        for (i, s) in suggestions.iter().enumerate() {
            let _ = ctx.emit_text_run(
                node.id,
                s,
                Vec3::new(lbox.x + 8.0, lbox.y - 20.0 - (i as f64) * 24.0, z_top + 2.0),
                fs,
                COL_TEXT_PRIMARY,
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Datalist),
        lbox,
        ElementEquations {
            boundary: "B_datalist = emptyset (inert) | DynamicSlab(Top-Layer when open)",
            sdf: "f_datalist = emptyset | f_slab_popover",
            depth: "z_datalist = emptyset | z_top",
            kinematics: "u'' + 2*(1.0)*(20)*u' + 20^2*u = 0 (prefix filter FSM)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.attributes
        .insert(String::from("data-vux-options"), suggestions.join("|"));
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}

fn emit_optgroup_record_and_geom(
    ctx: &mut CompileCtx<'_>,
    node: &DomNode,
    parent_box: LayoutBox3D,
    row_top_y: f64,
    row_h: f64,
    z_top: Option<f64>,
    style: &ComputedStyle3D,
) -> Result<(), VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let label = node.attr("label").unwrap_or("");
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    if let Some(zt) = z_top {
        let w = parent_box.width.max(80.0);
        let div_mat = CompileCtx::solid_material(COL_BORDER_DEFAULT, COL_BORDER_DEFAULT, 0.0, 0.0);
        ctx.emit_capsule(
            node.id,
            Vec3::new(parent_box.x + 6.0, row_top_y - 2.0, zt + 2.2),
            Vec3::new(parent_box.x + w - 6.0, row_top_y - 2.0, zt + 2.2),
            0.5,
            div_mat,
        )?;
        if !label.is_empty() {
            let fs = scaled_font_style(ctx, style, 11.0, 700);
            let _ = ctx.emit_text_run(
                node.id,
                label,
                Vec3::new(parent_box.x + 8.0, row_top_y - row_h + 7.0, zt + 2.4),
                fs,
                if disabled { COL_TEXT_DISABLED } else { COL_TEXT_MUTED },
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Optgroup),
        ctx.layout_box(node.id),
        ElementEquations {
            boundary: "B_optgroup = divider_capsule U bold_label_header",
            sdf: "min(f_slab_group, f_cap_divider)",
            depth: "z_optgroup = z_select_menu + 0.5*dz_0",
            kinematics: "Static group container (propagates disabled)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = String::from(label);
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

fn compile_optgroup_standalone(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let z = if can_draw(ctx, lbox) {
        Some(lbox.front_z())
    } else {
        None
    };
    emit_optgroup_record_and_geom(ctx, node, lbox, lbox.top(), lbox.height.max(24.0), z, &style)?;
    Ok(ChildControl::Descend)
}

#[allow(clippy::too_many_arguments)]
fn emit_option_record_and_geom(
    ctx: &mut CompileCtx<'_>,
    node: &DomNode,
    parent_box: LayoutBox3D,
    row_top_y: f64,
    row_h: f64,
    z_top: Option<f64>,
    is_selected: bool,
    style: &ComputedStyle3D,
) -> Result<(), VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);
    let label = option_display_label(ctx.dom, node.id);

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Option),
        node.interactive_flags(),
        SpringParams {
            omega0: 28.0,
            zeta: 0.90,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::default(),
        0.0,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, is_selected, false, false);

    if let Some(zt) = z_top {
        let w = parent_box.width.max(80.0);
        let row_cy = row_top_y - 0.5 * row_h;
        let fill = if is_selected {
            COL_ACCENT_PRIMARY
        } else {
            COL_TILE_IDLE
        };
        let row_mat = CompileCtx::solid_material(fill, COL_TRANSPARENT, 0.0, 0.5);
        ctx.emit_extruded_rounded_rect(
            node.id,
            Vec3::new(parent_box.x + 0.5 * w, row_cy, zt + 1.5),
            [0.5 * w - 4.0, 0.5 * row_h - 2.0],
            4.0,
            0.75,
            0.25,
            Transform3D::IDENTITY,
            row_mat,
        )?;
        if is_selected {
            let ck_mat = CompileCtx::solid_material(COL_TEXT_PRIMARY, COL_TEXT_PRIMARY, 1.2, 0.0);
            let x0 = parent_box.x + w - 18.0;
            ctx.emit_capsule(
                node.id,
                Vec3::new(x0, row_cy, zt + 2.5),
                Vec3::new(x0 + 3.0, row_cy - 3.0, zt + 2.5),
                0.8,
                ck_mat,
            )?;
            ctx.emit_capsule(
                node.id,
                Vec3::new(x0 + 3.0, row_cy - 3.0, zt + 2.5),
                Vec3::new(x0 + 8.5, row_cy + 3.5, zt + 2.5),
                0.8,
                ck_mat,
            )?;
        }
        if !label.is_empty() {
            let fs = scaled_font_style(ctx, style, 12.0, if is_selected { 600 } else { 400 });
            let _ = ctx.emit_text_run(
                node.id,
                &label,
                Vec3::new(parent_box.x + 12.0, row_cy - 4.0, zt + 2.5),
                fs,
                if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY },
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Option),
        ctx.layout_box(node.id),
        ElementEquations {
            boundary: "B_option = row_slab U checkmark_polyline(if selected)",
            sdf: "min(f_slab_row, f_cap_check_1, f_cap_check_2)",
            depth: "z_option = z_menu + dz_0",
            kinematics: "u'' + 2*(0.90)*(28)*u' + 28^2*u = 0",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = label;
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

fn compile_option_standalone(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let z = if can_draw(ctx, lbox) {
        Some(lbox.front_z())
    } else {
        None
    };
    emit_option_record_and_geom(
        ctx,
        node,
        lbox,
        lbox.top(),
        lbox.height.max(24.0),
        z,
        node.has_attr("selected"),
        &style,
    )?;
    Ok(ChildControl::SkipChildren)
}

/// Deterministic multi-line line wrapper for `<textarea>` splitting on `\n` and width.
fn wrap_multiline_text(text: &str, max_chars_per_line: usize) -> Vec<String> {
    let cap = max_chars_per_line.max(1);
    let mut lines = Vec::new();
    for hard_line in text.split('\n') {
        let clean = hard_line.trim_end_matches('\r');
        if clean.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut cur = String::new();
        let mut cur_len = 0usize;
        for ch in clean.chars() {
            if cur_len >= cap {
                lines.push(cur);
                cur = String::new();
                cur_len = 0;
            }
            cur.push(ch);
            cur_len += 1;
        }
        lines.push(cur);
    }
    lines
}

fn compile_textarea(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);
    let raw_text = ctx.dom.collect_text_content(node.id);
    record_form_value(ctx, node, FormControlValue::Text(raw_text.clone()));

    let mut invalid = false;
    if node.has_attr("required") && raw_text.trim().is_empty() {
        record_validation_error(ctx, node, "textarea value required");
        invalid = true;
    }
    if let Some(minl) = node.attr("minlength").and_then(|s| s.trim().parse::<usize>().ok())
        && !raw_text.is_empty()
        && raw_text.chars().count() < minl
    {
        record_validation_error(ctx, node, "textarea shorter than minlength");
        invalid = true;
    }
    if let Some(maxl) = node.attr("maxlength").and_then(|s| s.trim().parse::<usize>().ok())
        && raw_text.chars().count() > maxl
    {
        record_validation_error(ctx, node, "textarea exceeds maxlength");
        invalid = true;
    }

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Textarea),
        node.interactive_flags(),
        critical_spring(28.0),
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        emit_input_tray(ctx, node, lbox, &style, style.border_radius.max(6.0), disabled, invalid, false)?;

        let pad_x = 10.0;
        let pad_y = 8.0;
        let inner_w = (lbox.width - 2.0 * pad_x).max(16.0);
        let inner_h = (lbox.height - 2.0 * pad_y).max(12.0);
        let fs = scaled_font_style(ctx, &style, style.font_size.min(15.0), 400);
        let line_h = (fs.size_em * 1.35).max(12.0);
        let max_chars = floor_f64((inner_w / (fs.size_em * 0.58).max(4.0)).max(1.0)) as usize;
        let max_lines = (floor_f64((inner_h / line_h).max(1.0)) as usize).max(1);

        let (display_src, is_placeholder) = if !raw_text.is_empty() {
            (raw_text.as_str(), false)
        } else {
            (node.attr("placeholder").unwrap_or(""), true)
        };

        let wrapped = wrap_multiline_text(display_src, max_chars);
        let text_col = if disabled {
            COL_TEXT_DISABLED
        } else if is_placeholder {
            COL_TEXT_MUTED
        } else {
            COL_TEXT_PRIMARY
        };

        let mut last_line_y = lbox.top() - pad_y - fs.size_em;
        let mut last_line_chars = 0usize;
        for (idx, line) in wrapped.iter().take(max_lines).enumerate() {
            // Right-handed +Y UP: subsequent lines step DOWNWARD (-idx * line_h)
            let y_base = lbox.top() - pad_y - fs.size_em - (idx as f64) * line_h;
            last_line_y = y_base;
            last_line_chars = line.chars().count();
            if !line.is_empty() {
                let _ = ctx.emit_text_run(
                    node.id,
                    line,
                    Vec3::new(lbox.x + pad_x, y_base, lbox.front_z() + TEXT_Z_BIAS),
                    fs,
                    text_col,
                )?;
            }
        }

        // Caret capsule at end of active text
        if !disabled {
            let caret_x = (lbox.x + pad_x + (last_line_chars as f64) * fs.size_em * 0.58)
                .min(lbox.right() - pad_x);
            emit_caret_capsule(
                ctx,
                node.id,
                caret_x,
                last_line_y - 2.0,
                last_line_y + fs.size_em * 0.85,
                lbox.front_z() + TEXT_Z_BIAS + 0.1,
                COL_BORDER_FOCUS,
            )?;
        }

        // Vectorized bottom-right corner resize grip capsules (3 parallel diagonal bars)
        let grip_mat = CompileCtx::solid_material(COL_TEXT_MUTED, COL_TEXT_MUTED, 0.0, 0.0);
        let gx = lbox.right() - 4.0;
        let gy = lbox.y + 4.0;
        let gz = lbox.front_z() + 0.3;
        for k in 0..3u8 {
            let off = (k as f64) * 3.5 + 3.0;
            ctx.emit_capsule(
                node.id,
                Vec3::new(gx - off, gy, gz),
                Vec3::new(gx, gy + off, gz),
                0.55,
                grip_mat,
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_textarea = well({:.2}x{:.2}) U resize_grip_3cap U caret_cap",
        lbox.width, lbox.height
    );
    let sdf_eq = "min(f_slab_well, f_cap_caret, min_k f_cap_grip_k)";
    let depth_eq = format!("z_textarea = {:.2} + 1.5*dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Textarea),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(28)*u' + 28^2*u = 0 (caret glide & resize)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = raw_text;
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}

fn compile_output(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let text = String::from(ctx.dom.collect_text_content(node.id).trim());
    record_form_value(ctx, node, FormControlValue::Text(text.clone()));

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Output),
        node.interactive_flags(),
        critical_spring(24.0),
        SpringState::default(),
        0.0,
    )?;

    if can_draw(ctx, lbox) {
        let mat = CompileCtx::solid_material(COL_TILE_IDLE, COL_BORDER_DEFAULT, 1.0, 0.5);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [0.5 * lbox.width, 0.5 * lbox.height],
            4.0,
            (0.5 * lbox.depth.max(2.0)).max(0.75),
            0.5,
            style.transform,
            mat,
        )?;
    }

    let elem_children = has_element_children(ctx.dom, node);
    if !elem_children && !text.is_empty() && can_draw(ctx, lbox) {
        let fs = scaled_font_style(ctx, &style, style.font_size.min(lbox.height * 0.75), 600);
        let _ = ctx.emit_text_run(
            node.id,
            &text,
            Vec3::new(
                lbox.x + 6.0,
                lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                lbox.front_z() + TEXT_Z_BIAS,
            ),
            fs,
            COL_TEXT_PRIMARY,
        )?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_output = badge_slab({:.2}x{:.2}) U glyph_run",
        lbox.width, lbox.height
    );
    let sdf_eq = "min(f_slab_badge, f_glyph_readout)";
    let depth_eq = format!("z_output = {:.2} + 1.2*dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Output),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(24)*u' + 24^2*u = 0 (reactive pulse)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = text;
    ctx.emit_semantic_record(rec);
    if elem_children {
        Ok(ChildControl::Descend)
    } else {
        Ok(ChildControl::SkipChildren)
    }
}

fn compile_progress(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    // Guard max <= 0 or non-finite -> safe fallback 1.0 (zero div-by-zero!)
    let max_val = node
        .attr("max")
        .and_then(parse_finite_f64)
        .filter(|&m| m > 0.0)
        .unwrap_or(1.0);
    let raw_val = node
        .attr("value")
        .and_then(parse_finite_f64)
        .filter(|&v| v >= 0.0);

    let is_indeterminate = raw_val.is_none();

    // NEVER use zeta == 0 spring on indeterminate progress; use PeriodicOscillator!
    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Progress),
        node.interactive_flags(),
        critical_spring(18.0),
        SpringState::default(),
        0.0,
    )?;

    let (ratio, indet_center_frac) = if let Some(v) = raw_val {
        let r = (v / max_val).clamp(0.0, 1.0);
        record_form_value(ctx, node, FormControlValue::Number(r));
        (r, 0.0)
    } else {
        let osc = PeriodicOscillator::new(0.5, 0.35, 3.2, 0.0)?;
        let (pos, _vel) = osc.evaluate(ctx.time_sec)?;
        (0.0, pos.clamp(0.15, 0.85))
    };

    if can_draw(ctx, lbox) {
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let hz = (0.5 * lbox.depth.max(3.0)).max(1.0);
        let cr = hy.min(hx);
        let track_mat = CompileCtx::solid_material(COL_TRACK_BG, COL_BORDER_DEFAULT, 1.0, 0.5);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [hx, hy],
            cr,
            hz,
            0.5,
            style.transform,
            track_mat,
        )?;

        let fill_mat = CompileCtx::solid_material(COL_ACCENT_PRIMARY, COL_TRANSPARENT, 0.0, 0.5);
        if is_indeterminate {
            let seg_w = (lbox.width * 0.28).max(1.0);
            let cx = lbox.x + indet_center_frac * lbox.width;
            let inner_l = lbox.x + 2.0_f64.min(0.25 * lbox.width);
            let inner_r = (lbox.right() - 2.0_f64.min(0.25 * lbox.width)).max(inner_l);
            let x0 = (cx - 0.5 * seg_w).clamp(inner_l, inner_r);
            let x1 = (cx + 0.5 * seg_w).clamp(x0, inner_r);
            ctx.emit_capsule(
                node.id,
                Vec3::new(x0, lbox.y + hy, lbox.front_z() + 0.3),
                Vec3::new(x1, lbox.y + hy, lbox.front_z() + 0.3),
                (hy * 0.65).max(0.5),
                fill_mat,
            )?;
        } else if ratio > 0.0 {
            let fill_w = (lbox.width * ratio).max(2.0);
            let fill_hx = 0.5 * fill_w;
            let fill_hy = (hy - 1.5).max(1.0);
            ctx.emit_extruded_rounded_rect(
                node.id,
                Vec3::new(lbox.x + fill_hx, lbox.y + hy, lbox.front_z() + 0.25),
                [fill_hx, fill_hy],
                fill_hy.min(fill_hx),
                (hz * 0.6).max(0.5),
                0.25,
                style.transform,
                fill_mat,
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = if is_indeterminate {
        format!(
            "B_progress_indet(t={:.3}) = track U cap_glide(center_frac={:.4})",
            ctx.time_sec, indet_center_frac
        )
    } else {
        format!("B_progress_det = track U fill(ratio={:.4})", ratio)
    };
    let sdf_eq = if is_indeterminate {
        "min(f_slab_track, f_cap_oscillator(p; PeriodicOscillator(0.5, 0.35, 3.2)))"
    } else {
        "min(f_slab_track, f_slab_fill(p; clamp(value/max(max_attr, eps), 0, 1)))"
    };
    let depth_eq = format!("z_progress = {:.2} + 1.5*dz_0", lbox.z);
    let kin_eq = if is_indeterminate {
        "PeriodicOscillator: p(t) = 0.5 + 0.35 * cos(3.2 * t) (bounded finite, zero zeta==0 spring)"
    } else {
        "u'' + 2*(1.0)*(18)*u' + 18^2*u = 0 (critically damped determinate)"
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Progress),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: kin_eq,
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.attributes.insert(
        String::from("data-vux-indeterminate"),
        String::from(if is_indeterminate { "true" } else { "false" }),
    );
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}

fn compile_meter(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    // WHATWG §4.10.14 meter clamping with explicit min >= max div-by-zero guard
    let min_v = node.attr("min").and_then(parse_finite_f64).unwrap_or(0.0);
    let max_raw = node.attr("max").and_then(parse_finite_f64).unwrap_or(1.0);
    let max_v = if max_raw < min_v { min_v } else { max_raw };
    let val = node
        .attr("value")
        .and_then(parse_finite_f64)
        .unwrap_or(min_v)
        .clamp(min_v, max_v);
    let low = node
        .attr("low")
        .and_then(parse_finite_f64)
        .unwrap_or(min_v)
        .clamp(min_v, max_v);
    let high = node
        .attr("high")
        .and_then(parse_finite_f64)
        .unwrap_or(max_v)
        .clamp(low, max_v);
    let optimum = node
        .attr("optimum")
        .and_then(parse_finite_f64)
        .unwrap_or(0.5 * min_v + 0.5 * max_v)
        .clamp(min_v, max_v);

    // Overflow-safe half-span ratio handles extreme finite ranges (e.g. -1e308..+1e308) without Inf/NaN (`DEF-RT-2A-09`).
    let half_span = 0.5 * max_v - 0.5 * min_v;
    let frac = if !half_span.is_finite() || half_span <= 0.5e-12 {
        0.0
    } else {
        let half_num = 0.5 * val - 0.5 * min_v;
        if half_num.is_finite() {
            (half_num / half_span).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let band = classify_meter_band(val, min_v, max_v, low, high, optimum);
    record_form_value(ctx, node, FormControlValue::Number(val));

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Meter),
        node.interactive_flags(),
        critical_spring(20.0),
        SpringState::default(),
        0.0,
    )?;

    if can_draw(ctx, lbox) {
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let hz = (0.5 * lbox.depth.max(3.0)).max(1.0);
        let cr = (hy * 0.5).min(hx);

        // Outer gauge track
        let track_mat = CompileCtx::solid_material(COL_TRACK_BG, COL_BORDER_DEFAULT, 1.0, 0.5);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [hx, hy],
            cr,
            hz,
            0.5,
            style.transform,
            track_mat,
        )?;

        // Semantic OKLCH optimum/suboptimal/critical fill bar
        if frac > 0.0 {
            let fill_w = (lbox.width * frac).max(2.0);
            let fill_hx = 0.5 * fill_w;
            let fill_hy = (hy - 1.5).max(1.0);
            let fill_mat =
                CompileCtx::solid_material(band.oklch_color(), COL_TRANSPARENT, 0.0, 0.25);
            ctx.emit_extruded_rounded_rect(
                node.id,
                Vec3::new(lbox.x + fill_hx, lbox.y + hy, lbox.front_z() + 0.25),
                [fill_hx, fill_hy],
                (fill_hy * 0.5).min(fill_hx),
                (hz * 0.6).max(0.5),
                0.2,
                style.transform,
                fill_mat,
            )?;
        }

        // Low / High / Optimum tick capsules
        if half_span.is_finite() && half_span > 0.5e-12 {
            let tick_mat = CompileCtx::solid_material(COL_TEXT_PRIMARY, COL_TEXT_PRIMARY, 0.0, 0.0);
            for mark in [low, high, optimum] {
                let half_num = 0.5 * mark - 0.5 * min_v;
                let mf = if half_num.is_finite() {
                    (half_num / half_span).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let mx = lbox.x + mf * lbox.width;
                ctx.emit_capsule(
                    node.id,
                    Vec3::new(mx, lbox.y + 1.5, lbox.front_z() + 0.5),
                    Vec3::new(mx, lbox.top() - 1.5, lbox.front_z() + 0.5),
                    0.5,
                    tick_mat,
                )?;
            }
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_meter = gauge({:.2}x{:.2}) U fill(frac={:.4}, band={})",
        lbox.width,
        lbox.height,
        frac,
        band.as_str()
    );
    let sdf_eq = "min(f_slab_track, f_slab_semantic_fill, min_k f_cap_tick_k)";
    let depth_eq = format!("z_meter = {:.2} + 1.5*dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Meter),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(20)*u' + 20^2*u = 0 (OKLCH semantic band)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.attributes
        .insert(String::from("data-vux-meter-band"), String::from(band.as_str()));
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}

fn compile_fieldset(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = node.has_attr("disabled");
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    // Locate first direct `<legend>` child to carve the exact top-border notch cutout
    let first_legend_box = node
        .children
        .iter()
        .copied()
        .find(|&cid| {
            ctx.dom
                .get(cid)
                .is_some_and(|c| c.html_tag() == Some(HtmlTag::Legend))
        })
        .map(|lid| ctx.layout_box(lid));

    if can_draw(ctx, lbox) {
        let fill = if style.background.a > 0.02 {
            style.background
        } else {
            OklchColor::new(0.16, 0.012, 4.45, 0.85)
        };
        let border_col = if disabled {
            COL_BORDER_DISABLED
        } else {
            COL_BORDER_DEFAULT
        };

        // Background recessed slab
        let bg_mat = CompileCtx::solid_material(fill, COL_TRANSPARENT, 0.0, 0.5);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [0.5 * lbox.width, 0.5 * lbox.height],
            style.border_radius.max(6.0),
            (0.5 * lbox.depth.max(2.0)).max(0.75),
            0.5,
            style.transform,
            bg_mat,
        )?;

        // Extruded notched perimeter border capsules
        let edge_z = lbox.front_z() + 0.2;
        let edge_r = (style.border_width.max(1.5) * 0.5).max(0.75);
        let edge_mat = CompileCtx::solid_material(border_col, border_col, 0.0, 0.0);

        let x0 = lbox.x;
        let x1 = lbox.right();
        let y0 = lbox.y;
        let y1 = lbox.top();

        // Left, bottom, right edges
        ctx.emit_capsule(node.id, Vec3::new(x0, y0, edge_z), Vec3::new(x0, y1, edge_z), edge_r, edge_mat)?;
        ctx.emit_capsule(node.id, Vec3::new(x0, y0, edge_z), Vec3::new(x1, y0, edge_z), edge_r, edge_mat)?;
        ctx.emit_capsule(node.id, Vec3::new(x1, y0, edge_z), Vec3::new(x1, y1, edge_z), edge_r, edge_mat)?;

        // Top edge: notched into two segments around `<legend>` if present & wide enough
        if let Some(leg) = first_legend_box
            && leg.width > 0.0
            && (x1 - x0) > 16.0
        {
            let notch_l = (leg.x - 4.0).clamp(x0 + 8.0, x1 - 8.0);
            let notch_r = (leg.right() + 4.0).clamp(notch_l, (x1 - 4.0).max(notch_l));
            if notch_l > x0 + 1.0 {
                ctx.emit_capsule(
                    node.id,
                    Vec3::new(x0, y1, edge_z),
                    Vec3::new(notch_l, y1, edge_z),
                    edge_r,
                    edge_mat,
                )?;
            }
            if x1 > notch_r + 1.0 {
                ctx.emit_capsule(
                    node.id,
                    Vec3::new(notch_r, y1, edge_z),
                    Vec3::new(x1, y1, edge_z),
                    edge_r,
                    edge_mat,
                )?;
            }
        } else {
            ctx.emit_capsule(node.id, Vec3::new(x0, y1, edge_z), Vec3::new(x1, y1, edge_z), edge_r, edge_mat)?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = if first_legend_box.is_some() {
        "B_fieldset = notched_frame(L_left, L_bottom, L_right, L_top_L, L_top_R)"
    } else {
        "B_fieldset = closed_frame(L_left, L_bottom, L_right, L_top)"
    };
    let sdf_eq = "min(f_slab_panel, min_e f_cap_border_e)";
    let depth_eq = format!("z_fieldset = {:.2} + dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Fieldset),
        lbox,
        ElementEquations {
            boundary: boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "Static group (propagates disabled except first <legend>)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::Descend)
}

fn compile_legend(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        let pill_mat = CompileCtx::solid_material(COL_ACCENT_SECONDARY, COL_BORDER_DEFAULT, 1.0, 0.75);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center() + Vec3::new(0.0, 0.0, CONTROL_Z_BIAS),
            [0.5 * lbox.width, 0.5 * lbox.height],
            (0.4 * lbox.height).min(0.5 * lbox.width),
            (0.5 * lbox.depth.max(2.5)).max(1.0),
            0.5,
            style.transform,
            pill_mat,
        )?;
    }

    let elem_children = has_element_children(ctx.dom, node);
    let text = String::from(ctx.dom.collect_text_content(node.id).trim());
    if !elem_children && !text.is_empty() && can_draw(ctx, lbox) {
        let fs = scaled_font_style(ctx, &style, style.font_size.min(lbox.height * 0.75), 600);
        let _ = ctx.emit_text_run(
            node.id,
            &text,
            Vec3::new(
                lbox.x + 8.0,
                lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                lbox.front_z() + CONTROL_Z_BIAS + TEXT_Z_BIAS,
            ),
            fs,
            COL_TEXT_PRIMARY,
        )?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_legend = caption_pill({:.2}x{:.2}) straddling fieldset_top",
        lbox.width, lbox.height
    );
    let sdf_eq = "min(f_slab_pill, f_glyph_bold(w=600))";
    let depth_eq = format!("z_legend = {:.2} + 1.5*dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Legend),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "Static group title (exempt from parent <fieldset disabled>)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = text;
    ctx.emit_semantic_record(rec);

    if elem_children {
        Ok(ChildControl::Descend)
    } else {
        Ok(ChildControl::SkipChildren)
    }
}

// ============================================================================
// ALL 22 `<input type="...">` State Machine Compilers (T-HTML-W4-INP-01..22)
// ============================================================================

fn compile_input(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let input_type = InputType::from_attr(node.attr("type").unwrap_or("text"));
    match input_type {
        InputType::Hidden => compile_input_hidden(node, ctx)?,
        InputType::Text => compile_input_text_family(node, ctx, InputType::Text)?,
        InputType::Search => compile_input_search(node, ctx)?,
        InputType::Tel => compile_input_text_family(node, ctx, InputType::Tel)?,
        InputType::Url => compile_input_text_family(node, ctx, InputType::Url)?,
        InputType::Email => compile_input_text_family(node, ctx, InputType::Email)?,
        InputType::Password => compile_input_password(node, ctx)?,
        InputType::Date => compile_input_date(node, ctx)?,
        InputType::Month => compile_input_month(node, ctx)?,
        InputType::Week => compile_input_week(node, ctx)?,
        InputType::Time => compile_input_time(node, ctx)?,
        InputType::DatetimeLocal => compile_input_datetime_local(node, ctx)?,
        InputType::Number => compile_input_number(node, ctx)?,
        InputType::Range => compile_input_range(node, ctx)?,
        InputType::Color => compile_input_color(node, ctx)?,
        InputType::Checkbox => compile_input_checkbox_or_switch(node, ctx)?,
        InputType::Radio => compile_input_radio(node, ctx)?,
        InputType::File => compile_input_file(node, ctx)?,
        InputType::Submit => compile_input_action_button(node, ctx, InputType::Submit)?,
        InputType::Image => compile_input_image(node, ctx)?,
        InputType::Reset => compile_input_action_button(node, ctx, InputType::Reset)?,
        InputType::Button => compile_input_action_button(node, ctx, InputType::Button)?,
    }
    Ok(ChildControl::SkipChildren)
}

/// 1. `<input type="hidden">` — 0 visible primitives, 0 glyphs, form value + semantic AST only!
fn compile_input_hidden(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let val = String::from(node.attr("value").unwrap_or(""));
    record_form_value(ctx, node, FormControlValue::Text(val.clone()));

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let lbox = LayoutBox3D::default();

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Hidden),
        lbox,
        ElementEquations {
            boundary: "B_hidden = emptyset (0 primitives)",
            sdf: "f_hidden = +Inf (non-visual scalar)",
            depth: "z_hidden = emptyset",
            kinematics: "Static non-interactive form scalar",
        },
        (prim_start, 0),
        (run_start, 0),
    );
    rec.text_content = val;
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 2, 4, 5, 6: `<input type="text|tel|url|email">` with distinct analytical icons & validation.
fn compile_input_text_family(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    ty: InputType,
) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);
    let value = strip_newlines(node.attr("value").unwrap_or(""));
    record_form_value(ctx, node, FormControlValue::Text(value.clone()));

    let mut invalid = false;
    if node.has_attr("required") && value.trim().is_empty() {
        record_validation_error(ctx, node, "value required");
        invalid = true;
    }
    if let Some(minl) = node.attr("minlength").and_then(|s| s.trim().parse::<usize>().ok())
        && !value.is_empty()
        && value.chars().count() < minl
    {
        record_validation_error(ctx, node, "value shorter than minlength");
        invalid = true;
    }
    if let Some(maxl) = node.attr("maxlength").and_then(|s| s.trim().parse::<usize>().ok())
        && value.chars().count() > maxl
    {
        record_validation_error(ctx, node, "value exceeds maxlength");
        invalid = true;
    }
    match ty {
        InputType::Url if !validate_url_value(&value) => {
            record_validation_error(ctx, node, "invalid absolute URL");
            invalid = true;
        }
        InputType::Email if !validate_email_value(&value, node.has_attr("multiple")) => {
            record_validation_error(ctx, node, "invalid email address");
            invalid = true;
        }
        _ => {}
    }

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(ty),
        node.interactive_flags(),
        critical_spring(28.0),
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        emit_input_tray(ctx, node, lbox, &style, style.border_radius.max(6.0), disabled, invalid, false)?;

        let icon_z = lbox.front_z() + 0.35;
        let icon_cy = lbox.y + 0.5 * lbox.height;
        let icon_x = lbox.x + 12.0;
        let icon_col = if invalid {
            COL_BORDER_INVALID
        } else if disabled {
            COL_TEXT_DISABLED
        } else {
            COL_TEXT_MUTED
        };
        let icon_mat = CompileCtx::solid_material(icon_col, icon_col, 1.4, 0.0);

        let left_inset = match ty {
            InputType::Text => 10.0,
            InputType::Tel => {
                // Vectorized telephone handset CubicBezier curve + earpiece/mouthpiece spheres
                ctx.emit_cubic_bezier(
                    node.id,
                    Vec3::new(icon_x - 3.5, icon_cy + 4.5, icon_z),
                    Vec3::new(icon_x - 5.0, icon_cy - 1.5, icon_z),
                    Vec3::new(icon_x + 1.5, icon_cy - 5.0, icon_z),
                    Vec3::new(icon_x + 4.5, icon_cy - 3.0, icon_z),
                    icon_mat,
                )?;
                ctx.emit_sphere(node.id, Vec3::new(icon_x - 3.5, icon_cy + 4.5, icon_z), 1.4, icon_mat)?;
                ctx.emit_sphere(node.id, Vec3::new(icon_x + 4.5, icon_cy - 3.0, icon_z), 1.4, icon_mat)?;
                26.0
            }
            InputType::Url => {
                // Vectorized chain-link capsules + validation indicator sphere
                ctx.emit_capsule(
                    node.id,
                    Vec3::new(icon_x - 4.5, icon_cy - 2.0, icon_z),
                    Vec3::new(icon_x - 0.5, icon_cy + 2.0, icon_z),
                    1.6,
                    icon_mat,
                )?;
                ctx.emit_capsule(
                    node.id,
                    Vec3::new(icon_x + 0.5, icon_cy - 2.0, icon_z),
                    Vec3::new(icon_x + 4.5, icon_cy + 2.0, icon_z),
                    1.6,
                    icon_mat,
                )?;
                ctx.emit_capsule(
                    node.id,
                    Vec3::new(icon_x - 1.5, icon_cy, icon_z + 0.2),
                    Vec3::new(icon_x + 1.5, icon_cy, icon_z + 0.2),
                    0.8,
                    icon_mat,
                )?;
                let badge_col = if invalid { COL_BORDER_INVALID } else { COL_BORDER_VALID };
                let badge_mat = CompileCtx::solid_material(badge_col, badge_col, 0.0, 0.0);
                ctx.emit_sphere(node.id, Vec3::new(lbox.right() - 10.0, icon_cy, icon_z), 2.5, badge_mat)?;
                26.0
            }
            InputType::Email => {
                // Vectorized envelope polyline (4 border lines + V-flap 2 lines)
                let ex0 = icon_x - 5.5;
                let ex1 = icon_x + 5.5;
                let ey0 = icon_cy - 4.0;
                let ey1 = icon_cy + 4.0;
                ctx.emit_line(node.id, Vec3::new(ex0, ey0, icon_z), Vec3::new(ex1, ey0, icon_z), icon_mat)?;
                ctx.emit_line(node.id, Vec3::new(ex1, ey0, icon_z), Vec3::new(ex1, ey1, icon_z), icon_mat)?;
                ctx.emit_line(node.id, Vec3::new(ex1, ey1, icon_z), Vec3::new(ex0, ey1, icon_z), icon_mat)?;
                ctx.emit_line(node.id, Vec3::new(ex0, ey1, icon_z), Vec3::new(ex0, ey0, icon_z), icon_mat)?;
                ctx.emit_line(node.id, Vec3::new(ex0, ey1, icon_z), Vec3::new(icon_x, icon_cy - 0.5, icon_z), icon_mat)?;
                ctx.emit_line(node.id, Vec3::new(icon_x, icon_cy - 0.5, icon_z), Vec3::new(ex1, ey1, icon_z), icon_mat)?;
                26.0
            }
            _ => 10.0,
        };

        let (disp, is_ph) = if !value.is_empty() {
            (value.as_str(), false)
        } else {
            (node.attr("placeholder").unwrap_or(""), true)
        };
        let fs = scaled_font_style(ctx, &style, (style.font_size * 0.9).min(lbox.height * 0.6), 400);
        let avail_w = (lbox.width - left_inset - 18.0).max(8.0);
        let fitted = truncate_to_fit(disp, avail_w, fs.size_em);
        let text_col = if disabled {
            COL_TEXT_DISABLED
        } else if is_ph {
            COL_TEXT_MUTED
        } else {
            COL_TEXT_PRIMARY
        };
        let y_text = lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7);
        if !fitted.is_empty() {
            let _ = ctx.emit_text_run(
                node.id,
                &fitted,
                Vec3::new(lbox.x + left_inset, y_text, lbox.front_z() + TEXT_Z_BIAS),
                fs,
                text_col,
            )?;
        }

        if !disabled {
            let caret_offset = if is_ph {
                0.0
            } else {
                (fitted.chars().count() as f64) * fs.size_em * 0.58
            };
            let cx = (lbox.x + left_inset + caret_offset).min(lbox.right() - 12.0_f64.min(0.25 * lbox.width));
            let caret_pad = (0.2 * lbox.height).min(6.0);
            emit_caret_capsule(
                ctx,
                node.id,
                cx,
                lbox.y + caret_pad,
                lbox.top() - caret_pad,
                lbox.front_z() + TEXT_Z_BIAS + 0.1,
                COL_BORDER_FOCUS,
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let (b_eq, s_eq) = match ty {
        InputType::Tel => (
            "B_tel = tray_slab U handset_cubic_bezier U caret_cap",
            "min(f_slab_tray, f_bezier_handset, f_cap_caret)",
        ),
        InputType::Url => (
            "B_url = tray_slab U chain_link_capsules U validity_sphere U caret_cap",
            "min(f_slab_tray, f_cap_link1, f_cap_link2, f_sphere_valid, f_cap_caret)",
        ),
        InputType::Email => (
            "B_email = tray_slab U envelope_6line_polyline U caret_cap",
            "min(f_slab_tray, min_k f_line_env_k, f_cap_caret)",
        ),
        _ => (
            "B_text = tray_slab U singleline_glyph_run U caret_cap",
            "min(f_slab_tray, f_cap_caret, f_glyph)",
        ),
    };
    let depth_eq = format!("z_{} = {:.2} + 1.5*dz_0", ty.attr_name(), lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(ty),
        lbox,
        ElementEquations {
            boundary: b_eq,
            sdf: s_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(28)*u' + 28^2*u = 0 (critically damped)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = value;
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 3. `<input type="search">` — Thin-slab `ExtrudedRoundedRect` pill + magnifying glass (`Torus`+`Capsule`) + critically damped clear-X.
fn compile_input_search(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);
    let value = strip_newlines(node.attr("value").unwrap_or(""));
    record_form_value(ctx, node, FormControlValue::Text(value.clone()));

    let clear_params = critical_spring(26.0);
    let clear_init = if value.is_empty() {
        SpringState::default()
    } else {
        SpringState::new(Vec3::new(-0.5, 0.0, 0.0), Vec3::ZERO)
    };
    let spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Search),
        node.interactive_flags(),
        clear_params,
        clear_init,
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    // Critically damped strictly non-negative clear-X scale >= 1e-4 (`DEF-P4-02`)
    let clear_scale = if value.is_empty() {
        1.0e-4
    } else {
        (1.0 + spring.spring_current.pos.x).clamp(1.0e-4, 1.0)
    };

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        // Pill ExtrudedRoundedRect: corner_radius = half_height (0% thin-pill collapse!)
        let pill_r = 0.5 * lbox.height;
        emit_input_tray(ctx, node, lbox, &style, pill_r, disabled, false, false)?;

        let z_icon = lbox.front_z() + 0.35;
        let cy = lbox.y + 0.5 * lbox.height;
        let icon_mat = CompileCtx::solid_material(COL_TEXT_MUTED, COL_TEXT_MUTED, 0.0, 0.0);

        // Left magnifying glass: Torus lens + angled handle Capsule
        let lens_c = Vec3::new(lbox.x + 14.0, cy + 1.0, z_icon);
        let lens_r = (lbox.height * 0.18).clamp(2.5, 5.5);
        ctx.emit_torus(node.id, lens_c, Vec3::Z, lens_r, 0.9, icon_mat)?;
        ctx.emit_capsule(
            node.id,
            Vec3::new(lens_c.x + lens_r * 0.7, lens_c.y - lens_r * 0.7, z_icon),
            Vec3::new(lens_c.x + lens_r * 1.65, lens_c.y - lens_r * 1.65, z_icon),
            0.9,
            icon_mat,
        )?;

        // Query / placeholder glyphs
        let (disp, is_ph) = if !value.is_empty() {
            (value.as_str(), false)
        } else {
            (node.attr("placeholder").unwrap_or(""), true)
        };
        if !disp.is_empty() {
            let fs = scaled_font_style(ctx, &style, (style.font_size * 0.9).min(lbox.height * 0.6), 400);
            let fitted = truncate_to_fit(disp, (lbox.width - 52.0).max(8.0), fs.size_em);
            let _ = ctx.emit_text_run(
                node.id,
                &fitted,
                Vec3::new(
                    lbox.x + 28.0,
                    lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                    lbox.front_z() + TEXT_Z_BIAS,
                ),
                fs,
                if is_ph { COL_TEXT_MUTED } else { COL_TEXT_PRIMARY },
            )?;
        }

        // Right critically damped clear-X CSG min(f_cap_1, f_cap_2) when non-empty
        if !value.is_empty() {
            let xc = lbox.right() - 14.0;
            let arm = (3.8 * clear_scale).max(0.5);
            let x_mat = CompileCtx::solid_material(COL_TEXT_PRIMARY, COL_TEXT_PRIMARY, 0.0, 0.0);
            ctx.emit_capsule(
                node.id,
                Vec3::new(xc - arm, cy - arm, z_icon),
                Vec3::new(xc + arm, cy + arm, z_icon),
                0.75,
                x_mat,
            )?;
            ctx.emit_capsule(
                node.id,
                Vec3::new(xc - arm, cy + arm, z_icon),
                Vec3::new(xc + arm, cy - arm, z_icon),
                0.75,
                x_mat,
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_search = pill_slab(r_xy={:.2}) U lens(torus,cap) U clear_x(scale={:.4} >= 1e-4)",
        0.5 * lbox.height,
        clear_scale
    );
    let sdf_eq = "min(f_slab_pill(r_xy=by), f_torus_lens, f_cap_handle, f_cap_x1, f_cap_x2)";
    let depth_eq = format!("z_search = {:.2} + 1.5*dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Search),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(26)*u' + 26^2*u = 0; s(t)=max(1e-4, s_ode(t))",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = value;
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 7. `<input type="password">` — Vectorized `Sphere` mask dots; ZERO CLEARTEXT anywhere!
fn compile_input_password(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    // Read raw secret strictly to count chars & mask immediately; NEVER persist raw secret!
    let raw_secret = node.attr("value").unwrap_or("");
    let char_count = raw_secret.chars().count();
    let masked = VuxAriaNode::mask_password_str(raw_secret);

    // Store ONLY masked bullets in FormState — ZERO cleartext in SceneIr::forms!
    record_form_value(ctx, node, FormControlValue::Text(masked));

    let mut invalid = false;
    if node.has_attr("required") && char_count == 0 {
        record_validation_error(ctx, node, "password required");
        invalid = true;
    }
    if let Some(minl) = node.attr("minlength").and_then(|s| s.trim().parse::<usize>().ok())
        && char_count > 0
        && char_count < minl
    {
        record_validation_error(ctx, node, "password shorter than minlength");
        invalid = true;
    }

    // Critically damped bullet pop-in spring (zeta == 1.0 -> r_b(t) >= 0!)
    let spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Password),
        node.interactive_flags(),
        critical_spring(32.0),
        SpringState::new(Vec3::new(-0.3, 0.0, 0.0), Vec3::ZERO),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let bullet_scale = (1.0 + spring.spring_current.pos.x).clamp(0.0, 1.0);
    let bullet_r = (3.2 * bullet_scale).max(0.8);

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        emit_input_tray(ctx, node, lbox, &style, style.border_radius.max(6.0), disabled, invalid, false)?;

        let z_dot = lbox.front_z() + 0.4;
        let cy = lbox.y + 0.5 * lbox.height;

        // Lock icon on left (Torus shackle + ExtrudedRoundedRect body)
        let lock_mat = CompileCtx::solid_material(COL_TEXT_MUTED, COL_TEXT_MUTED, 0.8, 0.2);
        let lx = lbox.x + 12.0;
        ctx.emit_torus(node.id, Vec3::new(lx, cy + 2.5, z_dot), Vec3::Z, 2.6, 0.65, lock_mat)?;
        ctx.emit_extruded_rounded_rect(
            node.id,
            Vec3::new(lx, cy - 1.5, z_dot),
            [3.5, 2.8],
            1.0,
            0.75,
            0.2,
            Transform3D::IDENTITY,
            lock_mat,
        )?;

        // Solid 3D mask dots (Sphere) — ZERO cleartext glyphs emitted!
        let dot_spacing = 10.0;
        let start_x = lbox.x + 26.0;
        let max_dots = floor_f64(((lbox.width - 36.0).max(0.0) / dot_spacing).max(0.0)) as usize;
        let vis_dots = char_count.min(max_dots);
        let dot_col = if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY };
        let dot_mat = CompileCtx::solid_material(dot_col, COL_TRANSPARENT, 0.0, 0.0);

        for i in 0..vis_dots {
            let dx = start_x + (i as f64) * dot_spacing;
            ctx.emit_sphere(node.id, Vec3::new(dx, cy, z_dot), bullet_r, dot_mat)?;
        }

        // Placeholder allowed ONLY when password is empty (placeholder is public UI hint, not secret)
        if char_count == 0
            && let Some(ph) = node.attr("placeholder")
            && !ph.is_empty()
        {
            let fs = scaled_font_style(ctx, &style, (style.font_size * 0.9).min(lbox.height * 0.6), 400);
            let fitted = truncate_to_fit(ph, (lbox.width - 36.0).max(8.0), fs.size_em);
            let _ = ctx.emit_text_run(
                node.id,
                &fitted,
                Vec3::new(
                    start_x,
                    lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                    lbox.front_z() + TEXT_Z_BIAS,
                ),
                fs,
                COL_TEXT_MUTED,
            )?;
        }

        if !disabled {
            let caret_x = (start_x + (vis_dots as f64) * dot_spacing)
                .min(lbox.right() - 10.0_f64.min(0.25 * lbox.width));
            let caret_pad = (0.2 * lbox.height).min(6.0);
            emit_caret_capsule(
                ctx,
                node.id,
                caret_x,
                lbox.y + caret_pad,
                lbox.top() - caret_pad,
                lbox.front_z() + TEXT_Z_BIAS + 0.1,
                COL_BORDER_FOCUS,
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_password = tray_slab U {}_mask_spheres(r={:.3}) U lock_icon (ZERO cleartext)",
        char_count, bullet_r
    );
    let sdf_eq = "min(f_slab_tray, min_i f_sphere(p - c_i; max(0, r_b(t))), f_cap_caret)";
    let depth_eq = format!("z_password = {:.2} + 1.5*dz_0", lbox.z);

    // SemanticElementRecord::from_dom_node automatically masks attributes["value"]!
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Password),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(32)*u' + 32^2*u = 0; r_b(t) >= 0",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    // Explicitly keep text_content empty (zero cleartext!)
    rec.text_content.clear();
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 8. `<input type="date">` — ISO-8601 proleptic Gregorian calendar grid (`layout3d::month_calendar_grid`).
fn compile_input_date(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    let default_date = IsoDate {
        year: 2026,
        month: 1,
        day: 1,
    };
    let mut invalid = false;
    let active_date = match node.attr("value").map(str::trim) {
        Some(raw) if !raw.is_empty() => match parse_iso_date(raw) {
            Some(d) => d,
            None => {
                record_validation_error(ctx, node, "invalid ISO-8601 date");
                invalid = true;
                default_date
            }
        },
        _ => {
            if node.has_attr("required") {
                record_validation_error(ctx, node, "date required");
                invalid = true;
            }
            default_date
        }
    };

    if !invalid {
        if let Some(min_d) = node.attr("min").and_then(parse_iso_date)
            && active_date < min_d
        {
            record_validation_error(ctx, node, "date before min");
            invalid = true;
        }
        if let Some(max_d) = node.attr("max").and_then(parse_iso_date)
            && active_date > max_d
        {
            record_validation_error(ctx, node, "date after max");
            invalid = true;
        }
    }

    let iso_wk = date_to_iso_week(active_date.year, active_date.month, active_date.day)
        .map_or(1, |w| w.week);
    record_form_value(
        ctx,
        node,
        FormControlValue::Temporal {
            year: active_date.year,
            month: active_date.month,
            day: active_date.day,
            week: iso_wk,
            hour: 0,
            minute: 0,
            second: 0,
        },
    );

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Date),
        node.interactive_flags(),
        critical_spring(20.0),
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, true, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let display = format!(
        "{:04}-{:02}-{:02}",
        active_date.year, active_date.month, active_date.day
    );

    if can_draw(ctx, lbox) {
        emit_input_tray(ctx, node, lbox, &style, style.border_radius.max(6.0), disabled, invalid, false)?;
        let fs = scaled_font_style(ctx, &style, (style.font_size * 0.9).min(lbox.height * 0.6), 400);
        let _ = ctx.emit_text_run(
            node.id,
            &display,
            Vec3::new(
                lbox.x + 10.0,
                lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                lbox.front_z() + TEXT_Z_BIAS,
            ),
            fs,
            if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY },
        )?;

        let z_top = ctx.z_allocator.alloc_top_layer_z();
        emit_calendar_grid_3d(ctx, node.id, &style, lbox.x, lbox.y - 4.0, z_top, active_date)?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_date = tray_slab U proleptic_calendar_6x7({:04}-{:02}-{:02})",
        active_date.year, active_date.month, active_date.day
    );
    let sdf_eq = "min(f_slab_tray, f_slab_calendar_top, min_d f_slab_day_d)";
    let depth_eq = format!("z_date = {:.2}, z_calendar = z_top", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Date),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(20)*u' + 20^2*u = 0 (proleptic ISO-8601)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = display;
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 9. `<input type="month">` — 12-cell 4x3 year-month vector grid + ISO `YYYY-MM` validation.
fn compile_input_month(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    let mut invalid = false;
    let (year, month) = match node.attr("value").map(str::trim) {
        Some(raw) if !raw.is_empty() => match validate_iso_month(raw) {
            Some(ym) => ym,
            None => {
                record_validation_error(ctx, node, "invalid ISO-8601 month");
                invalid = true;
                (2026, 1)
            }
        },
        _ => (2026, 1),
    };

    record_form_value(
        ctx,
        node,
        FormControlValue::Temporal {
            year,
            month,
            day: 1,
            week: 0,
            hour: 0,
            minute: 0,
            second: 0,
        },
    );

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Month),
        node.interactive_flags(),
        critical_spring(20.0),
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, true, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let display = format!("{year:04}-{month:02}");

    if can_draw(ctx, lbox) {
        emit_input_tray(ctx, node, lbox, &style, style.border_radius.max(6.0), disabled, invalid, false)?;
        let fs = scaled_font_style(ctx, &style, (style.font_size * 0.9).min(lbox.height * 0.6), 400);
        let _ = ctx.emit_text_run(
            node.id,
            &display,
            Vec3::new(
                lbox.x + 10.0,
                lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                lbox.front_z() + TEXT_Z_BIAS,
            ),
            fs,
            if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY },
        )?;

        // Top-Layer 4x3 (12-cell) year-month grid
        let z_top = ctx.z_allocator.alloc_top_layer_z();
        let tile_w = 42.0;
        let tile_h = 24.0;
        let pad = 8.0;
        let panel_w = 4.0 * tile_w + 2.0 * pad;
        let panel_h = 3.0 * tile_h + 24.0 + 2.0 * pad;
        let anchor_top = lbox.y - 4.0;

        let panel_mat = CompileCtx::solid_material(COL_PANEL_TOP_LAYER, COL_BORDER_DEFAULT, 1.25, 1.5);
        emit_top_layer_slab(
            ctx,
            node.id,
            Vec3::new(lbox.x + 0.5 * panel_w, anchor_top - 0.5 * panel_h, z_top),
            [0.5 * panel_w, 0.5 * panel_h],
            6.0,
            2.0,
            panel_mat,
        );

        let yr_str = format!("{year:04}");
        let hdr_fs = scaled_font_style(ctx, &style, 11.0, 600);
        let _ = ctx.emit_text_run(
            node.id,
            &yr_str,
            Vec3::new(lbox.x + pad, anchor_top - pad - 14.0, z_top + 2.4),
            hdr_fs,
            COL_TEXT_PRIMARY,
        )?;

        let tile_fs = scaled_font_style(ctx, &style, 10.0, 500);
        for (m_idx, month_abbr) in MONTH_ABBR.iter().enumerate() {
            let r = m_idx / 4;
            let c = m_idx % 4;
            let cx = lbox.x + pad + (c as f64 + 0.5) * tile_w;
            let cy = anchor_top - pad - 24.0 - (r as f64 + 0.5) * tile_h;
            let is_sel = (m_idx as u8 + 1) == month;
            let mat = CompileCtx::solid_material(
                if is_sel { COL_ACCENT_PRIMARY } else { COL_TILE_IDLE },
                COL_BORDER_DEFAULT,
                0.75,
                0.5,
            );
            ctx.emit_extruded_rounded_rect(
                node.id,
                Vec3::new(cx, cy, z_top + 1.0),
                [0.45 * tile_w, 0.42 * tile_h],
                3.0,
                0.75,
                0.25,
                Transform3D::IDENTITY,
                mat,
            )?;
            let _ = ctx.emit_text_run(
                node.id,
                month_abbr,
                Vec3::new(cx - 10.0, cy - 3.5, z_top + 2.2),
                tile_fs,
                COL_TEXT_PRIMARY,
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!("B_month = tray_slab U grid_4x3({year:04}-{month:02})");
    let sdf_eq = "min(f_slab_tray, f_slab_panel, min_{m=1..12} f_slab_month_m)";
    let depth_eq = format!("z_month = {:.2}, z_grid = z_top", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Month),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(20)*u' + 20^2*u = 0 (4x3 month grid)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = display;
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 10. `<input type="week">` — ISO-8601 52/53-week calendar strip using `layout3d::iso_weeks_in_year`.
fn compile_input_week(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    let mut invalid = false;
    let (week_year, week_num) = match node.attr("value").map(str::trim) {
        Some(raw) if !raw.is_empty() => match parse_iso_week(raw) {
            Some(yw) => yw,
            None => {
                record_validation_error(ctx, node, "invalid ISO-8601 week");
                invalid = true;
                (2026, 1)
            }
        },
        _ => (2026, 1),
    };

    let max_weeks = iso_weeks_in_year(week_year);
    let monday = iso_week_to_monday(week_year, week_num).unwrap_or(IsoDate {
        year: week_year,
        month: 1,
        day: 1,
    });

    record_form_value(
        ctx,
        node,
        FormControlValue::Temporal {
            year: monday.year,
            month: monday.month,
            day: monday.day,
            week: week_num,
            hour: 0,
            minute: 0,
            second: 0,
        },
    );

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Week),
        node.interactive_flags(),
        critical_spring(24.0),
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, true, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let display = format!("{week_year:04}-W{week_num:02}");

    if can_draw(ctx, lbox) {
        emit_input_tray(ctx, node, lbox, &style, style.border_radius.max(6.0), disabled, invalid, false)?;
        let fs = scaled_font_style(ctx, &style, (style.font_size * 0.9).min(lbox.height * 0.6), 400);
        let _ = ctx.emit_text_run(
            node.id,
            &display,
            Vec3::new(
                lbox.x + 10.0,
                lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                lbox.front_z() + TEXT_Z_BIAS,
            ),
            fs,
            if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY },
        )?;

        // Top-Layer ISO-8601 week strip (showing 6-week window around active week up to max_weeks 52/53)
        let z_top = ctx.z_allocator.alloc_top_layer_z();
        let row_h = 20.0;
        let strip_w = 180.0;
        let win_start = week_num.saturating_sub(2).max(1).min(max_weeks.saturating_sub(5).max(1));
        let win_end = (win_start + 5).min(max_weeks);
        let rows = (win_end - win_start + 1) as usize;
        let panel_h = (rows as f64) * row_h + 16.0;
        let anchor_top = lbox.y - 4.0;

        let panel_mat = CompileCtx::solid_material(COL_PANEL_TOP_LAYER, COL_BORDER_DEFAULT, 1.25, 1.5);
        emit_top_layer_slab(
            ctx,
            node.id,
            Vec3::new(lbox.x + 0.5 * strip_w, anchor_top - 0.5 * panel_h, z_top),
            [0.5 * strip_w, 0.5 * panel_h],
            6.0,
            2.0,
            panel_mat,
        );

        let row_fs = scaled_font_style(ctx, &style, 10.0, 500);
        for (i, wk) in (win_start..=win_end).enumerate() {
            let cy = anchor_top - 8.0 - (i as f64 + 0.5) * row_h;
            let is_sel = wk == week_num;
            let mat = CompileCtx::solid_material(
                if is_sel { COL_ACCENT_PRIMARY } else { COL_TILE_IDLE },
                COL_BORDER_DEFAULT,
                0.5,
                0.3,
            );
            ctx.emit_extruded_rounded_rect(
                node.id,
                Vec3::new(lbox.x + 0.5 * strip_w, cy, z_top + 1.0),
                [0.5 * strip_w - 8.0, 0.42 * row_h],
                3.0,
                0.75,
                0.2,
                Transform3D::IDENTITY,
                mat,
            )?;
            let wlbl = format!("W{wk:02} / {max_weeks}");
            let _ = ctx.emit_text_run(
                node.id,
                &wlbl,
                Vec3::new(lbox.x + 14.0, cy - 3.5, z_top + 2.2),
                row_fs,
                COL_TEXT_PRIMARY,
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_week = tray_slab U iso_week_strip({week_year:04}-W{week_num:02}, max_weeks={max_weeks})"
    );
    let sdf_eq = "min(f_slab_tray, f_slab_strip, min_w f_slab_week_row_w)";
    let depth_eq = format!("z_week = {:.2}, z_strip = z_top", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Week),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(24)*u' + 24^2*u = 0 (ISO-8601 52/53-week)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = display;
    rec.attributes
        .insert(String::from("data-vux-iso-weeks-in-year"), format!("{max_weeks}"));
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 11. `<input type="time">` — 24h/12h vectorized radial clock dial torus + hour/minute capsule hands.
fn compile_input_time(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    let mut invalid = false;
    let (hour, minute, second) = match node.attr("value").map(str::trim) {
        Some(raw) if !raw.is_empty() => match validate_iso_time(raw) {
            Some(hms) => hms,
            None => {
                record_validation_error(ctx, node, "invalid ISO-8601 time");
                invalid = true;
                (12, 0, 0)
            }
        },
        _ => (12, 0, 0),
    };

    record_form_value(
        ctx,
        node,
        FormControlValue::Temporal {
            year: 1970,
            month: 1,
            day: 1,
            week: 0,
            hour,
            minute,
            second,
        },
    );

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Time),
        node.interactive_flags(),
        SpringParams {
            omega0: 26.0,
            zeta: 0.90,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, true, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let display = if second > 0 {
        format!("{hour:02}:{minute:02}:{second:02}")
    } else {
        format!("{hour:02}:{minute:02}")
    };

    if can_draw(ctx, lbox) {
        emit_input_tray(ctx, node, lbox, &style, style.border_radius.max(6.0), disabled, invalid, false)?;
        let fs = scaled_font_style(ctx, &style, (style.font_size * 0.9).min(lbox.height * 0.6), 400);
        let _ = ctx.emit_text_run(
            node.id,
            &display,
            Vec3::new(
                lbox.x + 10.0,
                lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                lbox.front_z() + TEXT_Z_BIAS,
            ),
            fs,
            if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY },
        )?;

        let z_top = ctx.z_allocator.alloc_top_layer_z();
        let dial_r = 40.0;
        let dial_c = Vec3::new(lbox.x + dial_r + 10.0, lbox.y - dial_r - 14.0, z_top);
        let bg_mat = CompileCtx::solid_material(COL_PANEL_TOP_LAYER, COL_BORDER_DEFAULT, 1.25, 1.5);
        emit_top_layer_slab(ctx, node.id, dial_c, [dial_r + 10.0, dial_r + 10.0], 8.0, 2.0, bg_mat);
        emit_radial_clock_3d(ctx, node.id, dial_c + Vec3::new(0.0, 0.0, 2.0), dial_r, hour, minute)?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!("B_time = tray_slab U clock_torus({hour:02}:{minute:02}) U hour_cap U min_cap");
    let sdf_eq = "min(f_slab_tray, f_torus_dial, f_cap_hour, f_cap_min, f_sphere_pin)";
    let depth_eq = format!("z_time = {:.2}, z_clock = z_top", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Time),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "theta'' + 2*(0.90)*(26)*theta' + 26^2*theta = 0",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = display;
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 12. `<input type="datetime-local">` — Coupled ISO-8601 date calendar grid + radial clock dial.
fn compile_input_datetime_local(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    let default_dt = (
        IsoDate {
            year: 2026,
            month: 1,
            day: 1,
        },
        12u8,
        0u8,
        0u8,
    );
    let mut invalid = false;
    let (date, hour, minute, second) = match node.attr("value").map(str::trim) {
        Some(raw) if !raw.is_empty() => match validate_iso_datetime_local(raw) {
            Some(dt) => dt,
            None => {
                record_validation_error(ctx, node, "invalid ISO-8601 datetime-local");
                invalid = true;
                default_dt
            }
        },
        _ => default_dt,
    };

    let wk = date_to_iso_week(date.year, date.month, date.day).map_or(1, |w| w.week);
    record_form_value(
        ctx,
        node,
        FormControlValue::Temporal {
            year: date.year,
            month: date.month,
            day: date.day,
            week: wk,
            hour,
            minute,
            second,
        },
    );

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::DatetimeLocal),
        node.interactive_flags(),
        critical_spring(20.0),
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, true, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let display = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}",
        date.year, date.month, date.day, hour, minute
    );

    if can_draw(ctx, lbox) {
        emit_input_tray(ctx, node, lbox, &style, style.border_radius.max(6.0), disabled, invalid, false)?;
        let fs = scaled_font_style(ctx, &style, (style.font_size * 0.85).min(lbox.height * 0.55), 400);
        let fitted = truncate_to_fit(&display, (lbox.width - 16.0).max(8.0), fs.size_em);
        let _ = ctx.emit_text_run(
            node.id,
            &fitted,
            Vec3::new(
                lbox.x + 8.0,
                lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                lbox.front_z() + TEXT_Z_BIAS,
            ),
            fs,
            if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY },
        )?;

        let z_top = ctx.z_allocator.alloc_top_layer_z();
        emit_calendar_grid_3d(ctx, node.id, &style, lbox.x, lbox.y - 4.0, z_top, date)?;
        let clock_center = Vec3::new(lbox.x + 236.0, lbox.y - 80.0, z_top + 2.0);
        emit_radial_clock_3d(ctx, node.id, clock_center, 38.0, hour, minute)?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!("B_datetime_local = tray U calendar_6x7 U clock_torus({display})");
    let sdf_eq = "min(f_slab_tray, f_calendar_grid, f_torus_clock, f_cap_hands)";
    let depth_eq = format!("z_datetime = {:.2}, z_dual_picker = z_top", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::DatetimeLocal),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(1.0)*(20)*u' + 20^2*u = 0 (coupled date+clock)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = display;
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 13. `<input type="number">` — Input tray + up/down triangular stepper arrows + `step == 0` div-by-zero guard!
fn compile_input_number(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    let min_opt = node.attr("min").and_then(parse_finite_f64);
    let max_opt = node.attr("max").and_then(parse_finite_f64);

    // Explicit `step == 0` / negative / non-finite div-by-zero guard -> safe fallback 1.0!
    let step_any = node
        .attr("step")
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("any"));
    let step_safe = if step_any {
        None
    } else {
        let s = node
            .attr("step")
            .and_then(parse_finite_f64)
            .filter(|&v| v > 1.0e-12)
            .unwrap_or(1.0);
        Some(s)
    };

    let mut invalid = false;
    let num_val = match node.attr("value").map(str::trim) {
        Some(raw) if !raw.is_empty() => match parse_finite_f64(raw) {
            Some(v) => v,
            None => {
                record_validation_error(ctx, node, "non-finite or invalid number");
                invalid = true;
                0.0
            }
        },
        _ => {
            if node.has_attr("required") {
                record_validation_error(ctx, node, "number required");
                invalid = true;
            }
            0.0
        }
    };

    if !invalid {
        if let Some(mn) = min_opt
            && num_val < mn
        {
            record_validation_error(ctx, node, "number below min");
            invalid = true;
        }
        if let Some(mx) = max_opt
            && num_val > mx
        {
            record_validation_error(ctx, node, "number above max");
            invalid = true;
        }
        if let Some(st) = step_safe {
            let base = min_opt.unwrap_or(0.0);
            let diff = num_val - base;
            if !diff.is_finite() {
                record_validation_error(ctx, node, "step range overflow");
                invalid = true;
            } else {
                let ratio = diff / st;
                if !ratio.is_finite() {
                    record_validation_error(ctx, node, "step mismatch");
                    invalid = true;
                } else {
                    let rem = ratio - floor_f64(ratio + 0.5);
                    if !rem.is_finite() {
                        record_validation_error(ctx, node, "step mismatch");
                        invalid = true;
                    }
                }
            }
        }
    }

    record_form_value(ctx, node, FormControlValue::Number(num_val));

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Number),
        node.interactive_flags(),
        SpringParams {
            omega0: 30.0,
            zeta: 0.85,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let display = format!("{num_val}");

    if can_draw(ctx, lbox) {
        emit_input_tray(ctx, node, lbox, &style, style.border_radius.max(6.0), disabled, invalid, false)?;

        let fs = scaled_font_style(ctx, &style, (style.font_size * 0.9).min(lbox.height * 0.6), 400);
        let fitted = truncate_to_fit(&display, (lbox.width - 34.0).max(8.0), fs.size_em);
        let _ = ctx.emit_text_run(
            node.id,
            &fitted,
            Vec3::new(
                lbox.x + 10.0,
                lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                lbox.front_z() + TEXT_Z_BIAS,
            ),
            fs,
            if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY },
        )?;

        // Right-aligned up/down stepper keycaps + analytical triangular ClosedContour2D arrows
        let step_w = 18.0;
        let sx = lbox.right() - 0.5 * step_w - 2.0;
        let cy = lbox.y + 0.5 * lbox.height;
        let half_h = (0.25 * lbox.height - 1.5).max(3.0);
        let key_mat = CompileCtx::solid_material(COL_ACCENT_SECONDARY, COL_BORDER_DEFAULT, 0.75, 0.3);
        let arrow_mat = CompileCtx::solid_material(
            if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY },
            COL_TRANSPARENT,
            0.0,
            0.0,
        );
        let z_step = lbox.front_z() + 0.4;

        // Up stepper keycap & triangle
        let up_cy = cy + half_h + 0.5;
        ctx.emit_extruded_rounded_rect(
            node.id,
            Vec3::new(sx, up_cy, z_step),
            [0.5 * step_w, half_h],
            2.0,
            0.75,
            0.2,
            Transform3D::IDENTITY,
            key_mat,
        )?;
        let up_tri = [
            ContourSeg2D::Line {
                p0: Vec2::new(sx - 3.5, up_cy - 1.8),
                p1: Vec2::new(sx + 3.5, up_cy - 1.8),
            },
            ContourSeg2D::Line {
                p0: Vec2::new(sx + 3.5, up_cy - 1.8),
                p1: Vec2::new(sx, up_cy + 2.2),
            },
            ContourSeg2D::Line {
                p0: Vec2::new(sx, up_cy + 2.2),
                p1: Vec2::new(sx - 3.5, up_cy - 1.8),
            },
        ];
        ctx.emit_closed_contour_2d(node.id, &up_tri, z_step + 0.9, 0.25, false, Transform3D::IDENTITY, arrow_mat)?;

        // Down stepper keycap & triangle
        let dn_cy = cy - half_h - 0.5;
        ctx.emit_extruded_rounded_rect(
            node.id,
            Vec3::new(sx, dn_cy, z_step),
            [0.5 * step_w, half_h],
            2.0,
            0.75,
            0.2,
            Transform3D::IDENTITY,
            key_mat,
        )?;
        let dn_tri = [
            ContourSeg2D::Line {
                p0: Vec2::new(sx - 3.5, dn_cy + 1.8),
                p1: Vec2::new(sx + 3.5, dn_cy + 1.8),
            },
            ContourSeg2D::Line {
                p0: Vec2::new(sx + 3.5, dn_cy + 1.8),
                p1: Vec2::new(sx, dn_cy - 2.2),
            },
            ContourSeg2D::Line {
                p0: Vec2::new(sx, dn_cy - 2.2),
                p1: Vec2::new(sx - 3.5, dn_cy + 1.8),
            },
        ];
        ctx.emit_closed_contour_2d(node.id, &dn_tri, z_step + 0.9, 0.25, false, Transform3D::IDENTITY, arrow_mat)?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_number = tray_slab U stepper_up_tri U stepper_dn_tri (val={num_val}, step_safe={:?})",
        step_safe
    );
    let sdf_eq = "min(f_slab_tray, f_contour_tri_up, f_contour_tri_dn)";
    let depth_eq = format!("z_number = {:.2} + 1.5*dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Number),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(0.85)*(30)*u' + 30^2*u = 0 (step>0 guarded)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = display;
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 14. `<input type="range">` — Extruded track capsule + progress fill capsule + 3D spherical thumb + `min == max` guard!
fn compile_input_range(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    let min_v = node.attr("min").and_then(parse_finite_f64).unwrap_or(0.0);
    let max_raw = node.attr("max").and_then(parse_finite_f64).unwrap_or(100.0);
    let max_v = if max_raw < min_v { min_v } else { max_raw };
    let default_v = 0.5 * min_v + 0.5 * max_v;
    let val = node
        .attr("value")
        .and_then(parse_finite_f64)
        .unwrap_or(default_v)
        .clamp(min_v, max_v);

    // Overflow-safe half-span ratio + explicit `min >= max` div-by-zero guard (`DEF-RT-2A-09`)
    let half_span = 0.5 * max_v - 0.5 * min_v;
    let t = if !half_span.is_finite() || half_span <= 0.5e-12 {
        0.5
    } else {
        let half_num = 0.5 * val - 0.5 * min_v;
        if half_num.is_finite() {
            (half_num / half_span).clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    record_form_value(ctx, node, FormControlValue::Number(val));

    // Tactile thumb spring (omega0=32, zeta=0.78) on signed displacement clamped strictly to [x_L, x_R]
    let spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Range),
        node.interactive_flags(),
        SpringParams {
            omega0: 32.0,
            zeta: 0.78,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        let thumb_r = (lbox.height * 0.36).clamp(3.0, 9.0);
        let track_r = (lbox.height * 0.14).clamp(1.2, 3.5);
        let x_l = lbox.x + thumb_r;
        let x_r = (lbox.right() - thumb_r).max(x_l);
        let cy = lbox.y + 0.5 * lbox.height;
        let z_track = lbox.front_z() + CONTROL_Z_BIAS;

        let thumb_x = (x_l + t * (x_r - x_l) + spring.spring_current.pos.x).clamp(x_l, x_r);

        // Full slider track capsule
        let track_mat = CompileCtx::solid_material(COL_TRACK_BG, COL_BORDER_DEFAULT, 0.5, 0.0);
        ctx.emit_capsule(
            node.id,
            Vec3::new(x_l, cy, z_track),
            Vec3::new(x_r, cy, z_track),
            track_r,
            track_mat,
        )?;

        // Active filled progress capsule
        let fill_col = if disabled { COL_BORDER_DISABLED } else { COL_ACCENT_PRIMARY };
        let fill_mat = CompileCtx::solid_material(fill_col, COL_TRANSPARENT, 0.0, 0.0);
        ctx.emit_capsule(
            node.id,
            Vec3::new(x_l, cy, z_track + 0.25),
            Vec3::new(thumb_x, cy, z_track + 0.25),
            track_r * 1.05,
            fill_mat,
        )?;

        // 3D Spherical thumb
        let thumb_col = if disabled { COL_TEXT_DISABLED } else { COL_THUMB };
        let thumb_mat = CompileCtx::solid_material(thumb_col, COL_BORDER_FOCUS, 1.0, 0.0);
        ctx.emit_sphere(
            node.id,
            Vec3::new(thumb_x, cy, z_track + 0.8),
            thumb_r,
            thumb_mat,
        )?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_range = track_cap U fill_cap(t={:.4}) U thumb_sphere(x clamped [x_L, x_R])",
        t
    );
    let sdf_eq = "min(f_cap_track, f_cap_fill, f_sphere_thumb)";
    let depth_eq = format!("z_range = {:.2} + 2*dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Range),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "x'' + 2*(0.78)*(32)*x' + 32^2*x = 0 (clamped [x_L, x_R], min==max guarded)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = format!("{val}");
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 15. `<input type="color">` — 3D OKLCH Hue Torus + Operator B `oklch_lc_slice_sdf` 2D `(L, C)` gamut slice + active swatch slab!
fn compile_input_color(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    let default_black = OklchColor::new(0.0, 0.0, 0.0, 1.0);
    let mut invalid = false;
    let color = match node.attr("value").map(str::trim) {
        Some(raw) if !raw.is_empty() => match validate_html_color_hex(raw) {
            Some(c) => c,
            None => {
                record_validation_error(ctx, node, "invalid HTML hex color (expected #RRGGBB)");
                invalid = true;
                default_black
            }
        },
        _ => default_black,
    };

    // Exact Operator B Ottosson full-sRGB gamut evaluation (`oklch_srgb_max_chroma` & `oklch_lc_slice_sdf`)
    let c_max = oklch_srgb_max_chroma(color.l, color.h)?;
    let slice_sdf = oklch_lc_slice_sdf(color.l, color.c, color.h)?;

    record_form_value(ctx, node, FormControlValue::Color(color));

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Color),
        node.interactive_flags(),
        SpringParams {
            omega0: 28.0,
            zeta: 0.90,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, true, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        // 1. Active color swatch slab (always emitted across all display classes)
        let swatch_border = if invalid {
            COL_BORDER_INVALID
        } else if disabled {
            COL_BORDER_DISABLED
        } else {
            COL_BORDER_DEFAULT
        };
        let swatch_mat = CompileCtx::solid_material(color, swatch_border, 1.5, 1.0);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center() + Vec3::new(0.0, 0.0, CONTROL_Z_BIAS),
            [0.5 * lbox.width, 0.5 * lbox.height],
            style.border_radius.max(5.0),
            (0.5 * lbox.depth.max(4.0)).max(1.5),
            1.0,
            style.transform,
            swatch_mat,
        )?;

        let z_top = ctx.z_allocator.alloc_top_layer_z();

        match ctx.display_class {
            DisplayClass::Class0BrailleTty | DisplayClass::Class1AMono1Bit => {
                // Class 0 / Class 1A degradation: 3 analytical L / C / H slider tracks + thumbs
                let slider_w = 100.0;
                let base_y = lbox.y - 16.0;
                let norm_c = if c_max > 1.0e-9 {
                    (color.c / c_max).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let h_mod = color.h - floor_f64(color.h / TAU) * TAU;
                let norm_h = (h_mod / TAU).clamp(0.0, 1.0);
                let track_mat = CompileCtx::solid_material(COL_TRACK_BG, COL_BORDER_DEFAULT, 0.5, 0.0);
                let thumb_mat = CompileCtx::solid_material(COL_THUMB, COL_BORDER_FOCUS, 0.5, 0.0);
                for (i, frac) in [color.l.clamp(0.0, 1.0), norm_c, norm_h].iter().enumerate() {
                    let sy = base_y - (i as f64) * 14.0;
                    ctx.emit_capsule(
                        node.id,
                        Vec3::new(lbox.x, sy, z_top),
                        Vec3::new(lbox.x + slider_w, sy, z_top),
                        2.0,
                        track_mat,
                    )?;
                    ctx.emit_sphere(
                        node.id,
                        Vec3::new(lbox.x + frac * slider_w, sy, z_top + 1.0),
                        4.0,
                        thumb_mat,
                    )?;
                }
            }
            DisplayClass::Class1BRgbRaster
            | DisplayClass::Class2Vector
            | DisplayClass::Class3GpuSdf => {
                // Top-Layer OKLCH 3D Picker panel: Hue Torus + Operator B ColorSlice2D + reticles
                let picker_r = 46.0;
                let picker_c = Vec3::new(lbox.x + picker_r + 12.0, lbox.y - picker_r - 16.0, z_top);
                let panel_mat =
                    CompileCtx::solid_material(COL_PANEL_TOP_LAYER, COL_BORDER_DEFAULT, 1.25, 1.5);
                emit_top_layer_slab(
                    ctx,
                    node.id,
                    picker_c,
                    [picker_r + 12.0, picker_r + 12.0],
                    8.0,
                    2.0,
                    panel_mat,
                );

                // 3D OKLCH Hue Torus (`f_torus`)
                let torus_mat = CompileCtx::solid_material(color, COL_BORDER_FOCUS, 1.0, 0.5);
                ctx.emit_torus(
                    node.id,
                    picker_c + Vec3::new(0.0, 0.0, 2.5),
                    Vec3::Z,
                    picker_r,
                    5.5,
                    torus_mat,
                )?;

                // Hue marker sphere along the torus ring
                let (sh, ch) = sincos_f64(color.h);
                let marker_mat = CompileCtx::solid_material(COL_THUMB, COL_BORDER_FOCUS, 1.0, 0.0);
                ctx.emit_sphere(
                    node.id,
                    Vec3::new(
                        picker_c.x + ch * picker_r,
                        picker_c.y + sh * picker_r,
                        picker_c.z + 4.5,
                    ),
                    4.5,
                    marker_mat,
                )?;

                // Operator B 2D `(L, C)` sRGB Gamut Slice (`PrimitiveGeom::ColorSlice2D`)
                let slice_half = Vec2::new(picker_r * 0.58, picker_r * 0.58);
                let slice_mat = CompileCtx::solid_material(color, COL_BORDER_DEFAULT, 0.75, 0.0);
                ctx.emit_color_slice_2d(
                    node.id,
                    picker_c + Vec3::new(0.0, 0.0, 3.0),
                    slice_half,
                    color.h,
                    slice_mat,
                )?;

                // Active (L, C) reticle sphere inside the 2D gamut slice
                let norm_c = if c_max > 1.0e-9 {
                    (color.c / c_max).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let ret_x = picker_c.x + (2.0 * color.l.clamp(0.0, 1.0) - 1.0) * slice_half.x;
                let ret_y = picker_c.y + (2.0 * norm_c - 1.0) * slice_half.y;
                ctx.emit_sphere(
                    node.id,
                    Vec3::new(ret_x, ret_y, picker_c.z + 4.8),
                    3.2,
                    marker_mat,
                )?;
            }
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_color = swatch_slab U hue_torus(H={:.3}) U ColorSlice2D(L={:.3}, C={:.3}, C_max={:.4})",
        color.h, color.l, color.c, c_max
    );
    let sdf_eq = format!(
        "min(f_slab_swatch, f_torus_hue, oklch_lc_slice_sdf(L,C,H)={:.5})",
        slice_sdf
    );
    let depth_eq = format!("z_color = {:.2}, z_picker = z_top", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Color),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(0.90)*(28)*u' + 28^2*u = 0 (Operator B full-sRGB OKLCH)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = format!("oklch({:.4} {:.4} {:.4})", color.l, color.c, color.h);
    rec.attributes
        .insert(String::from("data-vux-oklch-slice-sdf"), format!("{slice_sdf:.6}"));
    rec.attributes
        .insert(String::from("data-vux-oklch-c-max"), format!("{c_max:.6}"));
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 16 & `T-API-05`: `<input type="checkbox">` (beveled square tray + Bézier checkmark)
/// AND `<input type="checkbox" switch>` (pill capsule track + critically damped `zeta >= 1.0` sliding sphere toggle).
fn compile_input_checkbox_or_switch(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);
    let is_switch = node.has_attr("switch");
    let checked = node.has_attr("checked");
    let indeterminate = !is_switch && node.has_attr("indeterminate");

    record_form_value(
        ctx,
        node,
        FormControlValue::Bool { checked, is_switch },
    );

    if node.has_attr("required") && !checked {
        record_validation_error(ctx, node, "checkbox must be checked");
    }

    // Critically damped zeta == 1.0 spring (zero overshoot on switch knob & checkbox draw-in!)
    let spring_params = critical_spring(32.0);
    let init_u = if checked {
        Vec3::new(-0.25, 0.0, 0.0)
    } else {
        Vec3::ZERO
    };
    let spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Checkbox),
        node.interactive_flags(),
        spring_params,
        SpringState::new(init_u, Vec3::ZERO),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, checked, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        let z_ctrl = lbox.front_z() + CONTROL_Z_BIAS;
        if is_switch {
            // Native 2025/2026 `<input type="checkbox" switch>`: pill Capsule track + sliding Sphere knob
            let track_r = (0.46 * lbox.height).max(4.0);
            let knob_r = (track_r * 0.78).max(2.5);
            let x_l = lbox.x + track_r;
            let x_r = (lbox.right() - track_r).max(x_l);
            let cy = lbox.y + 0.5 * lbox.height;

            let track_col = if disabled {
                COL_TRAY_DISABLED_BG
            } else if checked {
                COL_ACCENT_PRIMARY
            } else {
                COL_TRACK_BG
            };
            let track_mat = CompileCtx::solid_material(track_col, COL_BORDER_DEFAULT, 1.0, 0.0);
            ctx.emit_capsule(
                node.id,
                Vec3::new(x_l, cy, z_ctrl),
                Vec3::new(x_r, cy, z_ctrl),
                track_r,
                track_mat,
            )?;

            let target_t = if checked {
                (1.0 + spring.spring_current.pos.x).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let knob_x = (x_l + target_t * (x_r - x_l)).clamp(x_l, x_r);
            let knob_col = if disabled { COL_TEXT_DISABLED } else { COL_THUMB };
            let knob_mat = CompileCtx::solid_material(knob_col, COL_BORDER_FOCUS, 0.75, 0.0);
            ctx.emit_sphere(
                node.id,
                Vec3::new(knob_x, cy, z_ctrl + 0.8),
                knob_r,
                knob_mat,
            )?;
        } else {
            // Standard Checkbox: beveled square tray + Bézier checkmark curve (or indeterminate dash)
            let fill = if disabled {
                COL_TRAY_DISABLED_BG
            } else if checked || indeterminate {
                COL_ACCENT_PRIMARY
            } else {
                COL_TRAY_BG
            };
            let border = if disabled {
                COL_BORDER_DISABLED
            } else if checked || indeterminate {
                COL_BORDER_FOCUS
            } else {
                COL_BORDER_DEFAULT
            };
            let hx = 0.5 * lbox.width;
            let hy = 0.5 * lbox.height;
            let cr = (0.22 * hx.min(hy)).clamp(0.0, 4.0);
            let hz = (0.5 * lbox.depth.max(3.0)).max(1.0);
            let tray_mat = CompileCtx::solid_material(fill, border, 1.5, cr * 0.3);
            ctx.emit_extruded_rounded_rect(
                node.id,
                lbox.center() + Vec3::new(0.0, 0.0, CONTROL_Z_BIAS),
                [hx, hy],
                cr,
                hz,
                (cr * 0.3).min(hz),
                style.transform,
                tray_mat,
            )?;

            let mark_col = if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY };
            let mark_mat = CompileCtx::solid_material(mark_col, mark_col, 2.0, 0.0);
            let z_mark = z_ctrl + 0.6;
            if checked {
                // Analytical quadratic Bézier checkmark curve
                let p0 = Vec3::new(lbox.x + 0.22 * lbox.width, lbox.y + 0.50 * lbox.height, z_mark);
                let p1 = Vec3::new(lbox.x + 0.42 * lbox.width, lbox.y + 0.22 * lbox.height, z_mark);
                let p2 = Vec3::new(lbox.x + 0.80 * lbox.width, lbox.y + 0.78 * lbox.height, z_mark);
                ctx.emit_quad_bezier(node.id, p0, p1, p2, mark_mat)?;
            } else if indeterminate {
                ctx.emit_capsule(
                    node.id,
                    Vec3::new(lbox.x + 0.24 * lbox.width, lbox.y + 0.5 * lbox.height, z_mark),
                    Vec3::new(lbox.x + 0.76 * lbox.width, lbox.y + 0.5 * lbox.height, z_mark),
                    1.2,
                    mark_mat,
                )?;
            }
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let (b_eq, s_eq, k_eq) = if is_switch {
        (
            "B_switch = pill_track_cap U sliding_knob_sphere(x clamped [x_L, x_R])",
            "min(f_cap_track, f_sphere_knob(p - c(t)))",
            "u'' + 2*(1.0)*(32)*u' + 32^2*u = 0 (critically damped switch toggle)",
        )
    } else {
        (
            "B_checkbox = beveled_square_slab U quad_bezier_checkmark",
            "min(f_slab_box, f_quad_bezier_check)",
            "u'' + 2*(1.0)*(32)*u' + 32^2*u = 0 (critically damped toggle)",
        )
    };
    let depth_eq = format!("z_checkbox = {:.2} + 1.8*dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Checkbox),
        lbox,
        ElementEquations {
            boundary: b_eq,
            sdf: s_eq,
            depth: &depth_eq,
            kinematics: k_eq,
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    if is_switch {
        rec.flags.insert(InteractiveApiFlag::SWITCH);
        rec.attributes
            .insert(String::from("data-vux-switch"), String::from("true"));
    }
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 17. `<input type="radio">` — Concentric outer `Torus` ring + critically damped (`zeta == 1.0`) non-negative inner `Sphere`.
fn compile_input_radio(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);
    let checked = node.has_attr("checked");

    record_form_value(
        ctx,
        node,
        FormControlValue::Bool {
            checked,
            is_switch: false,
        },
    );

    // STRICTLY critically damped (zeta == 1.0) so inner core sphere radius NEVER goes negative (`DEF-P4-02`)!
    let spring_params = critical_spring(30.0);
    let init_u = if checked {
        Vec3::new(-0.35, 0.0, 0.0)
    } else {
        Vec3::ZERO
    };
    let spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Radio),
        node.interactive_flags(),
        spring_params,
        SpringState::new(init_u, Vec3::ZERO),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, checked, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let r_scale = if checked {
        (1.0 + spring.spring_current.pos.x).max(0.0)
    } else {
        0.0
    };

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        let c = lbox.center() + Vec3::new(0.0, 0.0, CONTROL_Z_BIAS);
        let outer_r = (0.42 * lbox.width.min(lbox.height)).max(3.0);
        let tube_r = (outer_r * 0.22).max(0.8);
        let ring_col = if disabled {
            COL_BORDER_DISABLED
        } else if checked {
            COL_ACCENT_PRIMARY
        } else {
            COL_BORDER_DEFAULT
        };
        let ring_mat = CompileCtx::solid_material(ring_col, ring_col, 0.5, 0.0);
        ctx.emit_torus(node.id, c, Vec3::Z, outer_r, tube_r, ring_mat)?;

        if checked {
            let core_r = (outer_r * 0.52 * r_scale).max(0.5);
            let core_col = if disabled {
                COL_TEXT_DISABLED
            } else {
                COL_ACCENT_PRIMARY
            };
            let core_mat = CompileCtx::solid_material(core_col, COL_TRANSPARENT, 0.0, 0.0);
            ctx.emit_sphere(node.id, c + Vec3::new(0.0, 0.0, 0.5), core_r, core_mat)?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_radio = torus_ring U inner_sphere(r_scale={:.4} >= 0)",
        r_scale
    );
    let sdf_eq = "min(f_torus(p; R_o, r_o), f_sphere(p; max(0, r_i(t))))";
    let depth_eq = format!("z_radio = {:.2} + 1.8*dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Radio),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "r'' + 2*(1.0)*(30)*r' + 30^2*r = 0; r_i(t) >= 0 (critically damped)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 18. `<input type="file">` — Dashed vector drop-zone + upload arrow Bézier icon + filename badge chip (sandboxed bridge only!).
fn compile_input_file(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    // Sandboxed bridge metadata ONLY (strips any path prefixes; zero raw OS filesystem enumeration!)
    let mut files: Vec<String> = Vec::new();
    if let Some(raw_files) = node.attr("data-vux-files").or_else(|| node.attr("value")) {
        for part in raw_files.split(',') {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                let basename = trimmed
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(trimmed);
                if !basename.is_empty() {
                    files.push(String::from(basename));
                }
            }
        }
    }
    record_form_value(ctx, node, FormControlValue::Files(files.clone()));
    ctx.require_host_capability(
        HostCapabilityKind::FilePicker,
        node.id,
        "input[type=file] requires host file-picker bridge; only basename metadata is permitted",
    );

    if node.has_attr("required") && files.is_empty() {
        record_validation_error(ctx, node, "file selection required");
    }

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::File),
        node.interactive_flags(),
        SpringParams {
            omega0: 24.0,
            zeta: 0.90,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::default(),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        let z_ctrl = lbox.front_z() + CONTROL_Z_BIAS;
        // Drop-zone base slab
        let bg_mat = CompileCtx::solid_material(
            if disabled { COL_TRAY_DISABLED_BG } else { COL_TRAY_BG },
            COL_TRANSPARENT,
            0.0,
            0.5,
        );
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [0.5 * lbox.width, 0.5 * lbox.height],
            6.0,
            (0.5 * lbox.depth.max(2.0)).max(1.0),
            0.5,
            style.transform,
            bg_mat,
        )?;

        // Vectorized dashed border around perimeter (analytic Line segments)
        let dash_col = if disabled { COL_BORDER_DISABLED } else { COL_BORDER_FOCUS };
        let dash_mat = CompileCtx::solid_material(dash_col, dash_col, 1.4, 0.0);
        let dash_step = 12.0;
        let dash_len = 6.0;
        let mut x = lbox.x + 2.0;
        while x < lbox.right() - 2.0 {
            let x_end = (x + dash_len).min(lbox.right() - 2.0);
            ctx.emit_line(node.id, Vec3::new(x, lbox.top(), z_ctrl), Vec3::new(x_end, lbox.top(), z_ctrl), dash_mat)?;
            ctx.emit_line(node.id, Vec3::new(x, lbox.y, z_ctrl), Vec3::new(x_end, lbox.y, z_ctrl), dash_mat)?;
            x += dash_step;
        }
        let mut y = lbox.y + 2.0;
        while y < lbox.top() - 2.0 {
            let y_end = (y + dash_len).min(lbox.top() - 2.0);
            ctx.emit_line(node.id, Vec3::new(lbox.x, y, z_ctrl), Vec3::new(lbox.x, y_end, z_ctrl), dash_mat)?;
            ctx.emit_line(node.id, Vec3::new(lbox.right(), y, z_ctrl), Vec3::new(lbox.right(), y_end, z_ctrl), dash_mat)?;
            y += dash_step;
        }

        // Upload arrow Bezier + shaft icon on the left
        let ux = lbox.x + 16.0;
        let uy = lbox.y + 0.5 * lbox.height;
        let arrow_mat = CompileCtx::solid_material(COL_ACCENT_PRIMARY, COL_ACCENT_PRIMARY, 1.6, 0.0);
        ctx.emit_capsule(
            node.id,
            Vec3::new(ux, uy - 5.0, z_ctrl + 0.2),
            Vec3::new(ux, uy + 5.0, z_ctrl + 0.2),
            0.9,
            arrow_mat,
        )?;
        ctx.emit_quad_bezier(
            node.id,
            Vec3::new(ux - 4.5, uy + 1.5, z_ctrl + 0.2),
            Vec3::new(ux, uy + 6.5, z_ctrl + 0.2),
            Vec3::new(ux + 4.5, uy + 1.5, z_ctrl + 0.2),
            arrow_mat,
        )?;

        // Filename badge chip slab + vux-font label
        let chip_x0 = lbox.x + 30.0;
        let chip_w = (lbox.width - 38.0).max(20.0);
        let chip_h = (lbox.height - 10.0).max(12.0);
        let chip_mat = CompileCtx::solid_material(COL_ACCENT_SECONDARY, COL_BORDER_DEFAULT, 0.75, 0.4);
        ctx.emit_extruded_rounded_rect(
            node.id,
            Vec3::new(chip_x0 + 0.5 * chip_w, uy, z_ctrl + 0.2),
            [0.5 * chip_w, 0.5 * chip_h],
            4.0,
            0.75,
            0.2,
            Transform3D::IDENTITY,
            chip_mat,
        )?;

        let badge_txt = if files.is_empty() {
            String::from("Choose file")
        } else {
            files.join(", ")
        };
        let fs = scaled_font_style(ctx, &style, (style.font_size * 0.85).min(chip_h * 0.65), 500);
        let fitted = truncate_to_fit(&badge_txt, (chip_w - 8.0).max(8.0), fs.size_em);
        let _ = ctx.emit_text_run(
            node.id,
            &fitted,
            Vec3::new(
                chip_x0 + 6.0,
                uy - 0.35 * fs.size_em,
                z_ctrl + TEXT_Z_BIAS + 0.6,
            ),
            fs,
            if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY },
        )?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = "B_file = dashed_dropzone U upload_bezier_arrow U filename_badge_chip";
    let sdf_eq = "min(f_slab_dropzone, min_k f_line_dash_k, f_quad_upload, f_slab_chip)";
    let depth_eq = format!("z_file = {:.2} + 1.8*dz_0", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::File),
        lbox,
        ElementEquations {
            boundary: boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "u'' + 2*(0.90)*(24)*u' + 24^2*u = 0 (sandboxed bridge, 0 raw fs enum)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = files.join(", ");
    rec.attributes.insert(
        String::from("data-vux-sandbox-bridge"),
        String::from("browser-datatransfer-only"),
    );
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 19, 21, 22: `<input type="submit|reset|button">` — Distinct 3D beveled pill/action buttons + reset arc icon.
fn compile_input_action_button(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    ty: InputType,
) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);

    // Button uses critically damped spring (zeta=1.0); Submit/Reset use Snappy Tap (omega0=28, zeta=0.85) on signed delta_z
    let spring_params = match ty {
        InputType::Button => critical_spring(28.0),
        _ => snappy_tap_spring(),
    };
    let spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(ty),
        node.interactive_flags(),
        spring_params,
        SpringState::new(Vec3::new(0.0, 0.0, -0.4), Vec3::ZERO),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let dz = spring.spring_current.pos.z;
    let default_label = match ty {
        InputType::Submit => "Submit",
        InputType::Reset => "Reset",
        _ => "",
    };
    let label = node
        .attr("value")
        .filter(|v| !v.is_empty())
        .unwrap_or(default_label);

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    if can_draw(ctx, lbox) {
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let hz = (0.5 * lbox.depth.max(4.0)).max(1.5);
        let cr = match ty {
            InputType::Submit | InputType::Reset => hy.min(hx), // Pill silhouette
            _ => style.border_radius.max(6.0).min(hx.min(hy)),
        };
        let br = (cr * 0.25).min(hz * 0.5);
        let (fill, border, stroke_w) = match ty {
            InputType::Submit => (
                if disabled { COL_TRAY_DISABLED_BG } else { COL_ACCENT_PRIMARY },
                if disabled { COL_BORDER_DISABLED } else { COL_BORDER_FOCUS },
                1.5,
            ),
            InputType::Reset => (
                // Outlined secondary 3D pill button
                OklchColor::new(0.20, 0.015, 4.45, 0.45),
                if disabled { COL_BORDER_DISABLED } else { COL_BORDER_DEFAULT },
                1.75,
            ),
            _ => (
                if disabled { COL_TRAY_DISABLED_BG } else { COL_ACCENT_SECONDARY },
                if disabled { COL_BORDER_DISABLED } else { COL_BORDER_DEFAULT },
                1.25,
            ),
        };
        let mat = CompileCtx::solid_material(fill, border, stroke_w, br);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center() + Vec3::new(0.0, 0.0, CONTROL_Z_BIAS + dz),
            [hx, hy],
            cr,
            hz,
            br,
            style.transform,
            mat,
        )?;

        let mut text_inset = 10.0;
        if ty == InputType::Reset {
            // Vectorized reset counter-clockwise arc arrow (QuadBezier + 2 arrowhead lines)
            let ax = lbox.x + 14.0;
            let ay = lbox.y + 0.5 * lbox.height;
            let az = lbox.front_z() + CONTROL_Z_BIAS + dz + 0.35;
            let arc_col = if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY };
            let arc_mat = CompileCtx::solid_material(arc_col, arc_col, 1.5, 0.0);
            ctx.emit_quad_bezier(
                node.id,
                Vec3::new(ax + 4.0, ay + 3.0, az),
                Vec3::new(ax - 5.5, ay + 4.5, az),
                Vec3::new(ax - 4.0, ay - 3.5, az),
                arc_mat,
            )?;
            ctx.emit_quad_bezier(
                node.id,
                Vec3::new(ax - 4.0, ay - 3.5, az),
                Vec3::new(ax + 2.0, ay - 6.0, az),
                Vec3::new(ax + 4.5, ay - 1.5, az),
                arc_mat,
            )?;
            ctx.emit_line(
                node.id,
                Vec3::new(ax + 4.0, ay + 3.0, az),
                Vec3::new(ax + 1.0, ay + 4.8, az),
                arc_mat,
            )?;
            ctx.emit_line(
                node.id,
                Vec3::new(ax + 4.0, ay + 3.0, az),
                Vec3::new(ax + 5.2, ay + 0.2, az),
                arc_mat,
            )?;
            text_inset = 24.0;
        }

        if !label.is_empty() {
            let weight = if ty == InputType::Submit { 700 } else { 500 };
            let fs = scaled_font_style(ctx, &style, (style.font_size * 0.9).min(lbox.height * 0.6), weight);
            let fitted = truncate_to_fit(label, (lbox.width - text_inset - 8.0).max(8.0), fs.size_em);
            let _ = ctx.emit_text_run(
                node.id,
                &fitted,
                Vec3::new(
                    lbox.x + text_inset,
                    lbox.y + 0.5 * (lbox.height - fs.size_em * 0.7),
                    lbox.front_z() + CONTROL_Z_BIAS + TEXT_Z_BIAS + dz,
                ),
                fs,
                if disabled { COL_TEXT_DISABLED } else { COL_TEXT_PRIMARY },
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let (b_eq, s_eq, k_eq) = match ty {
        InputType::Submit => (
            "B_submit = raised_pill_slab U bold_glyph_run",
            "min(f_slab_pill_primary, f_glyph_bold)",
            "z'' + 2*(0.85)*(28)*z' + 28^2*z = 0 (Snappy Tap submit)",
        ),
        InputType::Reset => (
            "B_reset = outlined_pill_slab U reset_arc_bezier U glyph_run",
            "min(f_slab_pill_outline, f_bezier_arc, f_glyph)",
            "z'' + 2*(0.85)*(28)*z' + 28^2*z = 0 (Snappy Tap reset)",
        ),
        _ => (
            "B_button = beveled_action_slab U glyph_run",
            "min(f_slab_button, f_glyph)",
            "z'' + 2*(1.0)*(28)*z' + 28^2*z = 0 (critically damped button)",
        ),
    };
    let depth_eq = format!("z_{} = {:.2} + 2*dz_0 + dz_press(t)", ty.attr_name(), lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(ty),
        lbox,
        ElementEquations {
            boundary: b_eq,
            sdf: s_eq,
            depth: &depth_eq,
            kinematics: k_eq,
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = String::from(label);
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// 20. `<input type="image">` — Vectorized image-submit button via `vectorize_raster_rgba` analytical badge + submit semantics (ZERO retained raster!).
fn compile_input_image(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let disabled = is_control_effectively_disabled(ctx.dom, node.id);
    let src = node.attr("src").unwrap_or("");
    let alt = node.attr("alt").unwrap_or("Submit");

    let spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Input(InputType::Image),
        node.interactive_flags(),
        snappy_tap_spring(),
        SpringState::new(Vec3::new(0.0, 0.0, -0.4), Vec3::ZERO),
        CONTROL_Z_BIAS,
    )?;
    set_interactive_state_flags(ctx, node.id, disabled, false, false, false);
    if !disabled {
        ctx.register_focusable(node.id);
    }

    let dz = spring.spring_current.pos.z;
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let mut vec_poly_count = 0usize;

    if can_draw(ctx, lbox) {
        let z_btn = lbox.front_z() + CONTROL_Z_BIAS + dz;
        let frame_mat = CompileCtx::solid_material(
            COL_ACCENT_SECONDARY,
            if disabled { COL_BORDER_DISABLED } else { COL_BORDER_FOCUS },
            1.5,
            1.0,
        );
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center() + Vec3::new(0.0, 0.0, CONTROL_Z_BIAS + dz),
            [0.5 * lbox.width, 0.5 * lbox.height],
            style.border_radius.max(6.0),
            (0.5 * lbox.depth.max(4.0)).max(1.5),
            1.0,
            style.transform,
            frame_mat,
        )?;

        // Generate deterministic 4x4 synthetic geometric RGBA pattern seeded from `src` and
        // convert strictly via `vectorize_raster_rgba` into pure analytical `VuxImageAsset` polygons!
        let seed_hash = src.bytes().fold(0x5A3Cu32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
        let c1 = [
            ((seed_hash & 0x7F) as u8).saturating_add(90),
            (((seed_hash >> 7) & 0x7F) as u8).saturating_add(80),
            210u8,
            255u8,
        ];
        let c2 = [
            45u8,
            (((seed_hash >> 14) & 0x7F) as u8).saturating_add(100),
            (((seed_hash >> 21) & 0x7F) as u8).saturating_add(110),
            255u8,
        ];
        let mut rgba = vec![0u8; 4 * 4 * 4];
        for py in 0..4usize {
            for px in 0..4usize {
                let off = (py * 4 + px) * 4;
                let col = if (px < 2) ^ (py < 2) { c1 } else { c2 };
                rgba[off..off + 4].copy_from_slice(&col);
            }
        }
        let asset = vectorize_raster_rgba(4, 4, &rgba, 0.5, 16)?;
        vec_poly_count = asset.polygons.len();

        let inner_x = lbox.x + 4.0;
        let inner_y = lbox.y + 4.0;
        let inner_w = (lbox.width - 8.0).max(4.0);
        let inner_h = (lbox.height - 8.0).max(4.0);
        let sx = inner_w / asset.width.max(1.0);
        let sy = inner_h / asset.height.max(1.0);

        for poly in &asset.polygons {
            if poly.vertices.len() < 3 {
                continue;
            }
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for v in &poly.vertices {
                let wx = inner_x + v.x * sx;
                let wy = inner_y + v.y * sy;
                if wx < min_x { min_x = wx; }
                if wy < min_y { min_y = wy; }
                if wx > max_x { max_x = wx; }
                if wy > max_y { max_y = wy; }
            }
            let pmat = CompileCtx::solid_material(poly.base_color, COL_TRANSPARENT, 0.0, 0.0);
            ctx.emit_extruded_rounded_rect(
                node.id,
                Vec3::new(0.5 * (min_x + max_x), 0.5 * (min_y + max_y), z_btn + 0.35),
                [0.5 * (max_x - min_x), 0.5 * (max_y - min_y)],
                0.0,
                0.25,
                0.0,
                Transform3D::IDENTITY,
                pmat,
            )?;
        }

        if !alt.is_empty() {
            let fs = scaled_font_style(ctx, &style, (style.font_size * 0.75).min(lbox.height * 0.35), 600);
            let fitted = truncate_to_fit(alt, inner_w, fs.size_em);
            let _ = ctx.emit_text_run(
                node.id,
                &fitted,
                Vec3::new(inner_x + 2.0, inner_y + 2.0, z_btn + TEXT_Z_BIAS + 0.5),
                fs,
                COL_TEXT_PRIMARY,
            )?;
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_image_submit = button_slab U VuxImageAsset({vec_poly_count}_vector_polygons, 0_raster_bytes)"
    );
    let sdf_eq = "min(f_slab_button, min_p f_poly_vux_img_p)";
    let depth_eq = format!("z_image_submit = {:.2} + 2*dz_0 + dz_press(t)", lbox.z);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Input(InputType::Image),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "z'' + 2*(0.85)*(28)*z' + 28^2*z = 0 (image submit coord (x,y))",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.text_content = String::from(alt);
    rec.attributes
        .insert(String::from("data-vux-vectorized-polygons"), format!("{vec_poly_count}"));
    if disabled {
        rec.attributes
            .insert(String::from("data-vux-disabled"), String::from("true"));
    }
    ctx.emit_semantic_record(rec);
    Ok(())
}

/// Evaluates whether a spring-driven scalar parameter stays strictly non-negative across `times`.
/// Used for analytical verification of critically damped (`zeta >= 1.0`) widget kinematics.
pub fn verify_non_negative_spring_envelope(
    params: &SpringParams,
    init: &SpringState,
    base_value: f64,
    times: &[f64],
) -> Result<bool, VuxError> {
    for &t in times {
        let st = spring_eval_f64(params, init, t)?;
        let val = base_value + st.pos.x;
        if !val.is_finite() || val < -1.0e-12 {
            return Ok(false);
        }
    }
    Ok(true)
}
