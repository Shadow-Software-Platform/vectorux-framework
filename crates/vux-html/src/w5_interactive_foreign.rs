//! Parallel Team 5 (`w5_interactive_foreign.rs`): Interactive Disclosure/Top-Layer Widgets
//! (`<details>`, `<summary>`, `<dialog>`), Popover/Command/Draggable APIs (`T-API-02/03/06`),
//! SVG 2.0 Core (all 26 `SvgCoreTag`s, `T-SVG-01`..`T-SVG-26`), and MathML Core
//! (all 28 `MathCoreTag`s, `T-MATH-01`..`T-MATH-28`) (`VUX-SPEC-03` §3.4.2, `VUX-SPEC-04` §3.5 & §4).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` + `f64`, `#![forbid(unsafe_code)]`, zero third-party deps.
//! - Zero OS widgets, zero bitmap fonts, zero raster images, zero `HashMap`.
//! - Strictly iterative traversal across HTML, SVG, `<use>`, and MathML subtrees (zero recursion).
//! - Deterministic right-handed `+X RIGHT, +Y UP, +Z TOWARD VIEWER` coordinate polarity.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vux_bsp::DynamicSlab;
use vux_font::{FontStyle, TextDirection, measure_text_advance_f64};
use vux_math::{
    Aabb3D, ContourSeg2D, CubicBezier3D, FRAC_PI_2, GradientStop, Mat3, MaterialStyle, OklchColor,
    PI, PaintStyle, PrimitiveGeom, QuadBezier3D, RationalConicArc3, SpringParams, SpringState,
    Superellipse3, TAU, Transform3D, Vec2, Vec3, VuxError, VuxWarningCode, abs_f64, acos_f64,
    atan2_f64, ceil_f64, cos_f64, floor_f64, hypot_f64, sincos_f64, sqrt_f64, tan_f64,
};

use crate::aria::{AriaStates, VuxAriaNode};
use crate::layout3d::{CONTROL_Z_BIAS, LayoutBox3D, TEXT_Z_BIAS};
use crate::parser::{
    CssRule, DomNode, DomNodeKind, DomTree, MAX_SVG_USE_DEPTH, MAX_TABLE_SPAN, NodeId,
    parse_css_color, parse_css_length, parse_finite_f64,
};
use crate::scene_ir::{
    ChildControl, CompileCtx, ElementEquations, HostCapabilityKind, SemanticElementRecord,
    SvgFilterPolicy, VectorFieldKind, VectorFieldNode,
};
use crate::tags::{HtmlTag, InteractiveApiFlag, MathCoreTag, SvgCoreTag, VuxElementKind};

/// Small numerical floor guarding `0 / 0` denominators in gradients, patterns, and arcs.
const EPS_DENOM: f64 = 1.0e-12;
const EPS_DENOM_SQ: f64 = 1.0e-24;
/// Hard segment ceiling per single SVG `<path>` to prevent memory exhaustion on adversarial inputs.
const MAX_SVG_PATH_SEGMENTS: usize = 65_536;
/// Hard iteration ceiling for SVG iterative compiler stack (guards against pathological amplification).
const MAX_SVG_VISIT_BUDGET: usize = 250_000;

// ============================================================================
// Public Mathematical & Interactive API Contracts
// ============================================================================

/// Deterministic resolution status for the Invoker Commands API (`commandfor` / `command`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandForResolution {
    /// Element has no `commandfor` attribute.
    None,
    /// Valid enabled target element bound deterministically to its `NodeId`.
    Bound {
        target_id: NodeId,
        target_html_id: String,
        command: String,
    },
    /// `commandfor` references an absent `#id` — safe no-op without mutating any node.
    TargetMissing {
        target_html_id: String,
        command: String,
    },
    /// `commandfor` references a disabled target — safe no-op without mutating target.
    TargetDisabled {
        target_id: NodeId,
        target_html_id: String,
        command: String,
    },
}

/// Summary outcome of applying the 3 W5 Interactive HTML APIs (`popover`, `commandfor`, `draggable`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractiveApiOutcome {
    pub popover_open: bool,
    pub popover_top_layer_emitted: bool,
    pub commandfor: CommandForResolution,
    pub draggable_active: bool,
}

/// Pure `#![no_std]` deterministic Euclidean modulo returning a value strictly in `[0, m)`.
#[inline]
pub fn rem_euclid_f64(x: f64, m: f64) -> f64 {
    if !x.is_finite() || !m.is_finite() || m <= 0.0 {
        return 0.0;
    }
    let r = x - floor_f64(x / m) * m;
    if r < 0.0 {
        let wrapped = r + m;
        if wrapped >= m { 0.0 } else { wrapped }
    } else if r >= m {
        0.0
    } else {
        r
    }
}

/// Guarded analytical `<pattern>` coordinate folder using Euclidean modulo (`DEF-P4-02`).
///
/// Returns `None` (transparent no-op) if `tile_w <= EPS_DENOM` or `tile_h <= EPS_DENOM`
/// or any coordinate is non-finite.
pub fn fold_pattern_uv(p: Vec2, tile_w: f64, tile_h: f64) -> Option<Vec2> {
    if !p.is_finite()
        || !tile_w.is_finite()
        || !tile_h.is_finite()
        || tile_w <= EPS_DENOM
        || tile_h <= EPS_DENOM
    {
        return None;
    }
    Some(Vec2::new(
        rem_euclid_f64(p.x, tile_w),
        rem_euclid_f64(p.y, tile_h),
    ))
}

/// Evaluates a guarded analytical `<linearGradient>` color at point `p` (`DEF-P4-02`).
///
/// Guards degenerate `p0 == p1` (`||p1 - p0||^2 <= EPS_DENOM_SQ`) cleanly by evaluating `u = 0.0`
/// (returning the first stop color with zero `NaN`s).
pub fn eval_linear_gradient_color(
    p: Vec2,
    p0: Vec2,
    p1: Vec2,
    stops: &[GradientStop],
) -> OklchColor {
    if stops.is_empty() || !p.is_finite() || !p0.is_finite() || !p1.is_finite() {
        return OklchColor::new(0.0, 0.0, 0.0, 0.0);
    }
    let d = p1 - p0;
    let len_sq = d.length_sq();
    let u = if len_sq <= EPS_DENOM_SQ || !len_sq.is_finite() {
        0.0
    } else {
        ((p - p0).dot(d) / len_sq).clamp(0.0, 1.0)
    };
    sample_gradient_stops(stops, u)
}

/// Evaluates a guarded analytical `<radialGradient>` color at point `p` (`DEF-P4-02`).
///
/// Solves the exact two-circle quadratic `A u^2 + 2 B u + C = 0` where:
/// - `cd = c1 - c0`, `dr = r1 - r0`, `dp = p - c0`
/// - `A = cd.dot(cd) - dr * dr`
/// - `B = -(dp.dot(cd) + r0 * dr)`
/// - `C = dp.dot(dp) - r0 * r0`
///
/// Guards `|A| <= EPS_DENOM` (linear fallback), negative discriminant (`disc < 0` -> transparent),
/// and selects the largest real root satisfying `r0 + u * (r1 - r0) >= 0`.
pub fn eval_radial_gradient_color(
    p: Vec2,
    c0: Vec2,
    r0: f64,
    c1: Vec2,
    r1: f64,
    stops: &[GradientStop],
) -> OklchColor {
    let transparent = OklchColor::new(0.0, 0.0, 0.0, 0.0);
    if stops.is_empty()
        || !p.is_finite()
        || !c0.is_finite()
        || !c1.is_finite()
        || !r0.is_finite()
        || !r1.is_finite()
    {
        return transparent;
    }
    let r0 = r0.max(0.0);
    let r1 = r1.max(0.0);
    let cd = c1 - c0;
    let dr = r1 - r0;
    let dp = p - c0;

    // Degenerate zero-radius concentric circles: return last stop deterministically.
    if cd.length_sq() <= EPS_DENOM_SQ && abs_f64(dr) <= EPS_DENOM {
        return stops.last().map_or(transparent, |s| s.color);
    }

    let a = cd.length_sq() - dr * dr;
    let b = -(dp.dot(cd) + r0 * dr);
    let c = dp.length_sq() - r0 * r0;

    let u_opt = if abs_f64(a) <= EPS_DENOM {
        if abs_f64(b) <= EPS_DENOM {
            None
        } else {
            let u = -c / (2.0 * b);
            if u.is_finite() && r0 + u * dr >= -EPS_DENOM {
                Some(u)
            } else {
                None
            }
        }
    } else {
        let disc = b * b - a * c;
        if !disc.is_finite() || disc < 0.0 {
            None
        } else {
            let sd = sqrt_f64(disc);
            let u_hi = (-b + sd) / a;
            let u_lo = (-b - sd) / a;
            let (first, second) = if u_hi >= u_lo {
                (u_hi, u_lo)
            } else {
                (u_lo, u_hi)
            };
            if first.is_finite() && r0 + first * dr >= -EPS_DENOM {
                Some(first)
            } else if second.is_finite() && r0 + second * dr >= -EPS_DENOM {
                Some(second)
            } else {
                None
            }
        }
    };

    match u_opt {
        Some(u) => sample_gradient_stops(stops, u.clamp(0.0, 1.0)),
        None => transparent,
    }
}

fn sample_gradient_stops(stops: &[GradientStop], u: f64) -> OklchColor {
    if stops.is_empty() {
        return OklchColor::new(0.0, 0.0, 0.0, 0.0);
    }
    let u = u.clamp(0.0, 1.0);
    if stops.len() == 1 || u <= stops[0].offset {
        return stops[0].color;
    }
    let last = stops[stops.len() - 1];
    if u >= last.offset {
        return last.color;
    }
    for win in stops.windows(2) {
        let s0 = win[0];
        let s1 = win[1];
        if u >= s0.offset && u <= s1.offset {
            let span = s1.offset - s0.offset;
            let t = if span <= EPS_DENOM {
                0.0
            } else {
                ((u - s0.offset) / span).clamp(0.0, 1.0)
            };
            return OklchColor::new(
                s0.color.l + (s1.color.l - s0.color.l) * t,
                s0.color.c + (s1.color.c - s0.color.c) * t,
                s0.color.h + (s1.color.h - s0.color.h) * t,
                s0.color.a + (s1.color.a - s0.color.a) * t,
            );
        }
    }
    last.color
}

// ============================================================================
// Top-Level Workstream 5 Entry Point
// ============================================================================

/// Compiles a Workstream 5 interactive or foreign SVG/MathML element into 3D VectorUX primitives.
pub fn compile_w5(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let Some(tag) = node.html_tag() else {
        return Ok(ChildControl::Descend);
    };

    match tag {
        HtmlTag::Details => compile_details(node, ctx),
        HtmlTag::Summary => compile_summary(node, ctx, None, false),
        HtmlTag::Dialog => compile_dialog(node, ctx),
        HtmlTag::Svg => {
            compile_svg_root(node, ctx)?;
            Ok(ChildControl::SkipChildren)
        }
        HtmlTag::Math => {
            compile_math_root(node, ctx)?;
            Ok(ChildControl::SkipChildren)
        }
        _ => {
            ctx.emit_default_box_and_semantics(node, tag)?;
            let _ = apply_interactive_apis(node, ctx)?;
            Ok(ChildControl::Descend)
        }
    }
}

// ============================================================================
// Subsystem 1: <details>, <summary>, <dialog> & 3 Interactive APIs
// ============================================================================

fn compile_details(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let is_open = node.has_attr("open");
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    // Critically damped reveal spring (omega0 = 18.0, zeta = 1.0 -> monotonically non-negative!).
    let spring_params = SpringParams {
        omega0: 18.0,
        zeta: 1.0,
        eps_pos: 1.0e-4,
        eps_vel: 1.0e-4,
    };
    let spring_init = if is_open {
        SpringState::new(Vec3::new(0.0, -1.0, 0.0), Vec3::ZERO)
    } else {
        SpringState::default()
    };
    let mut spring_state = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Details),
        node.interactive_flags(),
        spring_params,
        spring_init,
        0.0,
    )?;
    spring_state.expanded = is_open;
    ctx.interactive_states.insert(node.id.0, spring_state);

    // Find first direct `<summary>` child (per WHATWG HTML disclosure semantics).
    let first_summary_id = node.children.iter().copied().find(|&cid| {
        ctx.dom
            .get(cid)
            .is_some_and(|c| c.html_tag() == Some(HtmlTag::Summary))
    });

    let summary_h = first_summary_id
        .map(|sid| ctx.layout_box(sid).height)
        .filter(|&h| h > 1.0)
        .unwrap_or_else(|| (style.font_size * style.line_height).max(24.0));

    let reveal_frac = if is_open {
        (1.0 + spring_state.spring_current.pos.y).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let half_w = (0.5 * lbox.width).max(0.0);
    let b_y_sum = (0.5 * summary_h).max(12.0);
    let b_y_open = (0.5 * lbox.height).max(b_y_sum);
    let b_y_t = (b_y_sum + (b_y_open - b_y_sum) * reveal_frac).max(b_y_sum);
    let half_z = (0.5 * lbox.depth).max(0.5);
    let corner_r = style.border_radius.max(4.0).min(half_w).min(b_y_t);
    let bevel_r = (0.25 * corner_r).min(half_z);

    if lbox.visible && half_w > 0.0 && !ctx.viewport.is_degenerate_zero() {
        let fill = if style.background.a > 0.01 {
            style.background
        } else {
            OklchColor::new(0.20, 0.015, 4.5, 0.96)
        };
        let stroke = if style.border_width > 0.0 {
            style.border_color
        } else {
            OklchColor::new(0.45, 0.03, 4.5, 1.0)
        };
        let mat = CompileCtx::solid_material(fill, stroke, style.border_width.max(1.0), bevel_r);
        let center = Vec3::new(
            lbox.x + half_w,
            lbox.top() - b_y_t,
            lbox.z + half_z + 0.015,
        );
        let _ = ctx.emit_extruded_rounded_rect(
            node.id,
            center,
            [half_w, b_y_t],
            corner_r,
            half_z,
            bevel_r,
            style.transform,
            mat,
        )?;
        let prim_idx = ctx.primitives.len().saturating_sub(1) as u32;
        let slab_aabb = ctx.primitives[prim_idx as usize].aabb;
        let layer_order = ctx.dynamic_slabs.len() as u32;
        ctx.dynamic_slabs.push(DynamicSlab {
            prim_index: prim_idx,
            aabb: slab_aabb,
            is_top_layer: false,
            layer_order,
        });
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_details(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w)",
        lbox.x,
        lbox.top() - 2.0 * b_y_t,
        lbox.z,
        2.0 * half_w,
        2.0 * b_y_t,
        2.0 * half_z
    );
    let sdf_eq = format!(
        "f_slab(p - c; [{:.2}, max({:.2}, {:.2})], r={:.2}, hz={:.2}, rb={:.2})",
        half_w, b_y_sum, b_y_t, corner_r, half_z, bevel_r
    );
    let depth_eq = format!("z = {:.3} + 1.5*dz0", lbox.z);
    let kin_eq = "y''(t) + 2*(1.0)*(18.0)*y'(t) + (18.0)^2*y(t) = 0; b_y(t) >= b_y_sum";

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Details),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: kin_eq,
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.attributes.insert(
        String::from("vux-details-open"),
        String::from(if is_open { "true" } else { "false" }),
    );
    if let Some(group_name) = node.attr("name") {
        rec.attributes
            .insert(String::from("vux-accordion-group"), String::from(group_name));
    }

    let api_outcome = apply_interactive_apis(node, ctx)?;
    attach_api_metadata(&mut rec, &api_outcome);
    ctx.emit_semantic_record(rec);

    if is_open {
        // If no authored `<summary>` exists, emit synthetic default disclosure header ("Details").
        if first_summary_id.is_none() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            emit_synthetic_details_summary(node, lbox, &style, true, ctx)?;
        }
        Ok(ChildControl::Descend)
    } else {
        // Closed `<details>`: explicitly compile ONLY the first `<summary>` (and its text),
        // then return `SkipChildren` so all non-`<summary>` body children remain strictly hidden!
        if let Some(sid) = first_summary_id {
            if let Some(sum_node) = ctx.dom.get(sid) {
                let fallback_box = LayoutBox3D {
                    x: lbox.x,
                    y: lbox.top() - summary_h,
                    z: lbox.z + 0.5,
                    width: lbox.width,
                    height: summary_h,
                    depth: lbox.depth.max(1.0),
                    content_rect: [lbox.x, lbox.top() - summary_h, lbox.width, summary_h],
                    visible: lbox.visible,
                };
                let _ = compile_summary(sum_node, ctx, Some(fallback_box), true)?;
            }
        } else if lbox.visible && !ctx.viewport.is_degenerate_zero() {
            emit_synthetic_details_summary(node, lbox, &style, false, ctx)?;
        }
        Ok(ChildControl::SkipChildren)
    }
}

fn emit_synthetic_details_summary(
    details_node: &DomNode,
    details_box: LayoutBox3D,
    style: &crate::parser::ComputedStyle3D,
    is_open: bool,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let h = (style.font_size * style.line_height).max(24.0);
    let y_bot = details_box.top() - h;
    let theta = disclosure_triangle_angle(is_open, ctx.time_sec)?;
    emit_disclosure_triangle(
        details_node.id,
        Vec3::new(
            details_box.x + 0.55 * style.font_size,
            y_bot + 0.5 * h,
            details_box.front_z() + CONTROL_Z_BIAS,
        ),
        (0.32 * style.font_size).max(3.0),
        theta,
        style.color,
        ctx,
    )?;
    let font_style = ctx.font_style_from_computed(style);
    let _ = ctx.emit_text_run(
        details_node.id,
        "Details",
        Vec3::new(
            details_box.x + 1.15 * style.font_size,
            y_bot + 0.25 * style.font_size,
            details_box.front_z() + TEXT_Z_BIAS,
        ),
        font_style,
        style.color,
    )?;
    Ok(())
}

/// Computes the critically damped (`zeta = 1.0 >= 1.0`) disclosure triangle angle in `[-pi/2, 0]`.
///
/// Closed state rests at `0.0` rad (pointing right `+X`).
/// Open state rotates smoothly from `0.0` toward `-pi/2` rad (pointing down `-Y` in `+Y UP`).
fn disclosure_triangle_angle(is_open: bool, time_sec: f64) -> Result<f64, VuxError> {
    let params = SpringParams {
        omega0: 26.0,
        zeta: 1.0,
        eps_pos: 1.0e-4,
        eps_vel: 1.0e-4,
    };
    if !is_open {
        return Ok(0.0);
    }
    let init = SpringState::new(Vec3::new(0.0, 0.0, FRAC_PI_2), Vec3::ZERO);
    let st = vux_math::spring_eval_f64(&params, &init, time_sec)?;
    Ok((-FRAC_PI_2 + st.pos.z).clamp(-FRAC_PI_2, 0.0))
}

fn emit_disclosure_triangle(
    node_id: NodeId,
    center: Vec3,
    radius: f64,
    theta_rad: f64,
    color: OklchColor,
    ctx: &mut CompileCtx<'_>,
) -> Result<u32, VuxError> {
    let r = radius.max(1.0);
    // Equilateral right-pointing triangle in local XY (+Y UP) rotated by `theta_rad` around +Z.
    let v0 = Vec2::new(-0.42 * r, 0.50 * r);
    let v1 = Vec2::new(0.55 * r, 0.0);
    let v2 = Vec2::new(-0.42 * r, -0.50 * r);
    let segs = [
        ContourSeg2D::Line { p0: v0, p1: v1 },
        ContourSeg2D::Line { p0: v1, p1: v2 },
        ContourSeg2D::Line { p0: v2, p1: v0 },
    ];
    let rot = Mat3::from_axis_angle(Vec3::Z, theta_rad)?;
    let tf = Transform3D::from_mat3_translation(&rot, center)?;
    let mat = CompileCtx::solid_material(color, color, 0.5, 0.2);
    ctx.emit_closed_contour_2d(node_id, &segs, 0.0, 0.35, false, tf, mat)
}

fn compile_summary(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    fallback_box: Option<LayoutBox3D>,
    emit_inline_text: bool,
) -> Result<ChildControl, VuxError> {
    let raw_box = ctx.layout_box(node.id);
    let lbox = if raw_box.visible && raw_box.width > 0.0 && raw_box.height > 0.0 {
        raw_box
    } else {
        fallback_box.unwrap_or(raw_box)
    };
    let style = ctx.style(node.id).clone();
    let parent_open = node
        .parent
        .and_then(|pid| ctx.dom.get(pid))
        .is_some_and(|p| p.html_tag() == Some(HtmlTag::Details) && p.has_attr("open"));

    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    // Critically damped spring (omega0 = 26.0, zeta = 1.0 >= 1.0) rotating triangle 0 -> -pi/2.
    let spring_params = SpringParams {
        omega0: 26.0,
        zeta: 1.0,
        eps_pos: 1.0e-4,
        eps_vel: 1.0e-4,
    };
    let spring_init = if parent_open {
        SpringState::new(Vec3::new(0.0, 0.0, FRAC_PI_2), Vec3::ZERO)
    } else {
        SpringState::default()
    };
    let mut spring_state = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Summary),
        node.interactive_flags(),
        spring_params,
        spring_init,
        0.0,
    )?;
    spring_state.expanded = parent_open;
    ctx.interactive_states.insert(node.id.0, spring_state);
    ctx.register_focusable(node.id);

    let theta = if parent_open {
        (-FRAC_PI_2 + spring_state.spring_current.pos.z).clamp(-FRAC_PI_2, 0.0)
    } else {
        0.0
    };

    if lbox.visible && lbox.width > 0.0 && lbox.height > 0.0 && !ctx.viewport.is_degenerate_zero() {
        let half_w = 0.5 * lbox.width;
        let half_h = 0.5 * lbox.height;
        let half_z = (0.5 * lbox.depth).max(0.4);
        let cr = style.border_radius.max(3.0).min(half_w).min(half_h);
        let br = (0.25 * cr).min(half_z);
        let fill = if style.background.a > 0.01 {
            style.background
        } else {
            OklchColor::new(0.26, 0.02, 4.5, 0.94)
        };
        let mat = CompileCtx::solid_material(fill, style.border_color, style.border_width, br);
        let _ = ctx.emit_extruded_rounded_rect(
            node.id,
            Vec3::new(lbox.x + half_w, lbox.y + half_h, lbox.z + half_z + 0.008),
            [half_w, half_h],
            cr,
            half_z,
            br,
            style.transform,
            mat,
        )?;

        let tri_r = (0.34 * style.font_size).max(3.0).min(0.42 * lbox.height);
        let tri_center = Vec3::new(
            lbox.x + (0.55 * style.font_size).min(0.45 * lbox.width),
            lbox.y + half_h,
            lbox.front_z() + CONTROL_Z_BIAS,
        );
        let _ = emit_disclosure_triangle(node.id, tri_center, tri_r, theta, style.color, ctx)?;

        if emit_inline_text {
            let sum_text = ctx.dom.collect_text_content(node.id);
            let trimmed = sum_text.trim();
            if !trimmed.is_empty() {
                let font_style = ctx.font_style_from_computed(&style);
                let tri_pad = style.font_size * 1.15;
                let origin = Vec3::new(
                    lbox.x + tri_pad,
                    lbox.y + 0.25 * style.font_size,
                    lbox.front_z() + TEXT_Z_BIAS,
                );
                let _ = ctx.emit_text_run(node.id, trimmed, origin, font_style, style.color)?;
            }
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_summary(u,v) + R_z({:.4}) * Tri_3(r={:.2})",
        theta,
        (0.34 * style.font_size).max(3.0)
    );
    let sdf_eq = "min(f_slab(p - c), f_extrude(ClosedContour2D(3 lines), p_z))";
    let depth_eq = format!("z = {:.3} + 0.8*dz0 + CONTROL_Z_BIAS", lbox.z);
    let kin_eq = "theta''(t) + 2*(1.0)*(26.0)*theta'(t) + (26.0)^2*(theta(t) - theta_target) = 0; theta in [-pi/2, 0]";

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Summary),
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
    rec.attributes
        .insert(String::from("vux-disclosure-angle-rad"), format!("{theta:.6}"));
    rec.attributes.insert(
        String::from("vux-aria-expanded"),
        String::from(if parent_open { "true" } else { "false" }),
    );
    let api_outcome = apply_interactive_apis(node, ctx)?;
    attach_api_metadata(&mut rec, &api_outcome);
    ctx.emit_semantic_record(rec);

    Ok(ChildControl::Descend)
}

fn compile_dialog(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let is_open = node.has_attr("open");
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    // Top-Layer Modal Rise spring (omega0 = 20.0, zeta = 1.0 -> critically damped, no overshoot!).
    let spring_params = SpringParams {
        omega0: 20.0,
        zeta: 1.0,
        eps_pos: 1.0e-4,
        eps_vel: 1.0e-4,
    };
    let spring_init = if is_open {
        SpringState::new(Vec3::new(0.0, 0.0, -12.0), Vec3::ZERO)
    } else {
        SpringState::default()
    };

    if !is_open {
        let mut st = ctx.emit_spring_state(
            node.id,
            VuxElementKind::Html(HtmlTag::Dialog),
            node.interactive_flags(),
            spring_params,
            spring_init,
            0.0,
        )?;
        st.expanded = false;
        ctx.interactive_states.insert(node.id.0, st);

        let mut rec = SemanticElementRecord::from_dom_node(
            node,
            VuxElementKind::Html(HtmlTag::Dialog),
            lbox,
            ElementEquations {
                boundary: "empty (closed <dialog>)",
                sdf: "infinity (inert)",
                depth: "z = empty (inert)",
                kinematics: "Top-Layer Modal Rise (omega0=20, zeta=1.0, closed)",
            },
            (prim_start, 0),
            (run_start, 0),
        );
        rec.attributes
            .insert(String::from("vux-dialog-open"), String::from("false"));
        let api_outcome = apply_interactive_apis(node, ctx)?;
        attach_api_metadata(&mut rec, &api_outcome);
        ctx.emit_semantic_record(rec);
        return Ok(ChildControl::SkipChildren);
    }

    let z_top = ctx.z_allocator.alloc_top_layer_z();
    let mut spring_state = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Dialog),
        node.interactive_flags(),
        spring_params,
        spring_init,
        z_top,
    )?;
    spring_state.expanded = true;
    ctx.interactive_states.insert(node.id.0, spring_state);
    ctx.register_focusable(node.id);

    let rise_frac = (1.0 + spring_state.spring_current.pos.z / 12.0).clamp(0.0, 1.0);
    let z_dialog = z_top + spring_state.spring_current.pos.z;
    let z_scrim = z_dialog - 1.0;
    let scrim_alpha = (0.35 + 0.25 * rise_frac).clamp(0.0, 1.0);

    let vp_w = (ctx.viewport.width as f64).max(0.0);
    let vp_h = (ctx.viewport.height as f64).max(0.0);
    let modal_w = if lbox.width > 1.0 {
        lbox.width.min(vp_w.max(lbox.width))
    } else {
        (vp_w * 0.5).clamp(180.0, 560.0).min(vp_w.max(1.0))
    };
    let modal_h = if lbox.height > 1.0 {
        lbox.height.min(vp_h.max(lbox.height))
    } else {
        (vp_h * 0.35).clamp(110.0, 380.0).min(vp_h.max(1.0))
    };
    let modal_hx = 0.5 * modal_w;
    let modal_hy = 0.5 * modal_h;
    let modal_hz = (0.5 * style.vux_depth).max(4.0);
    let modal_cr = style.border_radius.max(8.0).min(modal_hx).min(modal_hy);
    let modal_br = (0.25 * modal_cr).min(modal_hz);
    let modal_center = Vec3::new(0.5 * vp_w, 0.5 * vp_h, z_dialog);

    if lbox.visible && !ctx.viewport.is_degenerate_zero() && vp_w > 0.0 && vp_h > 0.0 {
        // 1. Translucent Top-Layer Modal Backdrop Scrim
        let scrim_mat = MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.08, 0.01, 4.5, scrim_alpha)),
            stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
            stroke_width: 0.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: false,
            zero_thickness_cull: false,
        };
        let scrim_aabb = Aabb3D {
            min: Vec3::new(0.0, 0.0, z_scrim - 0.25),
            max: Vec3::new(vp_w, vp_h, z_scrim + 0.25),
        };
        ctx.emit_top_layer_primitive(
            node.id,
            PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.5 * vp_w, 0.5 * vp_h, z_scrim),
                half_extents_xy: [0.5 * vp_w, 0.5 * vp_h],
                corner_radius: 0.0,
                half_depth_z: 0.25,
                bevel_radius: 0.0,
            },
            Transform3D::IDENTITY,
            scrim_aabb,
            scrim_mat,
        );

        // 2. Floating 3D Elevated Top-Layer Modal Card
        let card_fill = if style.background.a > 0.05 {
            style.background
        } else {
            OklchColor::new(0.22, 0.02, 4.5, 1.0)
        };
        let card_stroke = if style.border_width > 0.0 {
            style.border_color
        } else {
            OklchColor::new(0.70, 0.08, 4.2, 1.0)
        };
        let card_mat =
            CompileCtx::solid_material(card_fill, card_stroke, style.border_width.max(1.5), modal_br);
        let card_aabb = Aabb3D {
            min: Vec3::new(
                modal_center.x - modal_hx,
                modal_center.y - modal_hy,
                modal_center.z - modal_hz,
            ),
            max: Vec3::new(
                modal_center.x + modal_hx,
                modal_center.y + modal_hy,
                modal_center.z + modal_hz,
            ),
        };
        ctx.emit_top_layer_primitive(
            node.id,
            PrimitiveGeom::ExtrudedRoundedRect {
                center: modal_center,
                half_extents_xy: [modal_hx, modal_hy],
                corner_radius: modal_cr,
                half_depth_z: modal_hz,
                bevel_radius: modal_br,
            },
            style.transform,
            card_aabb,
            card_mat,
        );
    }

    // Emit explicit modal dialog ARIA node override.
    let dialog_bounds = Aabb3D {
        min: Vec3::new(
            modal_center.x - modal_hx,
            modal_center.y - modal_hy,
            modal_center.z - modal_hz,
        ),
        max: Vec3::new(
            modal_center.x + modal_hx,
            modal_center.y + modal_hy,
            modal_center.z + modal_hz,
        ),
    };
    let aria_name = node
        .attr("aria-label")
        .map(String::from)
        .unwrap_or_else(|| String::from(ctx.dom.collect_text_content(node.id).trim()));
    ctx.emit_aria_node(VuxAriaNode {
        dom_node_id: node.id,
        role: "dialog",
        name: aria_name,
        value: String::new(),
        states: AriaStates {
            focusable: true,
            expanded: Some(true),
            modal: true,
            disabled: node.has_attr("disabled"),
            ..AriaStates::default()
        },
        bounds_3d: dialog_bounds,
        tab_index: Some(0),
        live_region: None,
        is_password_masked: false,
        wcag_contrast: None,
        children: Vec::new(),
    });

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "B_dialog_top(u,v,w) = ({:.2},{:.2},{:.2}) +/- ({:.2},{:.2},{:.2}) + Scrim(z={:.2})",
        modal_center.x, modal_center.y, modal_center.z, modal_hx, modal_hy, modal_hz, z_scrim
    );
    let sdf_eq = format!(
        "min(f_slab_card(p - c; [{:.2},{:.2}], r={:.2}, hz={:.2}), f_slab_scrim(p; z={:.2}))",
        modal_hx, modal_hy, modal_cr, modal_hz, z_scrim
    );
    let depth_eq = format!("z_top = {:.2} (is_top_layer = true, scrim = {:.2})", z_dialog, z_scrim);
    let kin_eq = "z''(t) + 2*(1.0)*(20.0)*z'(t) + (20.0)^2*z(t) = 0; alpha_scrim in [0, 1]";

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Dialog),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: kin_eq,
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.bounds_3d = dialog_bounds;
    rec.z_layer = z_dialog;
    rec.attributes
        .insert(String::from("vux-dialog-open"), String::from("true"));
    rec.attributes
        .insert(String::from("vux-aria-role"), String::from("dialog"));
    rec.attributes
        .insert(String::from("vux-aria-modal"), String::from("true"));
    let api_outcome = apply_interactive_apis(node, ctx)?;
    attach_api_metadata(&mut rec, &api_outcome);
    ctx.emit_semantic_record(rec);

    Ok(ChildControl::Descend)
}

/// Resolves an element's `commandfor` / `command` Invoker Commands API target strictly deterministically.
///
/// Missing or disabled targets resolve to explicit safe no-op variants without mutating any node.
pub fn resolve_commandfor(node: &DomNode, dom: &DomTree) -> CommandForResolution {
    let Some(raw_target) = node.attr("commandfor") else {
        return CommandForResolution::None;
    };
    let target_id_str = raw_target.trim();
    let command = node
        .attr("command")
        .map(|s| String::from(s.trim()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| String::from("toggle-popover"));

    if target_id_str.is_empty() {
        return CommandForResolution::TargetMissing {
            target_html_id: String::new(),
            command,
        };
    }

    let Some(target) = dom.get_by_html_id(target_id_str) else {
        return CommandForResolution::TargetMissing {
            target_html_id: String::from(target_id_str),
            command,
        };
    };

    let target_disabled = target.has_attr("disabled")
        || target
            .attr("aria-disabled")
            .is_some_and(|v| v.eq_ignore_ascii_case("true"));
    if target_disabled {
        return CommandForResolution::TargetDisabled {
            target_id: target.id,
            target_html_id: String::from(target_id_str),
            command,
        };
    }

    CommandForResolution::Bound {
        target_id: target.id,
        target_html_id: String::from(target_id_str),
        command,
    }
}

/// Compiles Popover API (`T-API-02`: `popover`, `popovertarget`, `popovertargetaction`) on `node`.
///
/// Returns `(is_open, emitted_top_layer)`.
pub fn compile_popover_api(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(bool, bool), VuxError> {
    if !node.interactive_flags().contains(InteractiveApiFlag::POPOVER) {
        return Ok((false, false));
    }

    let mut emitted_top_layer = false;
    let mut is_open = false;

    if node.has_attr("popover") {
        is_open = node.has_attr("open")
            || node
                .attr("data-popover-open")
                .is_some_and(|v| v.eq_ignore_ascii_case("true"))
            || node
                .attr("aria-expanded")
                .is_some_and(|v| v.eq_ignore_ascii_case("true"));

        let params = SpringParams {
            omega0: 20.0,
            zeta: 1.0,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        };
        let z_top = if is_open {
            ctx.z_allocator.alloc_top_layer_z()
        } else {
            0.0
        };
        let init = if is_open {
            SpringState::new(Vec3::new(0.0, 0.0, -8.0), Vec3::ZERO)
        } else {
            SpringState::default()
        };
        let kind = node
            .html_tag()
            .map_or(VuxElementKind::Html(HtmlTag::Div), VuxElementKind::Html);
        let mut st = ctx.emit_spring_state(
            node.id,
            kind,
            node.interactive_flags(),
            params,
            init,
            z_top,
        )?;
        st.expanded = is_open;
        ctx.interactive_states.insert(node.id.0, st);

        // Emit elevated Top-Layer popover slab when open (avoid duplicating `<dialog open>`'s card).
        let already_dialog_open = node.html_tag() == Some(HtmlTag::Dialog) && node.has_attr("open");
        let lbox_pop = ctx.layout_box(node.id);
        if is_open && !already_dialog_open && lbox_pop.visible && !ctx.viewport.is_degenerate_zero() {
            let lbox = lbox_pop;
            let style = ctx.style(node.id).clone();
            let w = if lbox.width > 1.0 { lbox.width } else { 200.0 };
            let h = if lbox.height > 1.0 { lbox.height } else { 80.0 };
            let hx = 0.5 * w;
            let hy = 0.5 * h;
            let hz = (0.5 * style.vux_depth).max(3.0);
            let cr = style.border_radius.max(6.0).min(hx).min(hy);
            let br = (0.25 * cr).min(hz);
            let z_elev = z_top + st.spring_current.pos.z;
            let center = Vec3::new(lbox.x + hx, lbox.y + hy, z_elev);
            let fill = if style.background.a > 0.05 {
                style.background
            } else {
                OklchColor::new(0.24, 0.025, 4.5, 0.98)
            };
            let stroke = OklchColor::new(0.68, 0.08, 4.1, 1.0);
            let mat = CompileCtx::solid_material(fill, stroke, 1.25, br);
            let aabb = Aabb3D {
                min: Vec3::new(center.x - hx, center.y - hy, center.z - hz),
                max: Vec3::new(center.x + hx, center.y + hy, center.z + hz),
            };
            ctx.emit_top_layer_primitive(
                node.id,
                PrimitiveGeom::ExtrudedRoundedRect {
                    center,
                    half_extents_xy: [hx, hy],
                    corner_radius: cr,
                    half_depth_z: hz,
                    bevel_radius: br,
                },
                style.transform,
                aabb,
                mat,
            );
            emitted_top_layer = true;
        }
    }

    if node.has_attr("popovertarget") {
        ctx.register_focusable(node.id);
    }

    Ok((is_open, emitted_top_layer))
}

/// Compiles Invoker Commands API (`T-API-03`: `commandfor` / `command`) on `node`.
pub fn compile_commandfor_api(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<CommandForResolution, VuxError> {
    let resolution = resolve_commandfor(node, ctx.dom);
    if !matches!(resolution, CommandForResolution::None) {
        ctx.register_focusable(node.id);
    }
    Ok(resolution)
}

/// Compiles HTML Drag-and-Drop (`T-API-06`: `draggable="true"`) 3D spring lift, shadow halo,
/// Top-Layer `DynamicSlab`, and Wendland cursor vector field on `node`.
pub fn compile_draggable_api(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<bool, VuxError> {
    if !node
        .interactive_flags()
        .contains(InteractiveApiFlag::DRAGGABLE)
    {
        return Ok(false);
    }

    let lbox = ctx.layout_box(node.id);
    if !lbox.visible || node.is_closed_popover() {
        return Ok(false);
    }
    let style = ctx.style(node.id).clone();
    let z_top = ctx.z_allocator.alloc_top_layer_z();

    // Lift/drop spring (omega0 = 24.0, zeta = 0.90 on signed elevation delta_z).
    let params = SpringParams {
        omega0: 24.0,
        zeta: 0.90,
        eps_pos: 1.0e-4,
        eps_vel: 1.0e-4,
    };
    let init = SpringState::new(Vec3::new(0.0, 0.0, -14.0), Vec3::ZERO);
    let kind = node
        .html_tag()
        .map_or(VuxElementKind::Html(HtmlTag::Div), VuxElementKind::Html);
    let st = ctx.emit_spring_state(
        node.id,
        kind,
        node.interactive_flags(),
        params,
        init,
        z_top,
    )?;

    let lift_z = (14.0 + st.spring_current.pos.z).max(0.0);
    let w = if lbox.width > 1.0 { lbox.width } else { 120.0 };
    let h = if lbox.height > 1.0 { lbox.height } else { 36.0 };
    let hx = 0.5 * w;
    let hy = 0.5 * h;
    let hz = (0.5 * style.vux_depth).max(2.0);
    let cr = style.border_radius.max(5.0).min(hx).min(hy);
    let br = (0.25 * cr).min(hz);

    if !ctx.viewport.is_degenerate_zero() {
        // 1. Soft Analytical Shadow Halo below lifted element
        let halo_pad = 6.0;
        let halo_center = Vec3::new(lbox.x + hx, lbox.y + hy - 2.0, lbox.front_z() + 0.25);
        let halo_mat = MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.05, 0.01, 4.5, 0.30)),
            stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
            stroke_width: 0.0,
            bevel_radius: 0.0,
            sdf_feather: 6.0,
            clip_id: None,
            mask_id: None,
            opaque: false,
            zero_thickness_cull: false,
        };
        let _ = ctx.emit_extruded_rounded_rect(
            node.id,
            halo_center,
            [hx + halo_pad, hy + halo_pad],
            (cr + 2.0).min(hx + halo_pad).min(hy + halo_pad),
            0.25,
            0.0,
            Transform3D::IDENTITY,
            halo_mat,
        )?;

        // 2. Lifted 3D Top-Layer Drag Slab (`is_top_layer = true`)
        let lifted_center = Vec3::new(lbox.x + hx, lbox.y + hy, z_top + lift_z);
        let fill = if style.background.a > 0.05 {
            style.background
        } else {
            OklchColor::new(0.30, 0.04, 4.3, 0.95)
        };
        let stroke = OklchColor::new(0.78, 0.12, 3.8, 1.0);
        let mat = CompileCtx::solid_material(fill, stroke, 1.5, br);
        let lifted_aabb = Aabb3D {
            min: Vec3::new(
                lifted_center.x - hx,
                lifted_center.y - hy,
                lifted_center.z - hz,
            ),
            max: Vec3::new(
                lifted_center.x + hx,
                lifted_center.y + hy,
                lifted_center.z + hz,
            ),
        };
        ctx.emit_top_layer_primitive(
            node.id,
            PrimitiveGeom::ExtrudedRoundedRect {
                center: lifted_center,
                half_extents_xy: [hx, hy],
                corner_radius: cr,
                half_depth_z: hz,
                bevel_radius: br,
            },
            style.transform,
            lifted_aabb,
            mat,
        );

        // 3. Wendland C^2 Cursor Focus Vector Field
        let radius = hypot_f64(hx, hy).max(16.0);
        ctx.emit_vector_field(VectorFieldNode {
            node_id: node.id,
            center: lifted_center,
            kind: VectorFieldKind::WendlandCursor {
                support_radius: radius,
                strength: 1.0,
            },
            active_radius: radius,
        });
    }

    Ok(true)
}

/// Applies all 3 W5 interactive HTML APIs (`popover`, `commandfor`, `draggable`) to any DOM node.
pub fn apply_interactive_apis(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<InteractiveApiOutcome, VuxError> {
    let (popover_open, popover_top_layer_emitted) = compile_popover_api(node, ctx)?;
    let commandfor = compile_commandfor_api(node, ctx)?;
    let draggable_active = compile_draggable_api(node, ctx)?;

    // If a non-W5 node invoked this helper directly, also attach/update its SemanticElementRecord.
    if !matches!(
        node.html_tag(),
        Some(HtmlTag::Details | HtmlTag::Summary | HtmlTag::Dialog | HtmlTag::Svg | HtmlTag::Math)
    ) {
        let outcome = InteractiveApiOutcome {
            popover_open,
            popover_top_layer_emitted,
            commandfor: commandfor.clone(),
            draggable_active,
        };
        if let Some(existing) = ctx.semantic_nodes.iter_mut().rev().find(|r| r.node_id == node.id) {
            attach_api_metadata(existing, &outcome);
        } else if let Some(tag) = node.html_tag() {
            let lbox = ctx.layout_box(node.id);
            let mut rec = SemanticElementRecord::from_dom_node(
                node,
                VuxElementKind::Html(tag),
                lbox,
                ElementEquations {
                    boundary: "InteractiveApiOverlay(B)",
                    sdf: "f_slab_top_layer(p)",
                    depth: "z_top (DynamicSlab)",
                    kinematics: "SpringDamper(omega0 in [20,24], zeta in [0.9,1.0])",
                },
                (0, 0),
                (0, 0),
            );
            attach_api_metadata(&mut rec, &outcome);
            ctx.emit_semantic_record(rec);
        }
    }

    Ok(InteractiveApiOutcome {
        popover_open,
        popover_top_layer_emitted,
        commandfor,
        draggable_active,
    })
}

fn attach_api_metadata(rec: &mut SemanticElementRecord, outcome: &InteractiveApiOutcome) {
    if rec.flags.contains(InteractiveApiFlag::POPOVER) {
        let mode = rec
            .attributes
            .get("popover")
            .map(|v| {
                let t = v.trim();
                if t.is_empty() { "auto" } else { t }
            })
            .unwrap_or("auto");
        rec.attributes
            .insert(String::from("vux-popover-mode"), String::from(mode));
        rec.attributes.insert(
            String::from("vux-popover-open"),
            String::from(if outcome.popover_open { "true" } else { "false" }),
        );
    }
    match &outcome.commandfor {
        CommandForResolution::None => {}
        CommandForResolution::Bound {
            target_id,
            target_html_id,
            command,
        } => {
            rec.attributes
                .insert(String::from("vux-commandfor-status"), String::from("bound"));
            rec.attributes
                .insert(String::from("vux-commandfor-target-node"), format!("{}", target_id.0));
            rec.attributes
                .insert(String::from("vux-commandfor-target-id"), target_html_id.clone());
            rec.attributes
                .insert(String::from("vux-commandfor-command"), command.clone());
        }
        CommandForResolution::TargetMissing {
            target_html_id,
            command,
        } => {
            rec.attributes.insert(
                String::from("vux-commandfor-status"),
                String::from("noop-missing-target"),
            );
            rec.attributes
                .insert(String::from("vux-commandfor-target-id"), target_html_id.clone());
            rec.attributes
                .insert(String::from("vux-commandfor-command"), command.clone());
        }
        CommandForResolution::TargetDisabled {
            target_id,
            target_html_id,
            command,
        } => {
            rec.attributes.insert(
                String::from("vux-commandfor-status"),
                String::from("noop-disabled-target"),
            );
            rec.attributes
                .insert(String::from("vux-commandfor-target-node"), format!("{}", target_id.0));
            rec.attributes
                .insert(String::from("vux-commandfor-target-id"), target_html_id.clone());
            rec.attributes
                .insert(String::from("vux-commandfor-command"), command.clone());
        }
    }
    if outcome.draggable_active {
        rec.attributes
            .insert(String::from("vux-draggable-active"), String::from("true"));
    }
}

// ============================================================================
// Subsystem 2: Complete SVG 2.0 Core Analytical Engine (ALL 26 SvgCoreTag)
// ============================================================================

/// 2D affine matrix `[a c e; b d f; 0 0 1]` mapping `(x, y) -> (a*x + c*y + e, b*x + d*y + f)`.
/// Maximum finite SVG world coordinate ceiling (`1e100^3 = 1e300 < f64::MAX`), preventing
/// overflow in `viewBox` scaling, contour spans, and Render BSP SAH area (`DEF-RT-2A-09`).
const MAX_SVG_COORD: f64 = 1.0e100;

#[inline]
fn clamp_svg_coord(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(-MAX_SVG_COORD, MAX_SVG_COORD)
    } else if v.is_nan() {
        0.0
    } else if v.is_sign_negative() {
        -MAX_SVG_COORD
    } else {
        MAX_SVG_COORD
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Affine2D {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine2D {
    const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    #[inline]
    fn mul(self, rhs: Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            e: self.a * rhs.e + self.c * rhs.f + self.e,
            f: self.b * rhs.e + self.d * rhs.f + self.f,
        }
    }

    #[inline]
    fn translate(tx: f64, ty: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: tx,
            f: ty,
        }
    }

    #[inline]
    fn scale(sx: f64, sy: f64) -> Self {
        Self {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            e: 0.0,
            f: 0.0,
        }
    }

    #[inline]
    fn rotate_rad(rad: f64) -> Self {
        let (s, c) = sincos_f64(rad);
        Self {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.0,
            f: 0.0,
        }
    }

    #[inline]
    fn transform_point(self, p: Vec2) -> Vec2 {
        let px = clamp_svg_coord(p.x);
        let py = clamp_svg_coord(p.y);
        let tx = self.a * px + self.c * py + self.e;
        let ty = self.b * px + self.d * py + self.f;
        Vec2::new(clamp_svg_coord(tx), clamp_svg_coord(ty))
    }

    #[inline]
    fn transform_vec(self, v: Vec2) -> Vec2 {
        let vx = clamp_svg_coord(v.x);
        let vy = clamp_svg_coord(v.y);
        let tx = self.a * vx + self.c * vy;
        let ty = self.b * vx + self.d * vy;
        Vec2::new(clamp_svg_coord(tx), clamp_svg_coord(ty))
    }

    #[inline]
    fn approx_scale(self) -> f64 {
        let sx = hypot_f64(self.a, self.b);
        let sy = hypot_f64(self.c, self.d);
        let s = 0.5 * (sx + sy);
        if s.is_finite() && s > EPS_DENOM { s } else { 1.0 }
    }

    #[inline]
    fn is_finite(self) -> bool {
        self.a.is_finite()
            && self.b.is_finite()
            && self.c.is_finite()
            && self.d.is_finite()
            && self.e.is_finite()
            && self.f.is_finite()
    }
}

/// Analytical segment emitted by the SVG 2.0 path `d="..."` parser.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SvgPathSegment {
    Line {
        p0: Vec2,
        p1: Vec2,
    },
    Quad {
        p0: Vec2,
        p1: Vec2,
        p2: Vec2,
    },
    Cubic {
        p0: Vec2,
        p1: Vec2,
        p2: Vec2,
        p3: Vec2,
    },
    /// Exact rational quadratic elliptical arc span (`|sweep| <= pi/2`, `w1 = cos(sweep/2) > 0`).
    RationalArc {
        p0: Vec2,
        p1: Vec2,
        p2: Vec2,
        w1: f64,
        /// Equivalent cubic control points `(c1, c2)` for `ClosedContour2D` fill contours.
        cubic_c1: Vec2,
        cubic_c2: Vec2,
    },
}

/// Parses an SVG 2.0 path `d="..."` string (`M/m, L/l, H/h, V/v, Q/q, T/t, C/c, S/s, A/a, Z/z`)
/// into exact analytical `SvgPathSegment`s and subpath closure flags.
///
/// Zero panics and zero `NaN`s on arbitrary malformed or adversarial input strings.
pub fn parse_svg_path_d(d: &str) -> (Vec<SvgPathSegment>, bool) {
    let mut segs: Vec<SvgPathSegment> = Vec::new();
    let mut closed = false;
    let mut lex = SvgPathLexer::new(d);

    let mut cx = 0.0f64;
    let mut cy = 0.0f64;
    let mut sx = 0.0f64;
    let mut sy = 0.0f64;
    let mut last_cmd: u8 = 0;
    let mut last_cubic_ctrl: Option<Vec2> = None;
    let mut last_quad_ctrl: Option<Vec2> = None;
    let mut active_cmd: u8 = 0;

    while segs.len() < MAX_SVG_PATH_SEGMENTS {
        lex.skip_ws_comma();
        let Some(b) = lex.peek() else {
            break;
        };
        if b.is_ascii_alphabetic() {
            active_cmd = b;
            lex.pos += 1;
        } else if active_cmd == 0 {
            // Malformed leading non-command token: skip byte safely.
            lex.pos += 1;
            continue;
        }

        let cmd = active_cmd;
        match cmd {
            b'M' | b'm' => {
                let Some(x) = lex.read_number() else { break };
                let Some(y) = lex.read_number() else { break };
                let (nx, ny) = if cmd == b'm' {
                    (cx + x, cy + y)
                } else {
                    (x, y)
                };
                // DEF-RT-2A-09: Enforce finite cursor update on relative `m` to block `+Inf` injection.
                if nx.is_finite() && ny.is_finite() {
                    cx = nx;
                    cy = ny;
                    sx = cx;
                    sy = cy;
                }
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
                last_cmd = cmd;
                // Per SVG 2.0 §9.3.3, subsequent coordinate pairs after M/m are implicit L/l!
                active_cmd = if cmd == b'm' { b'l' } else { b'L' };
            }
            b'L' | b'l' => {
                let Some(x) = lex.read_number() else { break };
                let Some(y) = lex.read_number() else { break };
                let nx = if cmd == b'l' { cx + x } else { x };
                let ny = if cmd == b'l' { cy + y } else { y };
                if nx.is_finite() && ny.is_finite() {
                    segs.push(SvgPathSegment::Line {
                        p0: Vec2::new(cx, cy),
                        p1: Vec2::new(nx, ny),
                    });
                    cx = nx;
                    cy = ny;
                }
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
                last_cmd = cmd;
            }
            b'H' | b'h' => {
                let Some(x) = lex.read_number() else { break };
                let nx = if cmd == b'h' { cx + x } else { x };
                if nx.is_finite() {
                    segs.push(SvgPathSegment::Line {
                        p0: Vec2::new(cx, cy),
                        p1: Vec2::new(nx, cy),
                    });
                    cx = nx;
                }
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
                last_cmd = cmd;
            }
            b'V' | b'v' => {
                let Some(y) = lex.read_number() else { break };
                let ny = if cmd == b'v' { cy + y } else { y };
                if ny.is_finite() {
                    segs.push(SvgPathSegment::Line {
                        p0: Vec2::new(cx, cy),
                        p1: Vec2::new(cx, ny),
                    });
                    cy = ny;
                }
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
                last_cmd = cmd;
            }
            b'C' | b'c' => {
                let Some(x1) = lex.read_number() else { break };
                let Some(y1) = lex.read_number() else { break };
                let Some(x2) = lex.read_number() else { break };
                let Some(y2) = lex.read_number() else { break };
                let Some(x) = lex.read_number() else { break };
                let Some(y) = lex.read_number() else { break };
                let (p1, p2, p3) = if cmd == b'c' {
                    (
                        Vec2::new(cx + x1, cy + y1),
                        Vec2::new(cx + x2, cy + y2),
                        Vec2::new(cx + x, cy + y),
                    )
                } else {
                    (Vec2::new(x1, y1), Vec2::new(x2, y2), Vec2::new(x, y))
                };
                if p1.is_finite() && p2.is_finite() && p3.is_finite() {
                    segs.push(SvgPathSegment::Cubic {
                        p0: Vec2::new(cx, cy),
                        p1,
                        p2,
                        p3,
                    });
                    cx = p3.x;
                    cy = p3.y;
                    last_cubic_ctrl = Some(p2);
                }
                last_quad_ctrl = None;
                last_cmd = cmd;
            }
            b'S' | b's' => {
                let Some(x2) = lex.read_number() else { break };
                let Some(y2) = lex.read_number() else { break };
                let Some(x) = lex.read_number() else { break };
                let Some(y) = lex.read_number() else { break };
                let p0 = Vec2::new(cx, cy);
                let p1 = if matches!(last_cmd, b'C' | b'c' | b'S' | b's') {
                    last_cubic_ctrl.map_or(p0, |prev| Vec2::new(2.0 * cx - prev.x, 2.0 * cy - prev.y))
                } else {
                    p0
                };
                let (p2, p3) = if cmd == b's' {
                    (Vec2::new(cx + x2, cy + y2), Vec2::new(cx + x, cy + y))
                } else {
                    (Vec2::new(x2, y2), Vec2::new(x, y))
                };
                if p1.is_finite() && p2.is_finite() && p3.is_finite() {
                    segs.push(SvgPathSegment::Cubic { p0, p1, p2, p3 });
                    cx = p3.x;
                    cy = p3.y;
                    last_cubic_ctrl = Some(p2);
                }
                last_quad_ctrl = None;
                last_cmd = cmd;
            }
            b'Q' | b'q' => {
                let Some(x1) = lex.read_number() else { break };
                let Some(y1) = lex.read_number() else { break };
                let Some(x) = lex.read_number() else { break };
                let Some(y) = lex.read_number() else { break };
                let (p1, p2) = if cmd == b'q' {
                    (Vec2::new(cx + x1, cy + y1), Vec2::new(cx + x, cy + y))
                } else {
                    (Vec2::new(x1, y1), Vec2::new(x, y))
                };
                if p1.is_finite() && p2.is_finite() {
                    segs.push(SvgPathSegment::Quad {
                        p0: Vec2::new(cx, cy),
                        p1,
                        p2,
                    });
                    cx = p2.x;
                    cy = p2.y;
                    last_quad_ctrl = Some(p1);
                }
                last_cubic_ctrl = None;
                last_cmd = cmd;
            }
            b'T' | b't' => {
                let Some(x) = lex.read_number() else { break };
                let Some(y) = lex.read_number() else { break };
                let p0 = Vec2::new(cx, cy);
                let p1 = if matches!(last_cmd, b'Q' | b'q' | b'T' | b't') {
                    last_quad_ctrl.map_or(p0, |prev| Vec2::new(2.0 * cx - prev.x, 2.0 * cy - prev.y))
                } else {
                    p0
                };
                let p2 = if cmd == b't' {
                    Vec2::new(cx + x, cy + y)
                } else {
                    Vec2::new(x, y)
                };
                if p1.is_finite() && p2.is_finite() {
                    segs.push(SvgPathSegment::Quad { p0, p1, p2 });
                    cx = p2.x;
                    cy = p2.y;
                    last_quad_ctrl = Some(p1);
                }
                last_cubic_ctrl = None;
                last_cmd = cmd;
            }
            b'A' | b'a' => {
                let Some(rx) = lex.read_number() else { break };
                let Some(ry) = lex.read_number() else { break };
                let Some(rot_deg) = lex.read_number() else { break };
                let Some(large_arc) = lex.read_flag() else { break };
                let Some(sweep) = lex.read_flag() else { break };
                let Some(x) = lex.read_number() else { break };
                let Some(y) = lex.read_number() else { break };
                let nx = if cmd == b'a' { cx + x } else { x };
                let ny = if cmd == b'a' { cy + y } else { y };
                if nx.is_finite() && ny.is_finite() {
                    append_svg_elliptical_arc(
                        Vec2::new(cx, cy),
                        Vec2::new(nx, ny),
                        rx,
                        ry,
                        rot_deg,
                        large_arc,
                        sweep,
                        &mut segs,
                    );
                    cx = nx;
                    cy = ny;
                }
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
                last_cmd = cmd;
            }
            b'Z' | b'z' => {
                closed = true;
                if abs_f64(cx - sx) > EPS_DENOM || abs_f64(cy - sy) > EPS_DENOM {
                    segs.push(SvgPathSegment::Line {
                        p0: Vec2::new(cx, cy),
                        p1: Vec2::new(sx, sy),
                    });
                }
                cx = sx;
                cy = sy;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
                last_cmd = cmd;
                active_cmd = 0;
            }
            _ => {
                active_cmd = 0;
            }
        }
    }

    (segs, closed)
}

/// Exact W3C SVG 2.0 F.6.5/F.6.6 endpoint-to-center elliptical arc conversion into
/// rational quadratic conic arcs (`|sweep| <= pi/2`, exact `w1 = cos(sweep/2) > 0`).
#[allow(clippy::too_many_arguments)]
fn append_svg_elliptical_arc(
    p0: Vec2,
    p1: Vec2,
    rx_in: f64,
    ry_in: f64,
    x_rot_deg: f64,
    large_arc: bool,
    sweep: bool,
    out: &mut Vec<SvgPathSegment>,
) {
    if !p0.is_finite() || !p1.is_finite() {
        return;
    }
    let dx2 = 0.5 * p0.x - 0.5 * p1.x;
    let dy2 = 0.5 * p0.y - 0.5 * p1.y;
    if dx2 * dx2 + dy2 * dy2 <= 0.25 * EPS_DENOM_SQ {
        return;
    }
    let mut rx = abs_f64(rx_in);
    let mut ry = abs_f64(ry_in);
    if rx <= EPS_DENOM || ry <= EPS_DENOM || !rx.is_finite() || !ry.is_finite() {
        out.push(SvgPathSegment::Line { p0, p1 });
        return;
    }

    let phi = x_rot_deg * (PI / 180.0);
    let (sin_phi, cos_phi) = sincos_f64(phi);
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if !lambda.is_finite() {
        out.push(SvgPathSegment::Line { p0, p1 });
        return;
    }
    if lambda > 1.0 {
        let s = sqrt_f64(lambda);
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let denom = rx2 * y1p2 + ry2 * x1p2;
    if !rx2.is_finite() || !ry2.is_finite() || !denom.is_finite() {
        out.push(SvgPathSegment::Line { p0, p1 });
        return;
    }
    let num = (rx2 * ry2 - denom).max(0.0);
    let coef_mag = if denom <= EPS_DENOM_SQ {
        0.0
    } else {
        sqrt_f64(num / denom)
    };
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * coef_mag;

    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);
    let cx = cos_phi * cxp - sin_phi * cyp + (0.5 * p0.x + 0.5 * p1.x);
    let cy = sin_phi * cxp + cos_phi * cyp + (0.5 * p0.y + 0.5 * p1.y);

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    if !cx.is_finite()
        || !cy.is_finite()
        || !ux.is_finite()
        || !uy.is_finite()
        || !vx.is_finite()
        || !vy.is_finite()
    {
        out.push(SvgPathSegment::Line { p0, p1 });
        return;
    }

    let theta1 = svg_vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = svg_vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let n_spans = (ceil_f64(abs_f64(dtheta) / FRAC_PI_2) as usize).clamp(1, 8);
    let delta = dtheta / (n_spans as f64);
    let half_delta = 0.5 * delta;
    let w1 = cos_f64(half_delta).max(1.0e-6);
    let kappa = (4.0 / 3.0) * tan_f64(0.25 * delta);

    let map_unit = |qx: f64, qy: f64| -> Vec2 {
        let ex = rx * qx;
        let ey = ry * qy;
        Vec2::new(
            cos_phi * ex - sin_phi * ey + cx,
            sin_phi * ex + cos_phi * ey + cy,
        )
    };

    for i in 0..n_spans {
        if out.len() >= MAX_SVG_PATH_SEGMENTS {
            break;
        }
        let a1 = theta1 + (i as f64) * delta;
        let a2 = a1 + delta;
        let am = a1 + half_delta;
        let (s1, c1) = sincos_f64(a1);
        let (s2, c2) = sincos_f64(a2);
        let (sm, cm) = sincos_f64(am);

        let sp0 = map_unit(c1, s1);
        let sp2 = map_unit(c2, s2);
        // Exact tangent intersection control point for rational quadratic arc on unit circle.
        let sp1 = map_unit(cm / w1, sm / w1);
        // Equivalent cubic Hermite control points for ClosedContour2D fills.
        let cc1 = map_unit(c1 - kappa * s1, s1 + kappa * c1);
        let cc2 = map_unit(c2 + kappa * s2, s2 - kappa * c2);

        if sp0.is_finite()
            && sp1.is_finite()
            && sp2.is_finite()
            && cc1.is_finite()
            && cc2.is_finite()
        {
            out.push(SvgPathSegment::RationalArc {
                p0: sp0,
                p1: sp1,
                p2: sp2,
                w1,
                cubic_c1: cc1,
                cubic_c2: cc2,
            });
        }
    }
}

fn svg_vec_angle(ux: f64, uy: f64, vx: f64, vy: f64) -> f64 {
    let dot = ux * vx + uy * vy;
    let len = hypot_f64(ux, uy) * hypot_f64(vx, vy);
    if len <= EPS_DENOM_SQ {
        return 0.0;
    }
    let ratio = (dot / len).clamp(-1.0, 1.0);
    let ang = acos_f64(ratio);
    if ux * vy - uy * vx < 0.0 { -ang } else { ang }
}

struct SvgPathLexer<'a> {
    s: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> SvgPathLexer<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            s,
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws_comma(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() || b == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn read_flag(&mut self) -> Option<bool> {
        self.skip_ws_comma();
        let b = self.peek()?;
        if b == b'0' {
            self.pos += 1;
            Some(false)
        } else if b == b'1' {
            self.pos += 1;
            Some(true)
        } else {
            None
        }
    }

    fn read_number(&mut self) -> Option<f64> {
        self.skip_ws_comma();
        let start = self.pos;
        if let Some(b'+' | b'-') = self.peek() {
            self.pos += 1;
        }
        let mut saw_digit = false;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                saw_digit = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    saw_digit = true;
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
        if !saw_digit {
            self.pos = start;
            return None;
        }
        let exp_save = self.pos;
        if let Some(b'e' | b'E') = self.peek() {
            self.pos += 1;
            if let Some(b'+' | b'-') = self.peek() {
                self.pos += 1;
            }
            let mut exp_digits = false;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    exp_digits = true;
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if !exp_digits {
                self.pos = exp_save;
            }
        }
        parse_finite_f64(&self.s[start..self.pos])
    }
}

fn parse_svg_number_list(s: &str) -> Vec<f64> {
    let mut lex = SvgPathLexer::new(s);
    let mut out = Vec::new();
    while out.len() < MAX_SVG_PATH_SEGMENTS {
        lex.skip_ws_comma();
        if lex.peek().is_none() {
            break;
        }
        if let Some(n) = lex.read_number() {
            out.push(n);
        } else {
            lex.pos += 1;
        }
    }
    out
}

fn parse_svg_transform(attr: &str) -> Affine2D {
    let mut acc = Affine2D::IDENTITY;
    let mut rest = attr.trim();
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim();
        let after = &rest[open + 1..];
        let Some(close) = after.find(')') else {
            break;
        };
        let nums = parse_svg_number_list(&after[..close]);
        let local = if name.eq_ignore_ascii_case("translate") && !nums.is_empty() {
            let tx = nums[0];
            let ty = nums.get(1).copied().unwrap_or(0.0);
            Affine2D::translate(tx, ty)
        } else if name.eq_ignore_ascii_case("scale") && !nums.is_empty() {
            let sx = nums[0];
            let sy = nums.get(1).copied().unwrap_or(sx);
            Affine2D::scale(sx, sy)
        } else if name.eq_ignore_ascii_case("rotate") && !nums.is_empty() {
            let rad = nums[0] * (PI / 180.0);
            if nums.len() >= 3 {
                let cx = nums[1];
                let cy = nums[2];
                Affine2D::translate(cx, cy)
                    .mul(Affine2D::rotate_rad(rad))
                    .mul(Affine2D::translate(-cx, -cy))
            } else {
                Affine2D::rotate_rad(rad)
            }
        } else if name.eq_ignore_ascii_case("skewx") && !nums.is_empty() {
            let t = tan_f64(nums[0] * (PI / 180.0));
            if t.is_finite() {
                Affine2D {
                    c: t,
                    ..Affine2D::IDENTITY
                }
            } else {
                Affine2D::IDENTITY
            }
        } else if name.eq_ignore_ascii_case("skewy") && !nums.is_empty() {
            let t = tan_f64(nums[0] * (PI / 180.0));
            if t.is_finite() {
                Affine2D {
                    b: t,
                    ..Affine2D::IDENTITY
                }
            } else {
                Affine2D::IDENTITY
            }
        } else if name.eq_ignore_ascii_case("matrix") && nums.len() >= 6 {
            Affine2D {
                a: nums[0],
                b: nums[1],
                c: nums[2],
                d: nums[3],
                e: nums[4],
                f: nums[5],
            }
        } else {
            Affine2D::IDENTITY
        };
        if local.is_finite() {
            acc = acc.mul(local);
        }
        rest = &after[close + 1..];
    }
    if acc.is_finite() { acc } else { Affine2D::IDENTITY }
}

fn parse_svg_viewbox_transform(
    viewbox_attr: Option<&str>,
    preserve_attr: Option<&str>,
    target_x: f64,
    target_top_y: f64,
    target_w: f64,
    target_h: f64,
    flip_y: bool,
) -> (Affine2D, [f64; 4]) {
    let tw = target_w.max(1.0);
    let th = target_h.max(1.0);
    let vb = viewbox_attr
        .map(parse_svg_number_list)
        .filter(|v| v.len() >= 4 && v[2] > EPS_DENOM && v[3] > EPS_DENOM)
        .map(|v| [v[0], v[1], v[2], v[3]])
        .unwrap_or([0.0, 0.0, tw, th]);

    let [vx, vy, vw, vh] = vb;
    let par = preserve_attr.unwrap_or("xMidYMid meet").trim();
    let (sx, sy, ox, oy) = if par.eq_ignore_ascii_case("none") {
        (tw / vw, th / vh, 0.0, 0.0)
    } else {
        let is_slice = par
            .split_ascii_whitespace()
            .any(|t| t.eq_ignore_ascii_case("slice"));
        let s = if is_slice {
            (tw / vw).max(th / vh)
        } else {
            (tw / vw).min(th / vh)
        };
        let extra_x = tw - vw * s;
        let extra_y = th - vh * s;
        let align_tok = par.split_ascii_whitespace().next().unwrap_or("xMidYMid");
        let ax = if align_tok.starts_with("xMin") || align_tok.starts_with("xmin") {
            0.0
        } else if align_tok.starts_with("xMax") || align_tok.starts_with("xmax") {
            extra_x
        } else {
            0.5 * extra_x
        };
        let ay = if align_tok.ends_with("YMin") || align_tok.ends_with("ymin") {
            0.0
        } else if align_tok.ends_with("YMax") || align_tok.ends_with("ymax") {
            extra_y
        } else {
            0.5 * extra_y
        };
        (s, s, ax, ay)
    };

    let xf = if flip_y {
        Affine2D {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: -sy,
            e: target_x + ox - vx * sx,
            f: target_top_y - oy + vy * sy,
        }
    } else {
        Affine2D {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            e: target_x + ox - vx * sx,
            f: target_top_y + oy - vy * sy,
        }
    };
    (xf, vb)
}

#[derive(Debug, Clone, Copy)]
struct SvgDropShadow {
    dx: f64,
    dy: f64,
    feather: f64,
    color: OklchColor,
}

#[derive(Debug, Clone, Copy)]
struct SvgFilterDef {
    feather: f64,
    drop_dx: f64,
    drop_dy: f64,
    drop_color: OklchColor,
    has_drop_shadow: bool,
    has_analytical_fallback: bool,
}

#[derive(Debug, Clone, Copy)]
struct SvgInheritedStyle {
    fill: PaintStyle,
    fill_none: bool,
    stroke: PaintStyle,
    stroke_none: bool,
    stroke_width: f64,
    opacity: f64,
    fill_rule_evenodd: bool,
    clip_id: Option<u32>,
    mask_id: Option<u32>,
    sdf_feather: f64,
    drop_shadow: Option<SvgDropShadow>,
    font_size: f64,
    text_anchor: SvgTextAnchor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SvgTextAnchor {
    Start,
    Middle,
    End,
}

impl Default for SvgInheritedStyle {
    fn default() -> Self {
        Self {
            fill: PaintStyle::Solid(OklchColor::new(0.85, 0.03, 4.4, 1.0)),
            fill_none: false,
            stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
            stroke_none: true,
            stroke_width: 1.0,
            opacity: 1.0,
            fill_rule_evenodd: false,
            clip_id: None,
            mask_id: None,
            sdf_feather: 0.0,
            drop_shadow: None,
            font_size: 16.0,
            text_anchor: SvgTextAnchor::Start,
        }
    }
}

struct SvgDefsRegistry {
    id_nodes: BTreeMap<String, NodeId>,
    paints: BTreeMap<String, PaintStyle>,
    clips: BTreeMap<String, u32>,
    masks: BTreeMap<String, u32>,
    filters: BTreeMap<String, SvgFilterDef>,
    views: BTreeMap<String, [f64; 4]>,
    scoped_rules: Vec<CssRule>,
    title_text: Option<String>,
    desc_text: Option<String>,
}

impl SvgDefsRegistry {
    fn new() -> Self {
        Self {
            id_nodes: BTreeMap::new(),
            paints: BTreeMap::new(),
            clips: BTreeMap::new(),
            masks: BTreeMap::new(),
            filters: BTreeMap::new(),
            views: BTreeMap::new(),
            scoped_rules: Vec::new(),
            title_text: None,
            desc_text: None,
        }
    }
}

struct SvgWalkFrame {
    node_id: NodeId,
    xf: Affine2D,
    style: SvgInheritedStyle,
    use_depth: u8,
    ancestors: Vec<NodeId>,
    z_layer: f64,
    from_use: bool,
    use_size: (Option<f64>, Option<f64>),
}

fn compile_svg_root(svg_node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(svg_node.id);
    let css_style = ctx.style(svg_node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let w = if lbox.width > 0.0 { lbox.width } else { 300.0 };
    let h = if lbox.height > 0.0 { lbox.height } else { 150.0 };
    let z_base = lbox.front_z() + 0.015;

    let (root_xf, vb) = parse_svg_viewbox_transform(
        svg_node.attr("viewbox"),
        svg_node.attr("preserveaspectratio"),
        lbox.x,
        lbox.top(),
        w,
        h,
        true,
    );

    // Pass 1: Strictly iterative pre-scan registering IDs, gradients, patterns, clips, masks,
    // views, titles, descs, scoped styles, and unsupported pixel filters.
    let mut defs = SvgDefsRegistry::new();
    svg_prescan_defs(svg_node.id, root_xf, z_base, &mut defs, ctx)?;

    // Optional viewport frame slab if `<svg>` has background/border
    if lbox.visible
        && lbox.width > 0.0
        && lbox.height > 0.0
        && !ctx.viewport.is_degenerate_zero()
        && (css_style.background.a > 0.01 || css_style.border_width > 0.0)
    {
        let mat = CompileCtx::solid_material(
            css_style.background,
            css_style.border_color,
            css_style.border_width,
            0.0,
        );
        let _ = ctx.emit_extruded_rounded_rect(
            svg_node.id,
            lbox.center(),
            [0.5 * lbox.width, 0.5 * lbox.height],
            css_style.border_radius,
            0.5 * lbox.depth,
            0.0,
            css_style.transform,
            mat,
        )?;
    }

    let mut root_style = SvgInheritedStyle {
        font_size: css_style.font_size.max(8.0),
        ..SvgInheritedStyle::default()
    };
    apply_svg_presentation(svg_node, &defs, &mut root_style, ctx);

    // Pass 2: Strictly iterative pre-order compilation stack (zero recursion!).
    let mut stack: Vec<SvgWalkFrame> = Vec::with_capacity(64);
    for &cid in svg_node.children.iter().rev() {
        stack.push(SvgWalkFrame {
            node_id: cid,
            xf: root_xf,
            style: root_style,
            use_depth: 0,
            ancestors: vec![svg_node.id],
            z_layer: z_base + 0.002,
            from_use: false,
            use_size: (None, None),
        });
    }

    let mut visits = 0usize;
    let mut z_seq = 0u32;

    while let Some(frame) = stack.pop() {
        visits += 1;
        if visits > MAX_SVG_VISIT_BUDGET {
            ctx.emit_diagnostic(
                VuxWarningCode::DepthCapExceeded,
                frame.node_id,
                visits as f64,
                MAX_SVG_VISIT_BUDGET as f64,
            );
            break;
        }

        let Some(node) = ctx.dom.get(frame.node_id) else {
            continue;
        };

        z_seq = z_seq.saturating_add(1);
        let cur_z = frame.z_layer + (z_seq as f64) * 1.0e-4;

        match &node.kind {
            DomNodeKind::SvgElement { tag, .. } => {
                let mut local_style = frame.style;
                apply_svg_presentation(node, &defs, &mut local_style, ctx);
                let local_xf = node
                    .attr("transform")
                    .map(parse_svg_transform)
                    .map_or(frame.xf, |t| frame.xf.mul(t));

                match *tag {
                    SvgCoreTag::Defs
                    | SvgCoreTag::LinearGradient
                    | SvgCoreTag::RadialGradient
                    | SvgCoreTag::Stop
                    | SvgCoreTag::ClipPath
                    | SvgCoreTag::Mask
                    | SvgCoreTag::Pattern
                    | SvgCoreTag::Title
                    | SvgCoreTag::Desc
                    | SvgCoreTag::View
                    | SvgCoreTag::Style => {
                        // Already registered & semantic-recorded in Pass 1; inert during visual pass.
                    }
                    SvgCoreTag::Symbol => {
                        if frame.from_use {
                            let sym_w = frame
                                .use_size
                                .0
                                .or_else(|| parse_svg_attr_f64(node, "width"))
                                .unwrap_or(w);
                            let sym_h = frame
                                .use_size
                                .1
                                .or_else(|| parse_svg_attr_f64(node, "height"))
                                .unwrap_or(h);
                            let (sym_xf, _) = parse_svg_viewbox_transform(
                                node.attr("viewbox"),
                                node.attr("preserveaspectratio"),
                                0.0,
                                0.0,
                                sym_w,
                                sym_h,
                                false,
                            );
                            let child_xf = local_xf.mul(sym_xf);
                            emit_svg_semantic(
                                node,
                                SvgCoreTag::Symbol,
                                lbox.aabb(),
                                cur_z,
                                "Symbol(viewBox instanced via <use>)",
                                "min_i f_symbol_child_i(T_sym^-1 p)",
                                (0, 0),
                                (0, 0),
                                ctx,
                            );
                            let mut next_anc = frame.ancestors.clone();
                            next_anc.push(node.id);
                            for &cid in node.children.iter().rev() {
                                stack.push(SvgWalkFrame {
                                    node_id: cid,
                                    xf: child_xf,
                                    style: local_style,
                                    use_depth: frame.use_depth,
                                    ancestors: next_anc.clone(),
                                    z_layer: cur_z,
                                    from_use: false,
            use_size: (None, None),
                                });
                            }
                        } else {
                            emit_svg_semantic(
                                node,
                                SvgCoreTag::Symbol,
                                lbox.aabb(),
                                cur_z,
                                "Symbol(inert template)",
                                "infinity (inert until <use>)",
                                (0, 0),
                                (0, 0),
                                ctx,
                            );
                        }
                    }
                    SvgCoreTag::Svg => {
                        let nx = parse_svg_attr_f64(node, "x").unwrap_or(0.0);
                        let ny = parse_svg_attr_f64(node, "y").unwrap_or(0.0);
                        let nw = parse_svg_attr_f64(node, "width").unwrap_or(vb[2]);
                        let nh = parse_svg_attr_f64(node, "height").unwrap_or(vb[3]);
                        let (sub_xf, _) = parse_svg_viewbox_transform(
                            node.attr("viewbox"),
                            node.attr("preserveaspectratio"),
                            nx,
                            ny,
                            nw,
                            nh,
                            false,
                        );
                        let child_xf = local_xf.mul(sub_xf);
                        emit_svg_semantic(
                            node,
                            SvgCoreTag::Svg,
                            lbox.aabb(),
                            cur_z,
                            "T_svg_nested(viewBox)",
                            "f_slab_viewport",
                            (0, 0),
                            (0, 0),
                            ctx,
                        );
                        let mut next_anc = frame.ancestors.clone();
                        next_anc.push(node.id);
                        for &cid in node.children.iter().rev() {
                            stack.push(SvgWalkFrame {
                                node_id: cid,
                                xf: child_xf,
                                style: local_style,
                                use_depth: frame.use_depth,
                                ancestors: next_anc.clone(),
                                z_layer: cur_z,
                                from_use: false,
            use_size: (None, None),
                            });
                        }
                    }
                    SvgCoreTag::G => {
                        emit_svg_semantic(
                            node,
                            SvgCoreTag::G,
                            lbox.aabb(),
                            cur_z,
                            "T_child = T_parent * T_g",
                            "min_i f_child_i(T_g^-1 p)",
                            (0, 0),
                            (0, 0),
                            ctx,
                        );
                        let mut next_anc = frame.ancestors.clone();
                        next_anc.push(node.id);
                        for &cid in node.children.iter().rev() {
                            stack.push(SvgWalkFrame {
                                node_id: cid,
                                xf: local_xf,
                                style: local_style,
                                use_depth: frame.use_depth,
                                ancestors: next_anc.clone(),
                                z_layer: cur_z,
                                from_use: false,
            use_size: (None, None),
                            });
                        }
                    }
                    SvgCoreTag::A => {
                        ctx.register_focusable(node.id);
                        let _ = ctx.emit_spring_state(
                            node.id,
                            VuxElementKind::Svg(SvgCoreTag::A),
                            node.interactive_flags(),
                            SpringParams {
                                omega0: 28.0,
                                zeta: 0.85,
                                eps_pos: 1.0e-4,
                                eps_vel: 1.0e-4,
                            },
                            SpringState::default(),
                            0.0,
                        )?;
                        emit_svg_semantic(
                            node,
                            SvgCoreTag::A,
                            lbox.aabb(),
                            cur_z,
                            "SVGLinkGroup(T_a)",
                            "min_i f_child_i",
                            (0, 0),
                            (0, 0),
                            ctx,
                        );
                        let mut next_anc = frame.ancestors.clone();
                        next_anc.push(node.id);
                        for &cid in node.children.iter().rev() {
                            stack.push(SvgWalkFrame {
                                node_id: cid,
                                xf: local_xf,
                                style: local_style,
                                use_depth: frame.use_depth,
                                ancestors: next_anc.clone(),
                                z_layer: cur_z,
                                from_use: false,
            use_size: (None, None),
                            });
                        }
                    }
                    SvgCoreTag::Use => {
                        let href = node
                            .attr("href")
                            .or_else(|| node.attr("xlink:href"))
                            .unwrap_or("")
                            .trim();
                        emit_svg_semantic(
                            node,
                            SvgCoreTag::Use,
                            lbox.aabb(),
                            cur_z,
                            "Use(T_use * T_target)",
                            "f_target(T_use^-1 p)",
                            (0, 0),
                            (0, 0),
                            ctx,
                        );
                        if let Some(target_key) = href.strip_prefix('#')
                            && let Some(&target_id) = defs
                                .id_nodes
                                .get(target_key)
                                .or_else(|| ctx.dom.id_index.get(target_key))
                        {
                            // Cycle guard: rejects direct self-reference, parent cycles, and mutual cycles!
                            if target_id == node.id || frame.ancestors.contains(&target_id) {
                                ctx.emit_diagnostic(
                                    VuxWarningCode::DepthCapExceeded,
                                    node.id,
                                    frame.use_depth as f64,
                                    MAX_SVG_USE_DEPTH as f64,
                                );
                                return Err(VuxError::CyclicReference);
                            }
                            let next_depth = frame.use_depth.saturating_add(1);
                            if next_depth > MAX_SVG_USE_DEPTH {
                                ctx.emit_diagnostic(
                                    VuxWarningCode::DepthCapExceeded,
                                    node.id,
                                    next_depth as f64,
                                    MAX_SVG_USE_DEPTH as f64,
                                );
                                return Err(VuxError::MaxNestingExceeded {
                                    limit: MAX_SVG_USE_DEPTH as u16,
                                });
                            }
                            let ux = parse_svg_attr_f64(node, "x").unwrap_or(0.0);
                            let uy = parse_svg_attr_f64(node, "y").unwrap_or(0.0);
                            let uw = parse_svg_attr_f64(node, "width").filter(|&v| v > EPS_DENOM);
                            let uh = parse_svg_attr_f64(node, "height").filter(|&v| v > EPS_DENOM);
                            let use_xf = local_xf.mul(Affine2D::translate(ux, uy));
                            let mut next_anc = frame.ancestors.clone();
                            next_anc.push(node.id);
                            next_anc.push(target_id);
                            stack.push(SvgWalkFrame {
                                node_id: target_id,
                                xf: use_xf,
                                style: local_style,
                                use_depth: next_depth,
                                ancestors: next_anc,
                                z_layer: cur_z,
                                from_use: true,
                                use_size: (uw, uh),
                            });
                        }
                    }
                    SvgCoreTag::Path => {
                        compile_svg_path_elem(node, local_xf, local_style, cur_z, ctx)?;
                    }
                    SvgCoreTag::Rect => {
                        compile_svg_rect_elem(node, local_xf, local_style, cur_z, ctx)?;
                    }
                    SvgCoreTag::Circle => {
                        compile_svg_circle_elem(node, local_xf, local_style, cur_z, ctx)?;
                    }
                    SvgCoreTag::Ellipse => {
                        compile_svg_ellipse_elem(node, local_xf, local_style, cur_z, ctx)?;
                    }
                    SvgCoreTag::Line => {
                        compile_svg_line_elem(node, local_xf, local_style, cur_z, ctx)?;
                    }
                    SvgCoreTag::Polyline => {
                        compile_svg_polyline_elem(node, local_xf, local_style, cur_z, ctx)?;
                    }
                    SvgCoreTag::Polygon => {
                        compile_svg_polygon_elem(node, local_xf, local_style, cur_z, ctx)?;
                    }
                    SvgCoreTag::Text => {
                        compile_svg_text_elem(node, local_xf, local_style, &defs, cur_z, ctx)?;
                    }
                    SvgCoreTag::Tspan => {
                        // Standalone `<tspan>` outside `<text>` still compiles safely via `vux-font`.
                        compile_svg_tspan_standalone(node, local_xf, local_style, cur_z, ctx)?;
                    }
                    SvgCoreTag::TextPath => {
                        compile_svg_textpath_elem(node, local_xf, local_style, &defs, cur_z, ctx)?;
                    }
                }
            }
            DomNodeKind::Element { raw_tag, .. } if raw_tag.eq_ignore_ascii_case("switch") => {
                // Render first renderable child element inside `<switch>`.
                // (`<filter>`/`<fe*>` diagnostics were already emitted once during Pass 1 prescan;
                // `<marker>` is inert in-tree; `<foreignObject>` is ignored safely without rasterizing.)
                if let Some(&first_child) = node.children.iter().find(|&&cid| {
                    ctx.dom
                        .get(cid)
                        .is_some_and(|c| !matches!(c.kind, DomNodeKind::Text(_)))
                }) {
                    stack.push(SvgWalkFrame {
                        node_id: first_child,
                        xf: frame.xf,
                        style: frame.style,
                        use_depth: frame.use_depth,
                        ancestors: frame.ancestors,
                        z_layer: cur_z,
                        from_use: false,
                        use_size: (None, None),
                    });
                }
            }
            _ => {}
        }
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    let boundary_eq = format!(
        "T_svg(viewBox=[{:.2},{:.2},{:.2},{:.2}]) -> [{:.2},{:.2}]x[{:.2},{:.2}]",
        vb[0],
        vb[1],
        vb[2],
        vb[3],
        lbox.x,
        lbox.right(),
        lbox.y,
        lbox.top()
    );
    let mut rec = SemanticElementRecord::from_dom_node(
        svg_node,
        VuxElementKind::Html(HtmlTag::Svg),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: "min_i f_svg_prim_i(T_svg^-1 p)",
            depth: "z = z_parent + 1.5*dz0",
            kinematics: "Static vector scene (delegates interactive springs to <a>/<g>)",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    if let Some(title) = defs.title_text {
        rec.attributes.insert(String::from("vux-svg-title"), title);
    }
    if let Some(desc) = defs.desc_text {
        rec.attributes.insert(String::from("vux-svg-desc"), desc);
    }
    if !defs.views.is_empty() {
        rec.attributes
            .insert(String::from("vux-svg-views"), format!("{}", defs.views.len()));
    }
    let api_outcome = apply_interactive_apis(svg_node, ctx)?;
    attach_api_metadata(&mut rec, &api_outcome);
    ctx.emit_semantic_record(rec);

    Ok(())
}

fn svg_prescan_defs(
    svg_root_id: NodeId,
    root_xf: Affine2D,
    z_base: f64,
    defs: &mut SvgDefsRegistry,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    // Strictly iterative pre-order walk to index IDs, styles, filters, gradients, patterns, clips, masks.
    let mut stack: Vec<NodeId> = Vec::with_capacity(64);
    let mut ordered_nodes: Vec<NodeId> = Vec::with_capacity(64);
    stack.push(svg_root_id);

    while let Some(nid) = stack.pop() {
        let Some(node) = ctx.dom.get(nid) else {
            continue;
        };
        ordered_nodes.push(nid);
        if let Some(id_str) = node.attr("id")
            && !id_str.is_empty()
        {
            defs.id_nodes.entry(String::from(id_str)).or_insert(nid);
        }
        for &cid in node.children.iter().rev() {
            stack.push(cid);
        }
    }

    // First register `<style>` and `<filter>` / `<fe*>` diagnostics so subsequent elements see them.
    for &nid in &ordered_nodes {
        let Some(node) = ctx.dom.get(nid) else {
            continue;
        };
        match &node.kind {
            DomNodeKind::SvgElement {
                tag: SvgCoreTag::Style,
                ..
            } => {
                let css_txt = ctx.dom.collect_text_content(nid);
                parse_svg_scoped_rules(&css_txt, &mut defs.scoped_rules);
                if css_txt.contains("filter") {
                    ctx.emit_diagnostic(VuxWarningCode::UnsupportedPixelFilter, nid, 0.0, 0.0);
                }
                emit_svg_semantic(
                    node,
                    SvgCoreTag::Style,
                    ctx.layout_box(svg_root_id).aabb(),
                    z_base,
                    "ScopedSvgStyleRules",
                    "non-visual",
                    (0, 0),
                    (0, 0),
                    ctx,
                );
            }
            DomNodeKind::Element { raw_tag, .. } if is_svg_pixel_filter_tag(raw_tag) => {
                ctx.emit_diagnostic(VuxWarningCode::UnsupportedPixelFilter, nid, 0.0, 0.0);
                // Extract bounded analytical fallback metadata ONLY for explicit opt-in
                // (`SvgFilterPolicy::AnalyticalSdfFallback`); never rasterized and never
                // enabled for convolution/displacement/turbulence primitives.
                if raw_tag.eq_ignore_ascii_case("filter")
                    && let Some(fid) = node.attr("id")
                {
                    let def = scan_svg_filter_def(ctx.dom, nid);
                    defs.filters.insert(String::from(fid), def);
                }
            }
            _ => {}
        }
    }

    // Register `<defs>`, `<linearGradient>`, `<radialGradient>`, `<stop>`, `<clipPath>`, `<mask>`,
    // `<pattern>`, `<title>`, `<desc>`, `<view>`.
    let root_aabb = ctx.layout_box(svg_root_id).aabb();
    for &nid in &ordered_nodes {
        let Some(node) = ctx.dom.get(nid) else {
            continue;
        };
        let Some(tag) = node.svg_tag() else {
            continue;
        };
        match tag {
            SvgCoreTag::Defs => {
                emit_svg_semantic(
                    node,
                    SvgCoreTag::Defs,
                    root_aabb,
                    z_base,
                    "DefsRegistry(BTreeMap<id, NodeId>)",
                    "non-visual",
                    (0, 0),
                    (0, 0),
                    ctx,
                );
            }
            SvgCoreTag::Title => {
                let txt = String::from(ctx.dom.collect_text_content(nid).trim());
                if defs.title_text.is_none() && !txt.is_empty() {
                    defs.title_text = Some(txt.clone());
                }
                emit_svg_semantic(
                    node,
                    SvgCoreTag::Title,
                    root_aabb,
                    z_base,
                    "SvgAccessibleTitle",
                    "non-visual",
                    (0, 0),
                    (0, 0),
                    ctx,
                );
            }
            SvgCoreTag::Desc => {
                let txt = String::from(ctx.dom.collect_text_content(nid).trim());
                if defs.desc_text.is_none() && !txt.is_empty() {
                    defs.desc_text = Some(txt.clone());
                }
                emit_svg_semantic(
                    node,
                    SvgCoreTag::Desc,
                    root_aabb,
                    z_base,
                    "SvgAccessibleDesc",
                    "non-visual",
                    (0, 0),
                    (0, 0),
                    ctx,
                );
            }
            SvgCoreTag::View => {
                let vb_vals = node
                    .attr("viewbox")
                    .map(parse_svg_number_list)
                    .filter(|v| v.len() >= 4 && v[2] > EPS_DENOM && v[3] > EPS_DENOM)
                    .map(|v| [v[0], v[1], v[2], v[3]])
                    .unwrap_or([0.0, 0.0, 100.0, 100.0]);
                if let Some(vid) = node.attr("id") {
                    defs.views.insert(String::from(vid), vb_vals);
                }
                emit_svg_semantic(
                    node,
                    SvgCoreTag::View,
                    root_aabb,
                    z_base,
                    "SvgViewPreset(viewBox)",
                    "non-visual",
                    (0, 0),
                    (0, 0),
                    ctx,
                );
            }
            SvgCoreTag::LinearGradient => {
                let stops = collect_svg_gradient_stops(node, z_base, root_aabb, ctx);
                let x1 = parse_svg_coord_or_pct(node.attr("x1"), 0.0);
                let y1 = parse_svg_coord_or_pct(node.attr("y1"), 0.0);
                let x2 = parse_svg_coord_or_pct(node.attr("x2"), 1.0);
                let y2 = parse_svg_coord_or_pct(node.attr("y2"), 0.0);
                let p0 = Vec2::new(x1, y1);
                let p1 = Vec2::new(x2, y2);

                let paint = if stops.is_empty() {
                    PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0))
                } else {
                    let grad_style = ctx.make_linear_gradient(p0, p1, &stops)?;
                    // Guard degenerate p0 == p1 cleanly -> deterministic solid first stop (zero 0/0)!
                    if (p1 - p0).length_sq() <= EPS_DENOM_SQ {
                        PaintStyle::Solid(stops[0].color)
                    } else {
                        grad_style
                    }
                };
                if let Some(id_str) = node.attr("id") {
                    defs.paints.insert(String::from(id_str), paint);
                }
                emit_svg_semantic(
                    node,
                    SvgCoreTag::LinearGradient,
                    root_aabb,
                    z_base,
                    "LinearGradient(p0 -> p1)",
                    "u(p) = 0 if ||p1-p0||^2 <= eps^2 else clamp((p-p0).(p1-p0)/||p1-p0||^2, 0, 1)",
                    (0, 0),
                    (0, 0),
                    ctx,
                );
            }
            SvgCoreTag::RadialGradient => {
                let stops = collect_svg_gradient_stops(node, z_base, root_aabb, ctx);
                let cx = parse_svg_coord_or_pct(node.attr("cx"), 0.5);
                let cy = parse_svg_coord_or_pct(node.attr("cy"), 0.5);
                let r1 = parse_svg_coord_or_pct(node.attr("r"), 0.5).max(0.0);
                let fx = parse_svg_coord_or_pct(node.attr("fx"), cx);
                let fy = parse_svg_coord_or_pct(node.attr("fy"), cy);
                let r0 = parse_svg_coord_or_pct(node.attr("fr"), 0.0).max(0.0);
                let c0 = Vec2::new(fx, fy);
                let c1 = Vec2::new(cx, cy);

                let paint = if stops.is_empty() {
                    PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0))
                } else {
                    let grad_style = ctx.make_radial_gradient(c0, r0, c1, r1, &stops)?;
                    // Guard degenerate zero-radius concentric circles cleanly!
                    if (c1 - c0).length_sq() <= EPS_DENOM_SQ && abs_f64(r1 - r0) <= EPS_DENOM {
                        PaintStyle::Solid(stops[stops.len() - 1].color)
                    } else {
                        grad_style
                    }
                };
                if let Some(id_str) = node.attr("id") {
                    defs.paints.insert(String::from(id_str), paint);
                }
                emit_svg_semantic(
                    node,
                    SvgCoreTag::RadialGradient,
                    root_aabb,
                    z_base,
                    "RadialGradient((c0,r0) -> (c1,r1))",
                    "A*u^2 + 2*B*u + C = 0 (guarded A==0 & disc<0)",
                    (0, 0),
                    (0, 0),
                    ctx,
                );
            }
            SvgCoreTag::ClipPath => {
                if let Some(cid) = compile_svg_contour_server(node, root_xf, z_base, defs, ctx)?
                    && let Some(id_str) = node.attr("id")
                {
                    defs.clips.insert(String::from(id_str), cid);
                }
                emit_svg_semantic(
                    node,
                    SvgCoreTag::ClipPath,
                    root_aabb,
                    z_base,
                    "ClipPathContour",
                    "max(f_shape, f_clip)",
                    (0, 0),
                    (0, 0),
                    ctx,
                );
            }
            SvgCoreTag::Mask => {
                if let Some(mid) = compile_svg_contour_server(node, root_xf, z_base, defs, ctx)?
                    && let Some(id_str) = node.attr("id")
                {
                    defs.masks.insert(String::from(id_str), mid);
                }
                emit_svg_semantic(
                    node,
                    SvgCoreTag::Mask,
                    root_aabb,
                    z_base,
                    "MaskLuminanceContour",
                    "alpha_out = alpha_src * clamp(Y_mask(p), 0, 1)",
                    (0, 0),
                    (0, 0),
                    ctx,
                );
            }
            SvgCoreTag::Pattern => {
                let tw = parse_svg_attr_f64(node, "width").unwrap_or(0.0);
                let th = parse_svg_attr_f64(node, "height").unwrap_or(0.0);
                let paint = if !tw.is_finite()
                    || !th.is_finite()
                    || tw <= EPS_DENOM
                    || th <= EPS_DENOM
                {
                    // Guard zero/negative tile width/height cleanly -> transparent no-op!
                    PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0))
                } else {
                    let tile_prims = compile_svg_pattern_children(node, z_base, defs, ctx)?;
                    let prim_offset = ctx.pattern_prims.len() as u32;
                    let prim_len = tile_prims.len().min(u16::MAX as usize) as u16;
                    ctx.pattern_prims
                        .extend(tile_prims.into_iter().take(prim_len as usize));
                    PaintStyle::Pattern {
                        tile_w: tw,
                        tile_h: th,
                        prim_offset,
                        prim_len,
                    }
                };
                if let Some(id_str) = node.attr("id") {
                    defs.paints.insert(String::from(id_str), paint);
                }
                emit_svg_semantic(
                    node,
                    SvgCoreTag::Pattern,
                    root_aabb,
                    z_base,
                    "PatternTile(W_t, H_t)",
                    "uv = (rem_euclid(p.x, W_t), rem_euclid(p.y, H_t)); W_t, H_t > 0",
                    (0, 0),
                    (0, 0),
                    ctx,
                );
            }
            _ => {}
        }
    }

    Ok(())
}

fn collect_svg_gradient_stops(
    grad_node: &DomNode,
    z_base: f64,
    root_aabb: Aabb3D,
    ctx: &mut CompileCtx<'_>,
) -> Vec<GradientStop> {
    let mut stops = Vec::new();
    for &cid in &grad_node.children {
        let Some(stop_node) = ctx.dom.get(cid) else {
            continue;
        };
        if stop_node.svg_tag() != Some(SvgCoreTag::Stop) {
            continue;
        }
        let offset = parse_svg_coord_or_pct(stop_node.attr("offset"), 0.0).clamp(0.0, 1.0);
        let mut color = stop_node
            .attr("stop-color")
            .and_then(parse_css_color)
            .unwrap_or_else(|| OklchColor::new(0.0, 0.0, 0.0, 1.0));
        if let Some(op_s) = stop_node.attr("stop-opacity")
            && let Some(op) = parse_finite_f64(op_s)
        {
            color.a = (color.a * op.clamp(0.0, 1.0)).clamp(0.0, 1.0);
        }
        if let Some(inline) = stop_node.attr("style") {
            for decl in inline.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    let kt = k.trim();
                    let vt = v.trim();
                    if kt.eq_ignore_ascii_case("stop-color")
                        && let Some(c) = parse_css_color(vt)
                    {
                        color = c;
                    } else if kt.eq_ignore_ascii_case("stop-opacity")
                        && let Some(op) = parse_finite_f64(vt)
                    {
                        color.a = (color.a * op.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                    }
                }
            }
        }
        stops.push(GradientStop { offset, color });
        emit_svg_semantic(
            stop_node,
            SvgCoreTag::Stop,
            root_aabb,
            z_base,
            "GradientStop(offset, oklch)",
            "non-visual",
            (0, 0),
            (0, 0),
            ctx,
        );
    }
    stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    stops
}

fn compile_svg_contour_server(
    container: &DomNode,
    xf: Affine2D,
    z_base: f64,
    defs: &SvgDefsRegistry,
    ctx: &mut CompileCtx<'_>,
) -> Result<Option<u32>, VuxError> {
    let before = ctx.primitives.len();
    let style = SvgInheritedStyle::default();
    for &cid in &container.children {
        let Some(child) = ctx.dom.get(cid) else {
            continue;
        };
        let Some(tag) = child.svg_tag() else {
            continue;
        };
        let cxf = child
            .attr("transform")
            .map(parse_svg_transform)
            .map_or(xf, |t| xf.mul(t));
        match tag {
            SvgCoreTag::Rect => compile_svg_rect_elem(child, cxf, style, z_base, ctx)?,
            SvgCoreTag::Circle => compile_svg_circle_elem(child, cxf, style, z_base, ctx)?,
            SvgCoreTag::Ellipse => compile_svg_ellipse_elem(child, cxf, style, z_base, ctx)?,
            SvgCoreTag::Path => compile_svg_path_elem(child, cxf, style, z_base, ctx)?,
            SvgCoreTag::Polygon => compile_svg_polygon_elem(child, cxf, style, z_base, ctx)?,
            _ => {}
        }
        if ctx.primitives.len() > before {
            break;
        }
    }
    let _ = defs;
    if ctx.primitives.len() > before {
        let emitted = ctx.primitives.split_off(before);
        let clip_id = ctx.push_clip_contour(emitted[0].geom);
        Ok(Some(clip_id))
    } else {
        Ok(None)
    }
}

fn compile_svg_pattern_children(
    pat_node: &DomNode,
    z_base: f64,
    defs: &SvgDefsRegistry,
    ctx: &mut CompileCtx<'_>,
) -> Result<Vec<vux_math::RenderPrimitive>, VuxError> {
    let before = ctx.primitives.len();
    let base_style = SvgInheritedStyle::default();
    for &cid in &pat_node.children {
        let Some(child) = ctx.dom.get(cid) else {
            continue;
        };
        let Some(tag) = child.svg_tag() else {
            continue;
        };
        let mut st = base_style;
        apply_svg_presentation(child, defs, &mut st, ctx);
        let cxf = child
            .attr("transform")
            .map(parse_svg_transform)
            .unwrap_or(Affine2D::IDENTITY);
        match tag {
            SvgCoreTag::Rect => compile_svg_rect_elem(child, cxf, st, z_base, ctx)?,
            SvgCoreTag::Circle => compile_svg_circle_elem(child, cxf, st, z_base, ctx)?,
            SvgCoreTag::Ellipse => compile_svg_ellipse_elem(child, cxf, st, z_base, ctx)?,
            SvgCoreTag::Line => compile_svg_line_elem(child, cxf, st, z_base, ctx)?,
            SvgCoreTag::Polyline => compile_svg_polyline_elem(child, cxf, st, z_base, ctx)?,
            SvgCoreTag::Polygon => compile_svg_polygon_elem(child, cxf, st, z_base, ctx)?,
            SvgCoreTag::Path => compile_svg_path_elem(child, cxf, st, z_base, ctx)?,
            _ => {}
        }
    }
    Ok(ctx.primitives.split_off(before))
}

fn is_svg_pixel_filter_tag(raw_tag: &str) -> bool {
    raw_tag.eq_ignore_ascii_case("filter")
        || (raw_tag.len() >= 3
            && raw_tag.as_bytes()[0].eq_ignore_ascii_case(&b'f')
            && raw_tag.as_bytes()[1].eq_ignore_ascii_case(&b'e'))
}

fn scan_svg_filter_def(dom: &DomTree, filter_id: NodeId) -> SvgFilterDef {
    let mut def = SvgFilterDef {
        feather: 0.0,
        drop_dx: 0.0,
        drop_dy: 0.0,
        drop_color: OklchColor::new(0.0, 0.0, 0.0, 0.45),
        has_drop_shadow: false,
        has_analytical_fallback: false,
    };
    let Some(fnode) = dom.get(filter_id) else {
        return def;
    };
    let mut has_non_analytical = false;
    let mut has_supported_primitive = false;
    for &cid in &fnode.children {
        let Some(child) = dom.get(cid) else {
            continue;
        };
        let Some(raw) = child.raw_tag() else {
            continue;
        };
        if raw.eq_ignore_ascii_case("fegaussianblur") {
            has_supported_primitive = true;
            if let Some(sd) = child.attr("stddeviation")
                && let Some(v) = parse_svg_number_list(sd).first().copied()
            {
                def.feather = def.feather.max(v.max(0.0).clamp(0.0, 64.0));
            }
        } else if raw.eq_ignore_ascii_case("fedropshadow") {
            has_supported_primitive = true;
            def.has_drop_shadow = true;
            if let Some(sd) = child.attr("stddeviation")
                && let Some(v) = parse_svg_number_list(sd).first().copied()
            {
                def.feather = def.feather.max(v.max(0.0).clamp(0.0, 64.0));
            }
            if let Some(dx) = child.attr("dx").and_then(parse_finite_f64) {
                def.drop_dx = dx.clamp(-256.0, 256.0);
            }
            if let Some(dy) = child.attr("dy").and_then(parse_finite_f64) {
                def.drop_dy = dy.clamp(-256.0, 256.0);
            }
            if let Some(fc) = child.attr("flood-color")
                && let Some(mut col) = parse_css_color(fc)
            {
                if let Some(fo) = child.attr("flood-opacity").and_then(parse_finite_f64) {
                    col.a = (col.a * fo.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                } else {
                    col.a = col.a.min(0.65);
                }
                def.drop_color = col;
            }
        } else if is_svg_pixel_filter_tag(raw) {
            has_non_analytical = true;
        }
    }
    def.has_analytical_fallback = has_supported_primitive && !has_non_analytical;
    if !def.has_analytical_fallback {
        def.feather = 0.0;
        def.has_drop_shadow = false;
    }
    def
}

fn apply_svg_filter_ref(
    filter_val: &str,
    defs: &SvgDefsRegistry,
    style: &mut SvgInheritedStyle,
    node_id: NodeId,
    ctx: &mut CompileCtx<'_>,
) {
    ctx.emit_diagnostic(VuxWarningCode::UnsupportedPixelFilter, node_id, 0.0, 0.0);
    if ctx.svg_filter_policy != SvgFilterPolicy::AnalyticalSdfFallback {
        // StrictReject (Certified VectorUX default): zero silent feather mutation!
        style.sdf_feather = 0.0;
        style.drop_shadow = None;
        return;
    }
    if let Some(fdef) = extract_url_id(filter_val).and_then(|k| defs.filters.get(k).copied())
        && fdef.has_analytical_fallback
    {
        let feather = fdef.feather.clamp(0.0, 64.0);
        style.sdf_feather = feather;
        if fdef.has_drop_shadow {
            style.drop_shadow = Some(SvgDropShadow {
                dx: fdef.drop_dx,
                dy: fdef.drop_dy,
                feather,
                color: fdef.drop_color,
            });
        }
        let shadow_offset = if fdef.has_drop_shadow {
            hypot_f64(fdef.drop_dx, fdef.drop_dy)
        } else {
            0.0
        };
        ctx.emit_diagnostic(
            VuxWarningCode::AnalyticalFilterApproximation,
            node_id,
            feather,
            shadow_offset,
        );
        ctx.require_host_capability(
            HostCapabilityKind::PixelFilterFallback,
            node_id,
            "SVG filter approximated via bounded SDF feather; conformance_certified = false",
        );
        ctx.conformance_certified = false;
    } else {
        style.sdf_feather = 0.0;
        style.drop_shadow = None;
    }
}

fn parse_svg_scoped_rules(css: &str, out: &mut Vec<CssRule>) {
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let sel_list = rest[..open].trim();
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let decls = after[..close].trim();
        if !sel_list.is_empty() && !decls.is_empty() {
            for sel in sel_list.split(',') {
                let s = sel.trim();
                if !s.is_empty() {
                    out.push(CssRule {
                        selector: String::from(s),
                        declarations: String::from(decls),
                    });
                }
            }
        }
        rest = &after[close + 1..];
    }
}

fn apply_svg_presentation(
    node: &DomNode,
    defs: &SvgDefsRegistry,
    style: &mut SvgInheritedStyle,
    ctx: &mut CompileCtx<'_>,
) {
    // 1. Scoped `<style>` rules inside this `<svg>`
    let raw_tag = node.raw_tag().unwrap_or("");
    let id_attr = node.attr("id");
    let cls_attr = node.attr("class");
    for rule in &defs.scoped_rules {
        let sel = rule.selector.trim();
        let matched = if sel == "*" {
            true
        } else if let Some(tid) = sel.strip_prefix('#') {
            id_attr == Some(tid)
        } else if let Some(tcls) = sel.strip_prefix('.') {
            cls_attr.is_some_and(|cl| cl.split_ascii_whitespace().any(|c| c == tcls))
        } else {
            sel.eq_ignore_ascii_case(raw_tag)
        };
        if matched {
            apply_svg_decl_list(&rule.declarations, defs, style, node.id, ctx);
        }
    }

    // 2. Direct SVG presentation attributes
    if let Some(v) = node.attr("fill") {
        apply_svg_paint_value(v, true, defs, style);
    }
    if let Some(v) = node.attr("stroke") {
        apply_svg_paint_value(v, false, defs, style);
    }
    if let Some(v) = node.attr("stroke-width")
        && let Some(sw) = parse_css_length(v, style.font_size)
    {
        style.stroke_width = sw.max(0.0);
    }
    if let Some(v) = node.attr("opacity")
        && let Some(op) = parse_finite_f64(v)
    {
        style.opacity = (style.opacity * op.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    }
    if let Some(v) = node.attr("fill-rule") {
        style.fill_rule_evenodd = v.trim().eq_ignore_ascii_case("evenodd");
    }
    if let Some(v) = node.attr("clip-path")
        && let Some(cid) = extract_url_id(v).and_then(|k| defs.clips.get(k).copied())
    {
        style.clip_id = Some(cid);
    }
    if let Some(v) = node.attr("mask")
        && let Some(mid) = extract_url_id(v).and_then(|k| defs.masks.get(k).copied())
    {
        style.mask_id = Some(mid);
    }
    if let Some(v) = node.attr("filter")
        && !v.trim().eq_ignore_ascii_case("none")
    {
        apply_svg_filter_ref(v, defs, style, node.id, ctx);
    }
    if let Some(v) = node.attr("font-size")
        && let Some(fs) = parse_css_length(v, style.font_size)
        && fs > 0.0
    {
        style.font_size = fs;
    }
    if let Some(v) = node.attr("text-anchor") {
        let t = v.trim();
        if t.eq_ignore_ascii_case("middle") {
            style.text_anchor = SvgTextAnchor::Middle;
        } else if t.eq_ignore_ascii_case("end") {
            style.text_anchor = SvgTextAnchor::End;
        } else {
            style.text_anchor = SvgTextAnchor::Start;
        }
    }

    // 3. Inline `style="..."` overrides
    if let Some(inline) = node.attr("style") {
        apply_svg_decl_list(inline, defs, style, node.id, ctx);
    }
}

fn apply_svg_decl_list(
    decls: &str,
    defs: &SvgDefsRegistry,
    style: &mut SvgInheritedStyle,
    node_id: NodeId,
    ctx: &mut CompileCtx<'_>,
) {
    for raw in decls.split(';') {
        let Some((k, v)) = raw.split_once(':') else {
            continue;
        };
        let prop = k.trim();
        let val = v.trim();
        if prop.eq_ignore_ascii_case("fill") {
            apply_svg_paint_value(val, true, defs, style);
        } else if prop.eq_ignore_ascii_case("stroke") {
            apply_svg_paint_value(val, false, defs, style);
        } else if prop.eq_ignore_ascii_case("stroke-width") {
            if let Some(sw) = parse_css_length(val, style.font_size) {
                style.stroke_width = sw.max(0.0);
            }
        } else if prop.eq_ignore_ascii_case("opacity") {
            if let Some(op) = parse_finite_f64(val) {
                style.opacity = (style.opacity * op.clamp(0.0, 1.0)).clamp(0.0, 1.0);
            }
        } else if prop.eq_ignore_ascii_case("fill-rule") {
            style.fill_rule_evenodd = val.eq_ignore_ascii_case("evenodd");
        } else if prop.eq_ignore_ascii_case("clip-path") {
            if let Some(cid) = extract_url_id(val).and_then(|k| defs.clips.get(k).copied()) {
                style.clip_id = Some(cid);
            }
        } else if prop.eq_ignore_ascii_case("mask") {
            if let Some(mid) = extract_url_id(val).and_then(|k| defs.masks.get(k).copied()) {
                style.mask_id = Some(mid);
            }
        } else if prop.eq_ignore_ascii_case("filter") && !val.eq_ignore_ascii_case("none") {
            apply_svg_filter_ref(val, defs, style, node_id, ctx);
        } else if prop.eq_ignore_ascii_case("font-size")
            && let Some(fs) = parse_css_length(val, style.font_size)
            && fs > 0.0
        {
            style.font_size = fs;
        }
    }
}

fn apply_svg_paint_value(
    val: &str,
    is_fill: bool,
    defs: &SvgDefsRegistry,
    style: &mut SvgInheritedStyle,
) {
    let t = val.trim();
    if t.eq_ignore_ascii_case("none") {
        if is_fill {
            style.fill_none = true;
            style.fill = PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0));
        } else {
            style.stroke_none = true;
            style.stroke = PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0));
        }
        return;
    }
    if let Some(id_key) = extract_url_id(t)
        && let Some(&paint) = defs.paints.get(id_key)
    {
        if is_fill {
            style.fill_none = false;
            style.fill = paint;
        } else {
            style.stroke_none = false;
            style.stroke = paint;
        }
        return;
    }
    if let Some(c) = parse_css_color(t) {
        if is_fill {
            style.fill_none = false;
            style.fill = PaintStyle::Solid(c);
        } else {
            style.stroke_none = false;
            style.stroke = PaintStyle::Solid(c);
        }
    }
}

fn extract_url_id(val: &str) -> Option<&str> {
    let t = val.trim();
    let lower_prefix = t.get(..4)?;
    if !lower_prefix.eq_ignore_ascii_case("url(") {
        return None;
    }
    let after = &t[4..];
    let end = after.find(')')?;
    let inner = after[..end]
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim();
    inner.strip_prefix('#')
}

fn svg_drop_shadow_material(ds: SvgDropShadow) -> MaterialStyle {
    let mut mat = CompileCtx::solid_material(
        ds.color,
        OklchColor::new(0.0, 0.0, 0.0, 0.0),
        0.0,
        0.0,
    );
    mat.sdf_feather = ds.feather;
    mat
}

fn svg_material(style: SvgInheritedStyle, xf: Affine2D) -> MaterialStyle {
    let fill = match style.fill {
        PaintStyle::Solid(mut c) => {
            c.a = (c.a * style.opacity).clamp(0.0, 1.0);
            PaintStyle::Solid(c)
        }
        other => other,
    };
    let stroke = match style.stroke {
        PaintStyle::Solid(mut c) => {
            c.a = (c.a * style.opacity).clamp(0.0, 1.0);
            PaintStyle::Solid(c)
        }
        other => other,
    };
    let opaque = match fill {
        PaintStyle::Solid(c) => !style.fill_none && c.a >= 1.0 - 1.0e-9,
        _ => false,
    };
    let sw = if style.stroke_none {
        0.0
    } else {
        (style.stroke_width * xf.approx_scale()).max(0.0)
    };
    MaterialStyle {
        fill,
        stroke,
        stroke_width: sw,
        bevel_radius: 0.0,
        sdf_feather: style.sdf_feather.max(0.0),
        clip_id: style.clip_id,
        mask_id: style.mask_id,
        opaque,
        zero_thickness_cull: false,
    }
}

fn parse_svg_attr_f64(node: &DomNode, attr: &str) -> Option<f64> {
    let raw = node.attr(attr)?;
    parse_css_length(raw, 16.0)
}

fn parse_svg_coord_or_pct(raw: Option<&str>, default: f64) -> f64 {
    let Some(s) = raw else {
        return default;
    };
    let t = s.trim();
    if let Some(p) = t.strip_suffix('%') {
        parse_finite_f64(p).map_or(default, |v| v / 100.0)
    } else {
        parse_finite_f64(t).unwrap_or(default)
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_svg_semantic(
    node: &DomNode,
    tag: SvgCoreTag,
    aabb: Aabb3D,
    z_layer: f64,
    boundary: &str,
    sdf: &str,
    primitive_range: (u32, u32),
    glyph_run_range: (u32, u32),
    ctx: &mut CompileCtx<'_>,
) {
    let lbox = LayoutBox3D {
        x: aabb.min.x,
        y: aabb.min.y,
        z: z_layer,
        width: (aabb.max.x - aabb.min.x).max(0.0),
        height: (aabb.max.y - aabb.min.y).max(0.0),
        depth: (aabb.max.z - aabb.min.z).max(0.0),
        content_rect: [
            aabb.min.x,
            aabb.min.y,
            (aabb.max.x - aabb.min.x).max(0.0),
            (aabb.max.y - aabb.min.y).max(0.0),
        ],
        visible: true,
    };
    let depth_eq = format!("z = {z_layer:.4}");
    let rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Svg(tag),
        lbox,
        ElementEquations {
            boundary,
            sdf,
            depth: &depth_eq,
            kinematics: "Static analytical SVG 2.0 primitive",
        },
        primitive_range,
        glyph_run_range,
    );
    ctx.emit_semantic_record(rec);
}

fn compile_svg_path_elem(
    node: &DomNode,
    xf: Affine2D,
    style: SvgInheritedStyle,
    z_layer: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let can_emit = !ctx.viewport.is_degenerate_zero();
    let d_str = node.attr("d").unwrap_or("");
    let (raw_segs, is_closed) = parse_svg_path_d(d_str);
    let mat = svg_material(style, xf);

    let mut contour_segs: Vec<ContourSeg2D> = Vec::with_capacity(raw_segs.len());
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut track = |p: Vec2| {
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
    };

    for seg in &raw_segs {
        match *seg {
            SvgPathSegment::Line { p0, p1 } => {
                let w0 = xf.transform_point(p0);
                let w1 = xf.transform_point(p1);
                track(w0);
                track(w1);
                contour_segs.push(ContourSeg2D::Line { p0: w0, p1: w1 });
                if can_emit && (!style.stroke_none || style.fill_none || !is_closed) {
                    let _ = ctx.emit_line(
                        node.id,
                        Vec3::new(w0.x, w0.y, z_layer),
                        Vec3::new(w1.x, w1.y, z_layer),
                        mat,
                    )?;
                }
            }
            SvgPathSegment::Quad { p0, p1, p2 } => {
                let w0 = xf.transform_point(p0);
                let w1 = xf.transform_point(p1);
                let w2 = xf.transform_point(p2);
                track(w0);
                track(w1);
                track(w2);
                contour_segs.push(ContourSeg2D::Quad {
                    p0: w0,
                    p1: w1,
                    p2: w2,
                });
                if can_emit && (!style.stroke_none || style.fill_none || !is_closed) {
                    let _ = ctx.emit_quad_bezier(
                        node.id,
                        Vec3::new(w0.x, w0.y, z_layer),
                        Vec3::new(w1.x, w1.y, z_layer),
                        Vec3::new(w2.x, w2.y, z_layer),
                        mat,
                    )?;
                }
            }
            SvgPathSegment::Cubic { p0, p1, p2, p3 } => {
                let w0 = xf.transform_point(p0);
                let w1 = xf.transform_point(p1);
                let w2 = xf.transform_point(p2);
                let w3 = xf.transform_point(p3);
                track(w0);
                track(w1);
                track(w2);
                track(w3);
                contour_segs.push(ContourSeg2D::Cubic {
                    p0: w0,
                    p1: w1,
                    p2: w2,
                    p3: w3,
                });
                if can_emit && (!style.stroke_none || style.fill_none || !is_closed) {
                    let _ = ctx.emit_cubic_bezier(
                        node.id,
                        Vec3::new(w0.x, w0.y, z_layer),
                        Vec3::new(w1.x, w1.y, z_layer),
                        Vec3::new(w2.x, w2.y, z_layer),
                        Vec3::new(w3.x, w3.y, z_layer),
                        mat,
                    )?;
                }
            }
            SvgPathSegment::RationalArc {
                p0,
                p1,
                p2,
                w1,
                cubic_c1,
                cubic_c2,
            } => {
                let wp0 = xf.transform_point(p0);
                let wp1 = xf.transform_point(p1);
                let wp2 = xf.transform_point(p2);
                let wc1 = xf.transform_point(cubic_c1);
                let wc2 = xf.transform_point(cubic_c2);
                track(wp0);
                track(wp1);
                track(wp2);
                contour_segs.push(ContourSeg2D::Cubic {
                    p0: wp0,
                    p1: wc1,
                    p2: wc2,
                    p3: wp2,
                });
                if can_emit && (!style.stroke_none || style.fill_none || !is_closed) {
                    let arc = RationalConicArc3::new(
                        Vec3::new(wp0.x, wp0.y, z_layer),
                        Vec3::new(wp1.x, wp1.y, z_layer),
                        Vec3::new(wp2.x, wp2.y, z_layer),
                        1.0,
                        w1,
                        1.0,
                    );
                    let pad = 0.5 * mat.stroke_width.max(0.0);
                    let pmin = arc.p0.min(arc.p1).min(arc.p2) - Vec3::new(pad, pad, pad);
                    let pmax = arc.p0.max(arc.p1).max(arc.p2) + Vec3::new(pad, pad, pad);
                    ctx.emit_primitive(
                        node.id,
                        PrimitiveGeom::RationalArc(arc),
                        Transform3D::IDENTITY,
                        Aabb3D {
                            min: pmin,
                            max: pmax,
                        },
                        mat,
                    );
                }
            }
        }
    }

    if can_emit && !contour_segs.is_empty() && !style.fill_none {
        let _ = ctx.emit_closed_contour_2d(
            node.id,
            &contour_segs,
            z_layer,
            0.25,
            style.fill_rule_evenodd,
            Transform3D::IDENTITY,
            mat,
        )?;
    }

    let aabb = if min_x.is_finite() {
        Aabb3D {
            min: Vec3::new(min_x, min_y, z_layer),
            max: Vec3::new(max_x, max_y, z_layer),
        }
    } else {
        Aabb3D::from_point(Vec3::new(0.0, 0.0, z_layer))
    };
    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    emit_svg_semantic(
        node,
        SvgCoreTag::Path,
        aabb,
        z_layer,
        "SVGPath(M/L/H/V/Q/T/C/S/A/Z -> Line3/QuadBezier3/CubicBezier3/RationalArc3)",
        "f_extrude(ClosedContour2D(half-open winding), p_z)",
        (prim_start, prim_len),
        (0, 0),
        ctx,
    );
    Ok(())
}

fn compile_svg_rect_elem(
    node: &DomNode,
    xf: Affine2D,
    style: SvgInheritedStyle,
    z_layer: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let x = clamp_svg_coord(parse_svg_attr_f64(node, "x").unwrap_or(0.0));
    let y = clamp_svg_coord(parse_svg_attr_f64(node, "y").unwrap_or(0.0));
    let w = clamp_svg_coord(parse_svg_attr_f64(node, "width").unwrap_or(0.0));
    let h = clamp_svg_coord(parse_svg_attr_f64(node, "height").unwrap_or(0.0));

    let aabb = if w > EPS_DENOM && h > EPS_DENOM && !ctx.viewport.is_degenerate_zero() {
        let rx_opt = parse_svg_attr_f64(node, "rx").filter(|&v| v >= 0.0).map(clamp_svg_coord);
        let ry_opt = parse_svg_attr_f64(node, "ry").filter(|&v| v >= 0.0).map(clamp_svg_coord);
        let rx = rx_opt.or(ry_opt).unwrap_or(0.0).min(0.5 * w);
        let ry = ry_opt.or(rx_opt).unwrap_or(0.0).min(0.5 * h);

        let wc = xf.transform_point(Vec2::new(x + 0.5 * w, y + 0.5 * h));
        let vx = xf.transform_vec(Vec2::new(0.5 * w, 0.0));
        let vy = xf.transform_vec(Vec2::new(0.0, 0.5 * h));
        let hx = vx.length();
        let hy = vy.length();
        let scale = xf.approx_scale();
        let cr = (rx.min(ry) * scale).clamp(0.0, hx.min(hy));
        let mat = svg_material(style, xf);

        let rot_rad = atan2_f64(vx.y, vx.x);
        let rot = Mat3::from_axis_angle(Vec3::Z, rot_rad)?;
        let tf = Transform3D::from_mat3_translation(&rot, Vec3::ZERO)?;
        // Apply translation through `center` when unrotated; rotate around center cleanly
        let center = Vec3::new(wc.x, wc.y, z_layer);
        let final_tf = if abs_f64(rot_rad) <= 1.0e-12 {
            Transform3D::IDENTITY
        } else {
            Transform3D::translation(center)?
                .mul_mat(&tf)
                .mul_mat(&Transform3D::translation(-center)?)
        };

        if let Some(ds) = style.drop_shadow {
            let d_world = xf.transform_vec(Vec2::new(ds.dx, ds.dy));
            let shadow_center = Vec3::new(wc.x + d_world.x, wc.y + d_world.y, z_layer - 0.00005);
            let _ = ctx.emit_extruded_rounded_rect(
                node.id,
                shadow_center,
                [hx, hy],
                cr,
                0.20,
                0.0,
                final_tf,
                svg_drop_shadow_material(ds),
            )?;
        }

        let _ = ctx.emit_extruded_rounded_rect(
            node.id,
            center,
            [hx, hy],
            cr,
            0.25,
            0.0,
            final_tf,
            mat,
        )?;
        ctx.primitives.last().map_or(Aabb3D::from_point(center), |p| p.aabb)
    } else {
        Aabb3D::from_point(Vec3::new(0.0, 0.0, z_layer))
    };

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    emit_svg_semantic(
        node,
        SvgCoreTag::Rect,
        aabb,
        z_layer,
        "Rect(x,y,w,h,rx,ry)",
        "f_slab(p - c; [hx, hy], cr, hz, 0)",
        (prim_start, prim_len),
        (0, 0),
        ctx,
    );
    Ok(())
}

fn compile_svg_circle_elem(
    node: &DomNode,
    xf: Affine2D,
    style: SvgInheritedStyle,
    z_layer: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let cx = clamp_svg_coord(parse_svg_attr_f64(node, "cx").unwrap_or(0.0));
    let cy = clamp_svg_coord(parse_svg_attr_f64(node, "cy").unwrap_or(0.0));
    let r = clamp_svg_coord(parse_svg_attr_f64(node, "r").unwrap_or(0.0));

    let aabb = if r > EPS_DENOM && !ctx.viewport.is_degenerate_zero() {
        let wc = xf.transform_point(Vec2::new(cx, cy));
        let vx = xf.transform_vec(Vec2::new(r, 0.0));
        let vy = xf.transform_vec(Vec2::new(0.0, r));
        let rx_w = vx.length();
        let ry_w = vy.length();
        let center = Vec3::new(wc.x, wc.y, z_layer);
        let mat = svg_material(style, xf);
        let is_circle =
            abs_f64(rx_w - ry_w) <= 1.0e-6 * rx_w.max(1.0) && abs_f64(vx.dot(vy)) <= 1.0e-6;

        if let Some(ds) = style.drop_shadow {
            let d_world = xf.transform_vec(Vec2::new(ds.dx, ds.dy));
            let shadow_center = Vec3::new(wc.x + d_world.x, wc.y + d_world.y, z_layer - 0.00005);
            let smat = svg_drop_shadow_material(ds);
            if is_circle {
                let _ = ctx.emit_sphere(node.id, shadow_center, rx_w, smat)?;
            } else {
                emit_transformed_superellipse(node.id, shadow_center, vx, vy, smat, ctx);
            }
        }

        if is_circle {
            let _ = ctx.emit_sphere(node.id, center, rx_w, mat)?;
        } else {
            emit_transformed_superellipse(node.id, center, vx, vy, mat, ctx);
        }
        ctx.primitives.last().map_or(Aabb3D::from_point(center), |p| p.aabb)
    } else {
        Aabb3D::from_point(Vec3::new(0.0, 0.0, z_layer))
    };

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    emit_svg_semantic(
        node,
        SvgCoreTag::Circle,
        aabb,
        z_layer,
        "Circle(cx, cy, r) + 4 RationalArc3(w1=sqrt(2)/2)",
        "||p - c||_2 - r",
        (prim_start, prim_len),
        (0, 0),
        ctx,
    );
    Ok(())
}

fn compile_svg_ellipse_elem(
    node: &DomNode,
    xf: Affine2D,
    style: SvgInheritedStyle,
    z_layer: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let cx = clamp_svg_coord(parse_svg_attr_f64(node, "cx").unwrap_or(0.0));
    let cy = clamp_svg_coord(parse_svg_attr_f64(node, "cy").unwrap_or(0.0));
    let rx = clamp_svg_coord(parse_svg_attr_f64(node, "rx").unwrap_or(0.0));
    let ry = clamp_svg_coord(parse_svg_attr_f64(node, "ry").unwrap_or(0.0));

    let aabb = if rx > EPS_DENOM && ry > EPS_DENOM && !ctx.viewport.is_degenerate_zero() {
        let wc = xf.transform_point(Vec2::new(cx, cy));
        let vx = xf.transform_vec(Vec2::new(rx, 0.0));
        let vy = xf.transform_vec(Vec2::new(0.0, ry));
        let center = Vec3::new(wc.x, wc.y, z_layer);
        let mat = svg_material(style, xf);
        if let Some(ds) = style.drop_shadow {
            let d_world = xf.transform_vec(Vec2::new(ds.dx, ds.dy));
            let shadow_center = Vec3::new(wc.x + d_world.x, wc.y + d_world.y, z_layer - 0.00005);
            emit_transformed_superellipse(
                node.id,
                shadow_center,
                vx,
                vy,
                svg_drop_shadow_material(ds),
                ctx,
            );
        }
        emit_transformed_superellipse(node.id, center, vx, vy, mat, ctx);
        ctx.primitives.last().map_or(Aabb3D::from_point(center), |p| p.aabb)
    } else {
        Aabb3D::from_point(Vec3::new(0.0, 0.0, z_layer))
    };

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    emit_svg_semantic(
        node,
        SvgCoreTag::Ellipse,
        aabb,
        z_layer,
        "Superellipse3(center, e1, e2, a, b, eps=1.0)",
        "sdf_superquadric_f64(p - c; [a, b, hz], eps1=1.0, eps2=1.0)",
        (prim_start, prim_len),
        (0, 0),
        ctx,
    );
    Ok(())
}

/// Emits an exact `PrimitiveGeom::Superellipse(Superellipse3)` with `eps = 1.0` from two
/// transformed axis vectors `(vx, vy)` via closed-form 2x2 symmetric eigendecomposition.
fn emit_transformed_superellipse(
    node_id: NodeId,
    center: Vec3,
    vx: Vec2,
    vy: Vec2,
    mat: MaterialStyle,
    ctx: &mut CompileCtx<'_>,
) {
    let g00 = vx.x * vx.x + vy.x * vy.x;
    let g01 = vx.x * vx.y + vy.x * vy.y;
    let g11 = vx.y * vx.y + vy.y * vy.y;
    let trace = g00 + g11;
    let half_diff = 0.5 * (g00 - g11);
    let rad = hypot_f64(half_diff, g01);
    let a = sqrt_f64((0.5 * trace + rad).max(EPS_DENOM_SQ));
    let b = sqrt_f64((0.5 * trace - rad).max(EPS_DENOM_SQ));
    let theta = 0.5 * atan2_f64(2.0 * g01, g00 - g11);
    let (s, c) = sincos_f64(theta);
    let e1 = Vec3::new(c, s, 0.0);
    let e2 = Vec3::new(-s, c, 0.0);
    let hx = sqrt_f64(g00.max(0.0));
    let hy = sqrt_f64(g11.max(0.0));
    let se = Superellipse3::new(center, e1, e2, a, b, 1.0);
    ctx.emit_primitive(
        node_id,
        PrimitiveGeom::Superellipse(se),
        Transform3D::IDENTITY,
        Aabb3D {
            min: Vec3::new(center.x - hx, center.y - hy, center.z - 0.25),
            max: Vec3::new(center.x + hx, center.y + hy, center.z + 0.25),
        },
        mat,
    );
}

fn compile_svg_line_elem(
    node: &DomNode,
    xf: Affine2D,
    style: SvgInheritedStyle,
    z_layer: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let x1 = parse_svg_attr_f64(node, "x1").unwrap_or(0.0);
    let y1 = parse_svg_attr_f64(node, "y1").unwrap_or(0.0);
    let x2 = parse_svg_attr_f64(node, "x2").unwrap_or(0.0);
    let y2 = parse_svg_attr_f64(node, "y2").unwrap_or(0.0);
    let w0 = xf.transform_point(Vec2::new(x1, y1));
    let w1 = xf.transform_point(Vec2::new(x2, y2));
    let p0 = Vec3::new(w0.x, w0.y, z_layer);
    let p1 = Vec3::new(w1.x, w1.y, z_layer);
    let mat = svg_material(style, xf);

    if !ctx.viewport.is_degenerate_zero() {
        let _ = ctx.emit_line(node.id, p0, p1, mat)?;
        if mat.stroke_width > 0.0 {
            let _ = ctx.emit_capsule(node.id, p0, p1, 0.5 * mat.stroke_width, mat)?;
        }
    }

    let aabb = Aabb3D {
        min: p0.min(p1),
        max: p0.max(p1),
    };
    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    emit_svg_semantic(
        node,
        SvgCoreTag::Line,
        aabb,
        z_layer,
        "Line3(p0, p1)",
        "f_cap(p; p0, p1, stroke_width/2)",
        (prim_start, prim_len),
        (0, 0),
        ctx,
    );
    Ok(())
}

fn compile_svg_polyline_elem(
    node: &DomNode,
    xf: Affine2D,
    style: SvgInheritedStyle,
    z_layer: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let nums = parse_svg_number_list(node.attr("points").unwrap_or(""));
    let pts: Vec<Vec2> = nums
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| xf.transform_point(Vec2::new(c[0], c[1])))
        .collect();
    let mat = svg_material(style, xf);

    let mut min_p = Vec3::new(f64::INFINITY, f64::INFINITY, z_layer);
    let mut max_p = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, z_layer);
    for &p in &pts {
        let v = Vec3::new(p.x, p.y, z_layer);
        min_p = min_p.min(v);
        max_p = max_p.max(v);
    }

    if pts.len() >= 2 && !ctx.viewport.is_degenerate_zero() {
        for win in pts.windows(2) {
            let a = Vec3::new(win[0].x, win[0].y, z_layer);
            let b = Vec3::new(win[1].x, win[1].y, z_layer);
            let _ = ctx.emit_line(node.id, a, b, mat)?;
        }
        if !style.fill_none && pts.len() >= 3 {
            let mut segs: Vec<ContourSeg2D> = Vec::with_capacity(pts.len());
            for i in 0..pts.len() {
                segs.push(ContourSeg2D::Line {
                    p0: pts[i],
                    p1: pts[(i + 1) % pts.len()],
                });
            }
            let _ = ctx.emit_closed_contour_2d(
                node.id,
                &segs,
                z_layer,
                0.20,
                style.fill_rule_evenodd,
                Transform3D::IDENTITY,
                mat,
            )?;
        }
    }

    let aabb = if min_p.x.is_finite() {
        Aabb3D {
            min: min_p,
            max: max_p,
        }
    } else {
        Aabb3D::from_point(Vec3::new(0.0, 0.0, z_layer))
    };
    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    emit_svg_semantic(
        node,
        SvgCoreTag::Polyline,
        aabb,
        z_layer,
        "Polyline(U_i Line3(p_i, p_{i+1}))",
        "min_i f_cap(p; p_i, p_{i+1}, w/2)",
        (prim_start, prim_len),
        (0, 0),
        ctx,
    );
    Ok(())
}

fn compile_svg_polygon_elem(
    node: &DomNode,
    xf: Affine2D,
    style: SvgInheritedStyle,
    z_layer: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let prim_start = ctx.primitives.len() as u32;
    let nums = parse_svg_number_list(node.attr("points").unwrap_or(""));
    let pts: Vec<Vec2> = nums
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| xf.transform_point(Vec2::new(c[0], c[1])))
        .collect();
    let mat = svg_material(style, xf);

    let mut min_p = Vec3::new(f64::INFINITY, f64::INFINITY, z_layer);
    let mut max_p = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, z_layer);
    for &p in &pts {
        let v = Vec3::new(p.x, p.y, z_layer);
        min_p = min_p.min(v);
        max_p = max_p.max(v);
    }

    if pts.len() >= 3 && !ctx.viewport.is_degenerate_zero() {
        let mut segs: Vec<ContourSeg2D> = Vec::with_capacity(pts.len());
        for i in 0..pts.len() {
            let p0 = pts[i];
            let p1 = pts[(i + 1) % pts.len()];
            segs.push(ContourSeg2D::Line { p0, p1 });
            if !style.stroke_none {
                let _ = ctx.emit_line(
                    node.id,
                    Vec3::new(p0.x, p0.y, z_layer),
                    Vec3::new(p1.x, p1.y, z_layer),
                    mat,
                )?;
            }
        }
        if !style.fill_none {
            let _ = ctx.emit_closed_contour_2d(
                node.id,
                &segs,
                z_layer,
                0.25,
                style.fill_rule_evenodd,
                Transform3D::IDENTITY,
                mat,
            )?;
        }
    }

    let aabb = if min_p.x.is_finite() {
        Aabb3D {
            min: min_p,
            max: max_p,
        }
    } else {
        Aabb3D::from_point(Vec3::new(0.0, 0.0, z_layer))
    };
    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    emit_svg_semantic(
        node,
        SvgCoreTag::Polygon,
        aabb,
        z_layer,
        "Polygon(ClosedContour2D(N lines))",
        "f_extrude(winding_line_2d_f64, p_z)",
        (prim_start, prim_len),
        (0, 0),
        ctx,
    );
    Ok(())
}

fn svg_text_font_style(style: SvgInheritedStyle, xf: Affine2D, ctx: &CompileCtx<'_>) -> FontStyle {
    let mut fs = ctx.font_style_from_computed(ctx.style(ctx.dom.root));
    fs.size_em = (style.font_size * xf.approx_scale()).max(4.0);
    fs.direction = TextDirection::Auto;
    fs
}

fn svg_fill_color(style: SvgInheritedStyle) -> OklchColor {
    match style.fill {
        PaintStyle::Solid(mut c) => {
            c.a = (c.a * style.opacity).clamp(0.0, 1.0);
            c
        }
        _ => OklchColor::new(0.92, 0.02, 4.4, style.opacity),
    }
}

fn compile_svg_text_elem(
    node: &DomNode,
    xf: Affine2D,
    style: SvgInheritedStyle,
    defs: &SvgDefsRegistry,
    z_layer: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let run_start = ctx.glyph_runs.len() as u32;
    let base_x = parse_svg_attr_f64(node, "x").unwrap_or(0.0)
        + parse_svg_attr_f64(node, "dx").unwrap_or(0.0);
    let base_y = parse_svg_attr_f64(node, "y").unwrap_or(0.0)
        + parse_svg_attr_f64(node, "dy").unwrap_or(0.0);

    let full_text = ctx.dom.collect_text_content(node.id);
    let base_fs = svg_text_font_style(style, xf, ctx);
    let mut dummy_diag = Vec::new();
    let total_adv = measure_text_advance_f64(full_text.trim(), &base_fs, &mut dummy_diag)
        .unwrap_or(0.0);
    let anchor_shift = match style.text_anchor {
        SvgTextAnchor::Start => 0.0,
        SvgTextAnchor::Middle => -0.5 * total_adv,
        SvgTextAnchor::End => -total_adv,
    };

    let mut pen_world = xf.transform_point(Vec2::new(base_x, base_y));
    pen_world.x += anchor_shift;
    let start_world = pen_world;

    for &cid in &node.children {
        let Some(child) = ctx.dom.get(cid) else {
            continue;
        };
        match &child.kind {
            DomNodeKind::Text(raw) => {
                let txt = raw.trim();
                if !txt.is_empty() && !ctx.viewport.is_degenerate_zero() {
                    let color = svg_fill_color(style);
                    let _ = ctx.emit_text_run(
                        node.id,
                        txt,
                        Vec3::new(pen_world.x, pen_world.y, z_layer + TEXT_Z_BIAS),
                        base_fs,
                        color,
                    )?;
                    let adv = measure_text_advance_f64(txt, &base_fs, &mut dummy_diag).unwrap_or(0.0);
                    pen_world.x += adv;
                }
            }
            DomNodeKind::SvgElement {
                tag: SvgCoreTag::Tspan,
                ..
            } => {
                let tspan_run_start = ctx.glyph_runs.len() as u32;
                let mut ts_style = style;
                apply_svg_presentation(child, defs, &mut ts_style, ctx);
                let ts_fs = svg_text_font_style(ts_style, xf, ctx);
                let scale = xf.approx_scale();
                if let Some(ax) = parse_svg_attr_f64(child, "x") {
                    let ay = parse_svg_attr_f64(child, "y").unwrap_or(base_y);
                    pen_world = xf.transform_point(Vec2::new(ax, ay));
                } else if let Some(ay) = parse_svg_attr_f64(child, "y") {
                    pen_world.y = xf.transform_point(Vec2::new(base_x, ay)).y;
                }
                if let Some(dx) = parse_svg_attr_f64(child, "dx") {
                    pen_world.x += dx * scale;
                }
                if let Some(dy) = parse_svg_attr_f64(child, "dy") {
                    pen_world.y -= dy * scale;
                }
                let txt = ctx.dom.collect_text_content(child.id);
                let trimmed = txt.trim();
                let color = svg_fill_color(ts_style);
                let rot_rad = parse_svg_attr_f64(child, "rotate").unwrap_or(0.0) * (PI / 180.0);
                if !trimmed.is_empty() && !ctx.viewport.is_degenerate_zero() {
                    let rot = Mat3::from_axis_angle(Vec3::Z, -rot_rad)?;
                    let tf = Transform3D::from_mat3_translation(
                        &rot,
                        Vec3::new(pen_world.x, pen_world.y, z_layer + TEXT_Z_BIAS),
                    )?;
                    let _ = ctx.emit_text_run_transformed(child.id, trimmed, tf, ts_fs, color)?;
                    let adv =
                        measure_text_advance_f64(trimmed, &ts_fs, &mut dummy_diag).unwrap_or(0.0);
                    pen_world.x += adv;
                }
                let tspan_run_len = (ctx.glyph_runs.len() as u32).saturating_sub(tspan_run_start);
                emit_svg_semantic(
                    child,
                    SvgCoreTag::Tspan,
                    Aabb3D {
                        min: Vec3::new(pen_world.x, pen_world.y, z_layer),
                        max: Vec3::new(pen_world.x + ts_fs.size_em, pen_world.y + ts_fs.size_em, z_layer),
                    },
                    z_layer,
                    "Tspan(dx, dy, rotate -> vux-font)",
                    "f_glyph(p; s, w, psi, d)",
                    (0, 0),
                    (tspan_run_start, tspan_run_len),
                    ctx,
                );
            }
            DomNodeKind::SvgElement {
                tag: SvgCoreTag::TextPath,
                ..
            } => {
                compile_svg_textpath_elem(child, xf, style, defs, z_layer, ctx)?;
            }
            _ => {}
        }
    }

    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    let aabb = Aabb3D {
        min: Vec3::new(start_world.x.min(pen_world.x), start_world.y, z_layer),
        max: Vec3::new(
            start_world.x.max(pen_world.x),
            start_world.y + base_fs.size_em,
            z_layer,
        ),
    };
    emit_svg_semantic(
        node,
        SvgCoreTag::Text,
        aabb,
        z_layer,
        "SvgText(vux-font Dual-Mode SoA GlyphRunSpan)",
        "f_glyph(p; s, w, psi, d)",
        (0, 0),
        (run_start, run_len),
        ctx,
    );
    Ok(())
}

fn compile_svg_tspan_standalone(
    node: &DomNode,
    xf: Affine2D,
    style: SvgInheritedStyle,
    z_layer: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let run_start = ctx.glyph_runs.len() as u32;
    let x = parse_svg_attr_f64(node, "x").unwrap_or(0.0)
        + parse_svg_attr_f64(node, "dx").unwrap_or(0.0);
    let y = parse_svg_attr_f64(node, "y").unwrap_or(0.0)
        + parse_svg_attr_f64(node, "dy").unwrap_or(0.0);
    let wp = xf.transform_point(Vec2::new(x, y));
    let fs = svg_text_font_style(style, xf, ctx);
    let txt = ctx.dom.collect_text_content(node.id);
    let trimmed = txt.trim();
    if !trimmed.is_empty() && !ctx.viewport.is_degenerate_zero() {
        let _ = ctx.emit_text_run(
            node.id,
            trimmed,
            Vec3::new(wp.x, wp.y, z_layer + TEXT_Z_BIAS),
            fs,
            svg_fill_color(style),
        )?;
    }
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    emit_svg_semantic(
        node,
        SvgCoreTag::Tspan,
        Aabb3D::from_point(Vec3::new(wp.x, wp.y, z_layer)),
        z_layer,
        "Tspan(vux-font)",
        "f_glyph(p; s, w, psi, d)",
        (0, 0),
        (run_start, run_len),
        ctx,
    );
    Ok(())
}

fn compile_svg_textpath_elem(
    node: &DomNode,
    xf: Affine2D,
    style: SvgInheritedStyle,
    defs: &SvgDefsRegistry,
    z_layer: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let run_start = ctx.glyph_runs.len() as u32;
    let txt = ctx.dom.collect_text_content(node.id);
    let trimmed = txt.trim();
    let fs = svg_text_font_style(style, xf, ctx);
    let color = svg_fill_color(style);

    let href = node
        .attr("href")
        .or_else(|| node.attr("xlink:href"))
        .unwrap_or("")
        .trim();
    let path_points = href
        .strip_prefix('#')
        .and_then(|k| defs.id_nodes.get(k).or_else(|| ctx.dom.id_index.get(k)))
        .and_then(|&pid| ctx.dom.get(pid))
        .and_then(|pnode| pnode.attr("d"))
        .map(|d| sample_svg_path_polyline(d, xf))
        .unwrap_or_default();

    let mut aabb_min = Vec3::new(f64::INFINITY, f64::INFINITY, z_layer);
    let mut aabb_max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, z_layer);

    if !trimmed.is_empty() && !ctx.viewport.is_degenerate_zero() {
        if path_points.len() >= 2 {
            // Compute cumulative arc length table along sampled analytical path.
            let mut cum_len = Vec::with_capacity(path_points.len());
            cum_len.push(0.0f64);
            let mut total_len = 0.0f64;
            for win in path_points.windows(2) {
                total_len += (win[1] - win[0]).length();
                cum_len.push(total_len);
            }
            let start_offset = if let Some(so) = node.attr("startoffset") {
                let st = so.trim();
                if let Some(pct) = st.strip_suffix('%') {
                    parse_finite_f64(pct).unwrap_or(0.0).clamp(0.0, 100.0) * 0.01 * total_len
                } else {
                    parse_finite_f64(st).unwrap_or(0.0).max(0.0) * xf.approx_scale()
                }
            } else {
                0.0
            };

            let mut s_cursor = start_offset;
            let mut dummy_diag = Vec::new();
            let mut buf = [0u8; 4];
            for ch in trimmed.chars() {
                let ch_str = ch.encode_utf8(&mut buf);
                let adv = measure_text_advance_f64(ch_str, &fs, &mut dummy_diag)
                    .unwrap_or(0.55 * fs.size_em)
                    .max(0.25 * fs.size_em);
                let sample_s = (s_cursor + 0.5 * adv).clamp(0.0, total_len);
                let (pos, angle) = eval_polyline_at_arclen(&path_points, &cum_len, sample_s);
                let rot = Mat3::from_axis_angle(Vec3::Z, angle)?;
                let tf = Transform3D::from_mat3_translation(
                    &rot,
                    Vec3::new(pos.x, pos.y, z_layer + TEXT_Z_BIAS),
                )?;
                let _ = ctx.emit_text_run_transformed(node.id, ch_str, tf, fs, color)?;
                let p3 = Vec3::new(pos.x, pos.y, z_layer);
                aabb_min = aabb_min.min(p3);
                aabb_max = aabb_max.max(p3 + Vec3::new(adv, fs.size_em, 0.0));
                s_cursor += adv;
            }
        } else {
            // Safe linear fallback when target path is missing or empty.
            let wp = xf.transform_point(Vec2::ZERO);
            let _ = ctx.emit_text_run(
                node.id,
                trimmed,
                Vec3::new(wp.x, wp.y, z_layer + TEXT_Z_BIAS),
                fs,
                color,
            )?;
            aabb_min = Vec3::new(wp.x, wp.y, z_layer);
            aabb_max = Vec3::new(wp.x + fs.size_em, wp.y + fs.size_em, z_layer);
        }
    }

    let aabb = if aabb_min.x.is_finite() {
        Aabb3D {
            min: aabb_min,
            max: aabb_max,
        }
    } else {
        Aabb3D::from_point(Vec3::new(0.0, 0.0, z_layer))
    };
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    emit_svg_semantic(
        node,
        SvgCoreTag::TextPath,
        aabb,
        z_layer,
        "TextPath(gamma(s), T(s), N(s) -> vux-font)",
        "f_glyph(T_path(s)^-1 p)",
        (0, 0),
        (run_start, run_len),
        ctx,
    );
    Ok(())
}

fn sample_svg_path_polyline(d: &str, xf: Affine2D) -> Vec<Vec2> {
    let (segs, _) = parse_svg_path_d(d);
    let mut pts = Vec::new();
    for seg in segs {
        match seg {
            SvgPathSegment::Line { p0, p1 } => {
                if pts.is_empty() {
                    pts.push(xf.transform_point(p0));
                }
                pts.push(xf.transform_point(p1));
            }
            SvgPathSegment::Quad { p0, p1, p2 } => {
                let q = QuadBezier3D::new(
                    Vec3::new(p0.x, p0.y, 0.0),
                    Vec3::new(p1.x, p1.y, 0.0),
                    Vec3::new(p2.x, p2.y, 0.0),
                );
                let steps = 8usize;
                for i in 0..=steps {
                    if i == 0 && !pts.is_empty() {
                        continue;
                    }
                    let t = (i as f64) / (steps as f64);
                    if let Ok(p) = q.evaluate(t) {
                        pts.push(xf.transform_point(Vec2::new(p.x, p.y)));
                    }
                }
            }
            SvgPathSegment::Cubic { p0, p1, p2, p3 } => {
                let c = CubicBezier3D::new(
                    Vec3::new(p0.x, p0.y, 0.0),
                    Vec3::new(p1.x, p1.y, 0.0),
                    Vec3::new(p2.x, p2.y, 0.0),
                    Vec3::new(p3.x, p3.y, 0.0),
                );
                let steps = 10usize;
                for i in 0..=steps {
                    if i == 0 && !pts.is_empty() {
                        continue;
                    }
                    let t = (i as f64) / (steps as f64);
                    if let Ok(p) = c.evaluate(t) {
                        pts.push(xf.transform_point(Vec2::new(p.x, p.y)));
                    }
                }
            }
            SvgPathSegment::RationalArc { p0, p1, p2, w1, .. } => {
                let arc = RationalConicArc3::new(
                    Vec3::new(p0.x, p0.y, 0.0),
                    Vec3::new(p1.x, p1.y, 0.0),
                    Vec3::new(p2.x, p2.y, 0.0),
                    1.0,
                    w1,
                    1.0,
                );
                let steps = 8usize;
                for i in 0..=steps {
                    if i == 0 && !pts.is_empty() {
                        continue;
                    }
                    let t = (i as f64) / (steps as f64);
                    if let Ok(p) = arc.evaluate(t) {
                        pts.push(xf.transform_point(Vec2::new(p.x, p.y)));
                    }
                }
            }
        }
    }
    pts
}

fn eval_polyline_at_arclen(pts: &[Vec2], cum: &[f64], s: f64) -> (Vec2, f64) {
    if pts.len() < 2 {
        return (pts.first().copied().unwrap_or(Vec2::ZERO), 0.0);
    }
    for i in 0..(pts.len() - 1) {
        let s0 = cum[i];
        let s1 = cum[i + 1];
        if s <= s1 || i + 2 == pts.len() {
            let span = s1 - s0;
            let t = if span <= EPS_DENOM {
                0.0
            } else {
                ((s - s0) / span).clamp(0.0, 1.0)
            };
            let pos = pts[i].lerp(pts[i + 1], t);
            let dir = pts[i + 1] - pts[i];
            let angle = if dir.length_sq() <= EPS_DENOM_SQ {
                0.0
            } else {
                atan2_f64(dir.y, dir.x)
            };
            return (pos, angle);
        }
    }
    (pts[pts.len() - 1], 0.0)
}

// ============================================================================
// Subsystem 3: Complete MathML Core Analytical Typesetting (ALL 28 MathCoreTag)
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct MathStyle {
    font_size: f64,
    color: OklchColor,
    display_style: bool,
    phantom: bool,
    script_level: i32,
}

#[derive(Debug, Clone, Copy, Default)]
struct MathMetrics {
    width: f64,
    ascent: f64,
    descent: f64,
}

impl MathMetrics {
    const ZERO: Self = Self {
        width: 0.0,
        ascent: 0.0,
        descent: 0.0,
    };

    #[inline]
    fn height(self) -> f64 {
        self.ascent + self.descent
    }
}

struct MathTableLayout {
    col_widths: Vec<f64>,
    row_ascs: Vec<f64>,
    row_descs: Vec<f64>,
    col_gap: f64,
    row_gap: f64,
}

struct MathPlaceFrame {
    node_id: NodeId,
    x: f64,
    baseline_y: f64,
    z: f64,
    row_ascent: f64,
    row_descent: f64,
}

fn math_elem_children(dom: &DomTree, node_id: NodeId) -> Vec<NodeId> {
    let Some(node) = dom.get(node_id) else {
        return Vec::new();
    };
    node.children
        .iter()
        .copied()
        .filter(|&cid| match dom.get(cid).map(|n| &n.kind) {
            Some(DomNodeKind::MathElement { .. }) | Some(DomNodeKind::Element { .. }) => true,
            Some(DomNodeKind::Text(t)) => !t.trim().is_empty(),
            _ => false,
        })
        .collect()
}

fn compile_math_root(math_node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<(), VuxError> {
    let lbox = ctx.layout_box(math_node.id);
    let css_style = ctx.style(math_node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let display_block = math_node
        .attr("display")
        .is_some_and(|d| d.trim().eq_ignore_ascii_case("block"));
    let root_style = MathStyle {
        font_size: css_style.font_size.max(10.0),
        color: css_style.color,
        display_style: display_block,
        phantom: false,
        script_level: 0,
    };

    // Pass 0: Strictly iterative pre-order style propagation + post-order schedule (zero recursion!).
    let mut math_styles: BTreeMap<NodeId, MathStyle> = BTreeMap::new();
    let mut post_order: Vec<NodeId> = Vec::with_capacity(64);
    let mut work: Vec<(NodeId, MathStyle, bool)> = Vec::with_capacity(64);
    work.push((math_node.id, root_style, false));

    while let Some((nid, st, expanded)) = work.pop() {
        if expanded {
            post_order.push(nid);
            continue;
        }
        let Some(node) = ctx.dom.get(nid) else {
            continue;
        };
        let mut cur_st = st;
        if node.math_tag() == Some(MathCoreTag::Mstyle) {
            apply_mstyle_attrs(node, &mut cur_st);
        }
        if node.math_tag() == Some(MathCoreTag::Mphantom) {
            cur_st.phantom = true;
        }
        if let Some(mc) = node.attr("mathcolor").and_then(parse_css_color) {
            cur_st.color = mc;
        }
        if let Some(ms) = node.attr("mathsize")
            && let Some(sz) = parse_css_length(ms, cur_st.font_size)
            && sz > 0.0
        {
            cur_st.font_size = sz.clamp(4.0, 256.0);
        }

        math_styles.insert(nid, cur_st);
        work.push((nid, cur_st, true));

        let kids = math_elem_children(ctx.dom, nid);
        let mtag = node.math_tag();
        for (idx, &cid) in kids.iter().enumerate().rev() {
            let mut child_st = cur_st;
            match mtag {
                Some(
                    MathCoreTag::Msub
                    | MathCoreTag::Msup
                    | MathCoreTag::Msubsup
                    | MathCoreTag::Munder
                    | MathCoreTag::Mover
                    | MathCoreTag::Munderover
                    | MathCoreTag::Mmultiscripts,
                ) if idx >= 1 => {
                    child_st.script_level = child_st.script_level.saturating_add(1);
                    child_st.font_size = (child_st.font_size * 0.71).max(6.0);
                    child_st.display_style = false;
                }
                Some(MathCoreTag::Mroot) if idx == 1 => {
                    child_st.script_level = child_st.script_level.saturating_add(2);
                    child_st.font_size = (child_st.font_size * 0.58).max(6.0);
                    child_st.display_style = false;
                }
                Some(MathCoreTag::Mfrac) => {
                    if !cur_st.display_style {
                        child_st.font_size = (child_st.font_size * 0.85).max(6.0);
                    }
                    child_st.display_style = false;
                }
                _ => {}
            }
            work.push((cid, child_st, false));
        }
    }

    // Pass 1: Strictly iterative bottom-up metrics measurement (`+Y UP`: ascent above, descent below).
    let mut metrics: BTreeMap<NodeId, MathMetrics> = BTreeMap::new();
    let mut tables: BTreeMap<NodeId, MathTableLayout> = BTreeMap::new();

    for &nid in &post_order {
        let Some(node) = ctx.dom.get(nid) else {
            continue;
        };
        let st = math_styles.get(&nid).copied().unwrap_or(root_style);
        let m = measure_math_node(node, st, &metrics, &mut tables, ctx)?;
        metrics.insert(nid, m);
    }

    let root_m = metrics.get(&math_node.id).copied().unwrap_or(MathMetrics::ZERO);
    let z_base = lbox.front_z() + 0.015;
    let origin_x = if display_block && lbox.width > root_m.width {
        lbox.x + 0.5 * (lbox.width - root_m.width)
    } else {
        lbox.x
    };
    let baseline_y = lbox.y
        + root_m.descent
        + 0.5 * (lbox.height - root_m.height()).max(0.0);

    // Pass 2: Strictly iterative top-down placement & analytical VUX-EQ emission (`+Y UP`).
    let mut place_stack: Vec<MathPlaceFrame> = Vec::with_capacity(64);
    place_stack.push(MathPlaceFrame {
        node_id: math_node.id,
        x: origin_x,
        baseline_y,
        z: z_base,
        row_ascent: root_m.ascent,
        row_descent: root_m.descent,
    });

    while let Some(pf) = place_stack.pop() {
        let Some(node) = ctx.dom.get(pf.node_id) else {
            continue;
        };
        let st = math_styles.get(&pf.node_id).copied().unwrap_or(root_style);
        let m = metrics.get(&pf.node_id).copied().unwrap_or(MathMetrics::ZERO);
        emit_and_schedule_math_node(
            node,
            &pf,
            st,
            m,
            &metrics,
            &tables,
            &mut place_stack,
            ctx,
        )?;
    }

    let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);

    // Update the root `<math>` semantic record with total primitive/glyph ranges & APIs.
    let math_bounds = Aabb3D {
        min: Vec3::new(origin_x, baseline_y - root_m.descent, z_base),
        max: Vec3::new(origin_x + root_m.width, baseline_y + root_m.ascent, z_base + 0.5),
    };
    let boundary_eq = format!(
        "MathRoot(+Y UP, axis={:.2}, W={:.2}, asc={:.2}, desc={:.2})",
        baseline_y + 0.25 * root_style.font_size,
        root_m.width,
        root_m.ascent,
        root_m.descent
    );
    let mut rec = SemanticElementRecord::from_dom_node(
        math_node,
        VuxElementKind::Html(HtmlTag::Math),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: "min(f_glyph_math, f_cap_vinculum, f_spline_stretchy)",
            depth: "z = z_parent + 1.5*dz0",
            kinematics: "Static high-precision analytical mathematical typography",
        },
        (prim_start, prim_len),
        (run_start, run_len),
    );
    rec.bounds_3d = math_bounds;
    rec.text_content = String::from(ctx.dom.collect_text_content(math_node.id).trim());
    let api_outcome = apply_interactive_apis(math_node, ctx)?;
    attach_api_metadata(&mut rec, &api_outcome);
    ctx.emit_semantic_record(rec);

    Ok(())
}

fn apply_mstyle_attrs(node: &DomNode, st: &mut MathStyle) {
    if let Some(ds) = node.attr("displaystyle") {
        if ds.trim().eq_ignore_ascii_case("true") {
            st.display_style = true;
        } else if ds.trim().eq_ignore_ascii_case("false") {
            st.display_style = false;
        }
    }
    if let Some(sl) = node.attr("scriptlevel") {
        let t = sl.trim();
        let delta = if let Some(rest) = t.strip_prefix('+') {
            rest.parse::<i32>().unwrap_or(0)
        } else if let Some(rest) = t.strip_prefix('-') {
            -rest.parse::<i32>().unwrap_or(0)
        } else if let Ok(abs_lvl) = t.parse::<i32>() {
            abs_lvl - st.script_level
        } else {
            0
        };
        let clamped_delta = delta.clamp(-4, 6);
        st.script_level = (st.script_level + clamped_delta).clamp(0, 8);
        if clamped_delta > 0 {
            for _ in 0..clamped_delta {
                st.font_size = (st.font_size * 0.71).max(6.0);
            }
        } else if clamped_delta < 0 {
            for _ in 0..(-clamped_delta) {
                st.font_size = (st.font_size / 0.71).min(96.0);
            }
        }
    }
}

fn math_font_style(st: MathStyle, slant_rad: f64, ctx: &CompileCtx<'_>) -> FontStyle {
    let mut fs = ctx.font_style_from_computed(ctx.style(ctx.dom.root));
    fs.size_em = st.font_size.max(4.0);
    fs.weight = 400;
    fs.slant_rad = slant_rad;
    fs.direction = TextDirection::Ltr;
    fs
}

fn math_measure_text(text: &str, fs: &FontStyle) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let mut dummy_diag = Vec::new();
    measure_text_advance_f64(text, fs, &mut dummy_diag)
        .unwrap_or_else(|_| (text.chars().count() as f64) * fs.size_em * 0.55)
        .max(0.25 * fs.size_em)
}

fn parse_math_linethickness(node: &DomNode, s: f64) -> f64 {
    let Some(raw) = node.attr("linethickness") else {
        return 0.06 * s;
    };
    let t = raw.trim();
    if t.eq_ignore_ascii_case("thin") {
        0.04 * s
    } else if t.eq_ignore_ascii_case("medium") {
        0.06 * s
    } else if t.eq_ignore_ascii_case("thick") {
        0.12 * s
    } else if let Some(v) = parse_css_length(t, s) {
        v.max(0.0)
    } else {
        0.06 * s
    }
}

fn parse_math_span_clamped(node: &DomNode, attr: &str, ctx: &mut CompileCtx<'_>) -> u16 {
    let Some(raw) = node.attr(attr) else {
        return 1;
    };
    let parsed = raw.trim().parse::<u64>().unwrap_or(1);
    if parsed == 0 {
        return 1;
    }
    if parsed > MAX_TABLE_SPAN as u64 {
        ctx.emit_diagnostic(
            VuxWarningCode::DepthCapExceeded,
            node.id,
            parsed as f64,
            MAX_TABLE_SPAN as f64,
        );
        return MAX_TABLE_SPAN;
    }
    parsed as u16
}

fn measure_mrow_children(
    kids: &[NodeId],
    s: f64,
    metrics: &BTreeMap<NodeId, MathMetrics>,
) -> MathMetrics {
    let mut w = 0.0f64;
    let mut asc = 0.72 * s;
    let mut desc = 0.20 * s;
    let gap = 0.06 * s;
    let mut count = 0usize;
    for &cid in kids {
        if let Some(&cm) = metrics.get(&cid) {
            if count > 0 && cm.width > 0.0 {
                w += gap;
            }
            w += cm.width;
            if cm.ascent > asc {
                asc = cm.ascent;
            }
            if cm.descent > desc {
                desc = cm.descent;
            }
            count += 1;
        }
    }
    MathMetrics {
        width: w,
        ascent: asc,
        descent: desc,
    }
}

fn measure_math_node(
    node: &DomNode,
    st: MathStyle,
    metrics: &BTreeMap<NodeId, MathMetrics>,
    tables: &mut BTreeMap<NodeId, MathTableLayout>,
    ctx: &mut CompileCtx<'_>,
) -> Result<MathMetrics, VuxError> {
    let s = st.font_size;
    let kids = math_elem_children(ctx.dom, node.id);

    // Handle root HTML `<math>` element and any `<maction>` fallback identically to MathML containers.
    let mtag = match &node.kind {
        DomNodeKind::MathElement { tag, .. } => *tag,
        DomNodeKind::Element { tag: HtmlTag::Math, .. } => MathCoreTag::Math,
        DomNodeKind::Element { raw_tag, .. } if raw_tag.eq_ignore_ascii_case("maction") => {
            // Render first child of `<maction>`
            return Ok(kids
                .first()
                .and_then(|c| metrics.get(c).copied())
                .unwrap_or(MathMetrics::ZERO));
        }
        DomNodeKind::Text(t) => {
            let trimmed = t.trim();
            if trimmed.is_empty() {
                return Ok(MathMetrics::ZERO);
            }
            let fs = math_font_style(st, 0.0, ctx);
            return Ok(MathMetrics {
                width: math_measure_text(trimmed, &fs),
                ascent: 0.78 * s,
                descent: 0.22 * s,
            });
        }
        _ => return Ok(measure_mrow_children(&kids, s, metrics)),
    };

    let m = match mtag {
        MathCoreTag::Mi => {
            let txt = ctx.dom.collect_text_content(node.id);
            let trimmed = txt.trim();
            let slant = if trimmed.chars().count() == 1 { 0.24 } else { 0.0 };
            let fs = math_font_style(st, slant, ctx);
            MathMetrics {
                width: math_measure_text(trimmed, &fs),
                ascent: 0.78 * s,
                descent: 0.22 * s,
            }
        }
        MathCoreTag::Mn | MathCoreTag::Mtext => {
            let txt = ctx.dom.collect_text_content(node.id);
            let trimmed = txt.trim();
            let fs = math_font_style(st, 0.0, ctx);
            MathMetrics {
                width: math_measure_text(trimmed, &fs),
                ascent: 0.78 * s,
                descent: 0.22 * s,
            }
        }
        MathCoreTag::Ms => {
            let txt = ctx.dom.collect_text_content(node.id);
            let quoted = format!("\"{}\"", txt.trim());
            let fs = math_font_style(st, 0.0, ctx);
            MathMetrics {
                width: math_measure_text(&quoted, &fs),
                ascent: 0.78 * s,
                descent: 0.22 * s,
            }
        }
        MathCoreTag::Mo => {
            let txt = ctx.dom.collect_text_content(node.id);
            let trimmed = txt.trim();
            let fs = math_font_style(st, 0.0, ctx);
            let lspace = node
                .attr("lspace")
                .and_then(|v| parse_css_length(v, s))
                .unwrap_or(0.18 * s)
                .max(0.0);
            let rspace = node
                .attr("rspace")
                .and_then(|v| parse_css_length(v, s))
                .unwrap_or(0.18 * s)
                .max(0.0);
            let glyph_w = math_measure_text(trimmed, &fs);
            MathMetrics {
                width: lspace + glyph_w + rspace,
                ascent: 0.80 * s,
                descent: 0.24 * s,
            }
        }
        MathCoreTag::Mspace => {
            let w = node
                .attr("width")
                .and_then(|v| parse_css_length(v, s))
                .unwrap_or(0.25 * s)
                .max(0.0);
            let h = node
                .attr("height")
                .and_then(|v| parse_css_length(v, s))
                .unwrap_or(0.0)
                .max(0.0);
            let d = node
                .attr("depth")
                .and_then(|v| parse_css_length(v, s))
                .unwrap_or(0.0)
                .max(0.0);
            MathMetrics {
                width: w,
                ascent: h,
                descent: d,
            }
        }
        MathCoreTag::Math
        | MathCoreTag::Mrow
        | MathCoreTag::Mstyle
        | MathCoreTag::Mphantom
        | MathCoreTag::Mtd => measure_mrow_children(&kids, s, metrics),
        MathCoreTag::Merror => {
            let inner = measure_mrow_children(&kids, s, metrics);
            let pad = 0.22 * s;
            MathMetrics {
                width: inner.width + 2.0 * pad,
                ascent: inner.ascent + pad,
                descent: inner.descent + pad,
            }
        }
        MathCoreTag::Mpadded => {
            let mut inner = measure_mrow_children(&kids, s, metrics);
            let lspace = node
                .attr("lspace")
                .and_then(|v| parse_css_length(v, s))
                .unwrap_or(0.0);
            if let Some(w_attr) = node.attr("width") {
                inner.width = apply_mpadded_dim(inner.width, w_attr, s);
            } else {
                inner.width = (inner.width + lspace).max(0.0);
            }
            if let Some(h_attr) = node.attr("height") {
                inner.ascent = apply_mpadded_dim(inner.ascent, h_attr, s);
            }
            if let Some(d_attr) = node.attr("depth") {
                inner.descent = apply_mpadded_dim(inner.descent, d_attr, s);
            }
            inner
        }
        MathCoreTag::Mfrac => {
            if kids.len() != 2 {
                // Arity guard: emit deterministic diagnostic & fall back to safe horizontal row!
                ctx.emit_diagnostic(
                    VuxWarningCode::UnsupportedCssProperty,
                    node.id,
                    kids.len() as f64,
                    2.0,
                );
                measure_mrow_children(&kids, s, metrics)
            } else {
                let num = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let den = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let axis = 0.25 * s;
                let rule_h = parse_math_linethickness(node, s);
                let gap = 0.16 * s;
                MathMetrics {
                    width: num.width.max(den.width) + 0.28 * s,
                    ascent: (axis + 0.5 * rule_h + gap + num.descent + num.ascent).max(0.85 * s),
                    descent: (den.ascent + den.descent + gap + 0.5 * rule_h - axis).max(0.30 * s),
                }
            }
        }
        MathCoreTag::Msqrt => {
            let rad = measure_mrow_children(&kids, s, metrics);
            let hook_w = 0.65 * s;
            let bar_gap = 0.16 * s;
            let bar_t = 0.06 * s;
            MathMetrics {
                width: hook_w + rad.width + 0.14 * s,
                ascent: rad.ascent + bar_gap + bar_t,
                descent: rad.descent.max(0.22 * s),
            }
        }
        MathCoreTag::Mroot => {
            if kids.len() != 2 {
                ctx.emit_diagnostic(
                    VuxWarningCode::UnsupportedCssProperty,
                    node.id,
                    kids.len() as f64,
                    2.0,
                );
                let rad = measure_mrow_children(&kids, s, metrics);
                MathMetrics {
                    width: 0.65 * s + rad.width + 0.14 * s,
                    ascent: rad.ascent + 0.22 * s,
                    descent: rad.descent.max(0.22 * s),
                }
            } else {
                let base = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let idx = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let idx_w = idx.width.max(0.32 * s);
                let hook_w = 0.55 * s;
                MathMetrics {
                    width: idx_w + hook_w + base.width + 0.14 * s,
                    ascent: (base.ascent + 0.22 * s).max(0.38 * s + idx.ascent),
                    descent: base.descent.max(0.22 * s),
                }
            }
        }
        MathCoreTag::Msub => {
            if kids.len() != 2 {
                ctx.emit_diagnostic(
                    VuxWarningCode::UnsupportedCssProperty,
                    node.id,
                    kids.len() as f64,
                    2.0,
                );
                measure_mrow_children(&kids, s, metrics)
            } else {
                let base = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let sub = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let shift_y = -0.24 * s;
                MathMetrics {
                    width: base.width + sub.width,
                    ascent: base.ascent.max(shift_y + sub.ascent),
                    descent: base.descent.max(-shift_y + sub.descent),
                }
            }
        }
        MathCoreTag::Msup => {
            if kids.len() != 2 {
                ctx.emit_diagnostic(
                    VuxWarningCode::UnsupportedCssProperty,
                    node.id,
                    kids.len() as f64,
                    2.0,
                );
                measure_mrow_children(&kids, s, metrics)
            } else {
                let base = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let sup = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let shift_y = (0.38 * s).max(base.ascent - 0.35 * s);
                MathMetrics {
                    width: base.width + sup.width,
                    ascent: base.ascent.max(shift_y + sup.ascent),
                    descent: base.descent,
                }
            }
        }
        MathCoreTag::Msubsup => {
            if kids.len() != 3 {
                ctx.emit_diagnostic(
                    VuxWarningCode::UnsupportedCssProperty,
                    node.id,
                    kids.len() as f64,
                    3.0,
                );
                measure_mrow_children(&kids, s, metrics)
            } else {
                let base = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let sub = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let sup = metrics.get(&kids[2]).copied().unwrap_or(MathMetrics::ZERO);
                let (sub_y, sup_y) = compute_subsup_shifts(s, base, sub, sup);
                MathMetrics {
                    width: base.width + sub.width.max(sup.width),
                    ascent: base.ascent.max(sup_y + sup.ascent),
                    descent: base.descent.max(-sub_y + sub.descent),
                }
            }
        }
        MathCoreTag::Munder => {
            if kids.len() != 2 {
                ctx.emit_diagnostic(
                    VuxWarningCode::UnsupportedCssProperty,
                    node.id,
                    kids.len() as f64,
                    2.0,
                );
                measure_mrow_children(&kids, s, metrics)
            } else {
                let base = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let under = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                MathMetrics {
                    width: base.width.max(under.width),
                    ascent: base.ascent,
                    descent: base.descent + 0.14 * s + under.height(),
                }
            }
        }
        MathCoreTag::Mover => {
            if kids.len() != 2 {
                ctx.emit_diagnostic(
                    VuxWarningCode::UnsupportedCssProperty,
                    node.id,
                    kids.len() as f64,
                    2.0,
                );
                measure_mrow_children(&kids, s, metrics)
            } else {
                let base = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let over = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                MathMetrics {
                    width: base.width.max(over.width),
                    ascent: base.ascent + 0.14 * s + over.height(),
                    descent: base.descent,
                }
            }
        }
        MathCoreTag::Munderover => {
            if kids.len() != 3 {
                ctx.emit_diagnostic(
                    VuxWarningCode::UnsupportedCssProperty,
                    node.id,
                    kids.len() as f64,
                    3.0,
                );
                measure_mrow_children(&kids, s, metrics)
            } else {
                let base = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let under = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let over = metrics.get(&kids[2]).copied().unwrap_or(MathMetrics::ZERO);
                MathMetrics {
                    width: base.width.max(under.width).max(over.width),
                    ascent: base.ascent + 0.14 * s + over.height(),
                    descent: base.descent + 0.14 * s + under.height(),
                }
            }
        }
        MathCoreTag::Mmultiscripts => {
            let (base_opt, post_pairs, pre_pairs) = partition_multiscripts(ctx.dom, &kids);
            let base = base_opt
                .and_then(|id| metrics.get(&id).copied())
                .unwrap_or(MathMetrics::ZERO);
            let mut total_w = base.width;
            let mut asc = base.ascent;
            let mut desc = base.descent;
            for (sub_o, sup_o) in pre_pairs.iter().chain(post_pairs.iter()) {
                let sm = sub_o
                    .and_then(|id| metrics.get(&id).copied())
                    .unwrap_or(MathMetrics::ZERO);
                let pm = sup_o
                    .and_then(|id| metrics.get(&id).copied())
                    .unwrap_or(MathMetrics::ZERO);
                let (sub_y, sup_y) = compute_subsup_shifts(s, base, sm, pm);
                total_w += sm.width.max(pm.width);
                asc = asc.max(sup_y + pm.ascent);
                desc = desc.max(-sub_y + sm.descent);
            }
            MathMetrics {
                width: total_w,
                ascent: asc,
                descent: desc,
            }
        }
        MathCoreTag::Mprescripts | MathCoreTag::Annotation => MathMetrics::ZERO,
        MathCoreTag::Semantics => kids
            .iter()
            .copied()
            .find(|&cid| {
                ctx.dom
                    .get(cid)
                    .is_some_and(|c| c.math_tag() != Some(MathCoreTag::Annotation))
            })
            .and_then(|cid| metrics.get(&cid).copied())
            .unwrap_or(MathMetrics::ZERO),
        MathCoreTag::Mtr => {
            let mut w = 0.0f64;
            let mut asc = 0.72 * s;
            let mut desc = 0.22 * s;
            for &cid in &kids {
                if let Some(&cm) = metrics.get(&cid) {
                    w += cm.width + 0.45 * s;
                    asc = asc.max(cm.ascent);
                    desc = desc.max(cm.descent);
                }
            }
            MathMetrics {
                width: w,
                ascent: asc,
                descent: desc,
            }
        }
        MathCoreTag::Mtable => {
            let row_ids: Vec<NodeId> = kids
                .iter()
                .copied()
                .filter(|&cid| {
                    ctx.dom
                        .get(cid)
                        .is_some_and(|c| c.math_tag() == Some(MathCoreTag::Mtr))
                })
                .collect();
            let col_gap = 0.50 * s;
            let row_gap = 0.30 * s;

            // Validate spans on every `<mtd>` (clamped strictly to MAX_TABLE_SPAN!) and compute grid sizes.
            let mut max_cols = 0usize;
            for &rid in &row_ids {
                let cells = math_elem_children(ctx.dom, rid);
                for &cell_id in &cells {
                    if let Some(cnode) = ctx.dom.get(cell_id) {
                        let _ = parse_math_span_clamped(cnode, "columnspan", ctx);
                        let _ = parse_math_span_clamped(cnode, "rowspan", ctx);
                    }
                }
                if cells.len() > max_cols {
                    max_cols = cells.len();
                }
            }
            // Clamp column vector size to actual cell count (immune to columnspan=999999 OOM bombs!).
            let num_cols = max_cols.max(1);
            let mut col_widths = vec![0.4 * s; num_cols];
            let mut row_ascs = Vec::with_capacity(row_ids.len());
            let mut row_descs = Vec::with_capacity(row_ids.len());

            for &rid in &row_ids {
                let cells = math_elem_children(ctx.dom, rid);
                let mut r_asc = 0.72 * s;
                let mut r_desc = 0.22 * s;
                for (cidx, &cell_id) in cells.iter().enumerate() {
                    if cidx < num_cols
                        && let Some(&cm) = metrics.get(&cell_id)
                    {
                        if cm.width > col_widths[cidx] {
                            col_widths[cidx] = cm.width;
                        }
                        if cm.ascent > r_asc {
                            r_asc = cm.ascent;
                        }
                        if cm.descent > r_desc {
                            r_desc = cm.descent;
                        }
                    }
                }
                row_ascs.push(r_asc);
                row_descs.push(r_desc);
            }

            let total_w = col_widths.iter().sum::<f64>()
                + col_gap * (num_cols.saturating_sub(1) as f64);
            let total_h: f64 = row_ascs
                .iter()
                .zip(row_descs.iter())
                .map(|(a, d)| a + d)
                .sum::<f64>()
                + row_gap * (row_ids.len().saturating_sub(1) as f64);
            let axis = 0.25 * s;

            tables.insert(
                node.id,
                MathTableLayout {
                    col_widths,
                    row_ascs,
                    row_descs,
                    col_gap,
                    row_gap,
                },
            );

            MathMetrics {
                width: total_w,
                ascent: (0.5 * total_h + axis).max(0.8 * s),
                descent: (0.5 * total_h - axis).max(0.22 * s),
            }
        }
    };
    Ok(m)
}

fn apply_mpadded_dim(base: f64, raw: &str, s: f64) -> f64 {
    let t = raw.trim();
    if let Some(rest) = t.strip_prefix('+') {
        (base + parse_css_length(rest, s).unwrap_or(0.0)).max(0.0)
    } else if let Some(rest) = t.strip_prefix('-') {
        (base - parse_css_length(rest, s).unwrap_or(0.0)).max(0.0)
    } else {
        parse_css_length(t, s).unwrap_or(base).max(0.0)
    }
}

fn compute_subsup_shifts(
    s: f64,
    base: MathMetrics,
    sub: MathMetrics,
    sup: MathMetrics,
) -> (f64, f64) {
    let mut sub_y = -0.25 * s;
    let mut sup_y = (0.42 * s).max(base.ascent - 0.32 * s);
    let min_clearance = 0.12 * s;
    let sub_top = sub_y + sub.ascent;
    let sup_bot = sup_y - sup.descent;
    let gap = sup_bot - sub_top;
    if gap < min_clearance {
        let push = 0.5 * (min_clearance - gap);
        sup_y += push;
        sub_y -= push;
    }
    (sub_y, sup_y)
}

type ScriptPairList = Vec<(Option<NodeId>, Option<NodeId>)>;

fn partition_multiscripts(
    dom: &DomTree,
    kids: &[NodeId],
) -> (Option<NodeId>, ScriptPairList, ScriptPairList) {
    if kids.is_empty() {
        return (None, Vec::new(), Vec::new());
    }
    let base = Some(kids[0]);
    let mut post_nodes = Vec::new();
    let mut pre_nodes = Vec::new();
    let mut in_pre = false;
    for &cid in &kids[1..] {
        if dom
            .get(cid)
            .is_some_and(|n| n.math_tag() == Some(MathCoreTag::Mprescripts))
        {
            in_pre = true;
            continue;
        }
        if in_pre {
            pre_nodes.push(cid);
        } else {
            post_nodes.push(cid);
        }
    }
    let pair_up = |nodes: &[NodeId]| -> ScriptPairList {
        let mut pairs = Vec::new();
        let mut i = 0;
        while i < nodes.len() {
            let sub = Some(nodes[i]);
            let sup = nodes.get(i + 1).copied();
            pairs.push((sub, sup));
            i += 2;
        }
        pairs
    };
    (base, pair_up(&post_nodes), pair_up(&pre_nodes))
}

#[allow(clippy::too_many_arguments)]
fn emit_and_schedule_math_node(
    node: &DomNode,
    pf: &MathPlaceFrame,
    st: MathStyle,
    m: MathMetrics,
    metrics: &BTreeMap<NodeId, MathMetrics>,
    tables: &BTreeMap<NodeId, MathTableLayout>,
    place_stack: &mut Vec<MathPlaceFrame>,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let s = st.font_size;
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let kids = math_elem_children(ctx.dom, node.id);

    let mtag_opt = match &node.kind {
        DomNodeKind::MathElement { tag, .. } => Some(*tag),
        DomNodeKind::Element { tag: HtmlTag::Math, .. } => Some(MathCoreTag::Math),
        DomNodeKind::Element { raw_tag, .. } if raw_tag.eq_ignore_ascii_case("maction") => {
            if let Some(&first_kid) = kids.first() {
                place_stack.push(MathPlaceFrame {
                    node_id: first_kid,
                    x: pf.x,
                    baseline_y: pf.baseline_y,
                    z: pf.z + 0.001,
                    row_ascent: pf.row_ascent,
                    row_descent: pf.row_descent,
                });
            }
            return Ok(());
        }
        DomNodeKind::Text(t) => {
            let trimmed = t.trim();
            if !st.phantom && !trimmed.is_empty() && !ctx.viewport.is_degenerate_zero() {
                let fs = math_font_style(st, 0.0, ctx);
                let _ = ctx.emit_text_run(
                    node.id,
                    trimmed,
                    Vec3::new(pf.x, pf.baseline_y, pf.z + TEXT_Z_BIAS),
                    fs,
                    st.color,
                )?;
            }
            return Ok(());
        }
        _ => None,
    };

    let Some(mtag) = mtag_opt else {
        return Ok(());
    };

    let boundary_eq: &str;
    let mut sdf_eq: &str = "f_glyph_math(p; s, psi)";
    let mut extra_annotation: Option<String> = None;
    let mut extra_arity_note: Option<String> = None;

    match mtag {
        MathCoreTag::Mi => {
            boundary_eq = "Mi(italic single-char / upright multi-char vux-font)";
            let txt = ctx.dom.collect_text_content(node.id);
            let trimmed = txt.trim();
            let slant = if trimmed.chars().count() == 1 { 0.24 } else { 0.0 };
            if !st.phantom && !trimmed.is_empty() && !ctx.viewport.is_degenerate_zero() {
                let fs = math_font_style(st, slant, ctx);
                let _ = ctx.emit_text_run(
                    node.id,
                    trimmed,
                    Vec3::new(pf.x, pf.baseline_y, pf.z + TEXT_Z_BIAS),
                    fs,
                    st.color,
                )?;
            }
        }
        MathCoreTag::Mn | MathCoreTag::Mtext => {
            boundary_eq = "Mn/Mtext(upright vux-font)";
            let txt = ctx.dom.collect_text_content(node.id);
            let trimmed = txt.trim();
            if !st.phantom && !trimmed.is_empty() && !ctx.viewport.is_degenerate_zero() {
                let fs = math_font_style(st, 0.0, ctx);
                let _ = ctx.emit_text_run(
                    node.id,
                    trimmed,
                    Vec3::new(pf.x, pf.baseline_y, pf.z + TEXT_Z_BIAS),
                    fs,
                    st.color,
                )?;
            }
        }
        MathCoreTag::Ms => {
            boundary_eq = "Ms(quoted literal vux-font)";
            let txt = ctx.dom.collect_text_content(node.id);
            let quoted = format!("\"{}\"", txt.trim());
            if !st.phantom && !ctx.viewport.is_degenerate_zero() {
                let fs = math_font_style(st, 0.0, ctx);
                let _ = ctx.emit_text_run(
                    node.id,
                    &quoted,
                    Vec3::new(pf.x, pf.baseline_y, pf.z + TEXT_Z_BIAS),
                    fs,
                    st.color,
                )?;
            }
        }
        MathCoreTag::Mo => {
            boundary_eq = "Mo(operator + analytical stretchy CubicBezier3/Line3 splines)";
            sdf_eq = "min(f_glyph_op, f_spline_stretchy)";
            let txt = ctx.dom.collect_text_content(node.id);
            let trimmed = txt.trim();
            let lspace = node
                .attr("lspace")
                .and_then(|v| parse_css_length(v, s))
                .unwrap_or(0.18 * s)
                .max(0.0);
            let force_stretch = node
                .attr("stretchy")
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"));
            let row_h = pf.row_ascent + pf.row_descent;
            let should_stretch = is_stretchy_math_operator(trimmed)
                && (force_stretch || row_h > 1.35 * s);

            if !st.phantom && !trimmed.is_empty() && !ctx.viewport.is_degenerate_zero() {
                if should_stretch {
                    emit_stretchy_operator(
                        node.id,
                        trimmed,
                        pf.x + lspace,
                        (m.width - 2.0 * lspace).max(0.35 * s),
                        pf.baseline_y - pf.row_descent,
                        pf.baseline_y + pf.row_ascent,
                        pf.z + TEXT_Z_BIAS,
                        s,
                        st.color,
                        ctx,
                    )?;
                } else {
                    let fs = math_font_style(st, 0.0, ctx);
                    let _ = ctx.emit_text_run(
                        node.id,
                        trimmed,
                        Vec3::new(pf.x + lspace, pf.baseline_y, pf.z + TEXT_Z_BIAS),
                        fs,
                        st.color,
                    )?;
                }
            }
        }
        MathCoreTag::Mspace => {
            boundary_eq = "Mspace(width, height, depth; zero primitives)";
            sdf_eq = "empty";
        }
        MathCoreTag::Math | MathCoreTag::Mrow | MathCoreTag::Mstyle | MathCoreTag::Mtd => {
            boundary_eq = "Mrow/Mstyle/Mtd(horizontal +Y UP baseline row)";
            schedule_horizontal_row(&kids, pf.x, pf.baseline_y, pf.z + 0.001, s, m, metrics, place_stack);
        }
        MathCoreTag::Mphantom => {
            boundary_eq = "Mphantom(invisible layout box; 0 emitted primitives)";
            sdf_eq = "empty (phantom)";
            // Children carry `st.phantom == true`, advancing layout & semantic AST with 0 primitives!
            schedule_horizontal_row(&kids, pf.x, pf.baseline_y, pf.z + 0.001, s, m, metrics, place_stack);
        }
        MathCoreTag::Merror => {
            boundary_eq = "Merror(red OKLCH ExtrudedRoundedRect error frame)";
            sdf_eq = "f_slab_error(p - c)";
            let pad = 0.22 * s;
            if !st.phantom && !ctx.viewport.is_degenerate_zero() {
                let err_fill = OklchColor::new(0.58, 0.22, 0.45, 0.16);
                let err_stroke = OklchColor::new(0.62, 0.24, 0.45, 1.0);
                let mat = CompileCtx::solid_material(err_fill, err_stroke, 1.5, 0.25);
                let center = Vec3::new(
                    pf.x + 0.5 * m.width,
                    pf.baseline_y + 0.5 * (m.ascent - m.descent),
                    pf.z,
                );
                let _ = ctx.emit_extruded_rounded_rect(
                    node.id,
                    center,
                    [0.5 * m.width, 0.5 * m.height()],
                    (0.18 * s).min(0.5 * m.width).min(0.5 * m.height()),
                    0.3,
                    0.0,
                    Transform3D::IDENTITY,
                    mat,
                )?;
            }
            schedule_horizontal_row(
                &kids,
                pf.x + pad,
                pf.baseline_y,
                pf.z + 0.005,
                s,
                m,
                metrics,
                place_stack,
            );
        }
        MathCoreTag::Mpadded => {
            boundary_eq = "Mpadded(explicit width/height/depth/lspace/voffset)";
            let lspace = node
                .attr("lspace")
                .and_then(|v| parse_css_length(v, s))
                .unwrap_or(0.0);
            let voffset = node
                .attr("voffset")
                .and_then(|v| parse_css_length(v, s))
                .unwrap_or(0.0);
            schedule_horizontal_row(
                &kids,
                pf.x + lspace,
                pf.baseline_y + voffset,
                pf.z + 0.001,
                s,
                m,
                metrics,
                place_stack,
            );
        }
        MathCoreTag::Mfrac => {
            boundary_eq = "Mfrac(num at +Y, vinculum Capsule at y_axis, den at -Y)";
            sdf_eq = "min(f_num(+Y), f_cap_bar(y_axis), f_den(-Y))";
            if kids.len() != 2 {
                extra_arity_note = Some(format!("arity-fallback-got-{}", kids.len()));
                schedule_horizontal_row(
                    &kids,
                    pf.x,
                    pf.baseline_y,
                    pf.z + 0.001,
                    s,
                    m,
                    metrics,
                    place_stack,
                );
            } else {
                let num_id = kids[0];
                let den_id = kids[1];
                let num_m = metrics.get(&num_id).copied().unwrap_or(MathMetrics::ZERO);
                let den_m = metrics.get(&den_id).copied().unwrap_or(MathMetrics::ZERO);
                let axis = 0.25 * s;
                let rule_h = parse_math_linethickness(node, s);
                let gap = 0.16 * s;
                let y_bar = pf.baseline_y + axis;

                // +Y UP exact analytical fraction placement: y_num > y_bar > y_den!
                let y_num = y_bar + 0.5 * rule_h + gap + num_m.descent;
                let y_den = y_bar - 0.5 * rule_h - gap - den_m.ascent;
                let x_num = pf.x + 0.5 * (m.width - num_m.width);
                let x_den = pf.x + 0.5 * (m.width - den_m.width);

                if !st.phantom && rule_h > EPS_DENOM && !ctx.viewport.is_degenerate_zero() {
                    let bar_pad = 0.08 * s;
                    let a = Vec3::new(pf.x + bar_pad, y_bar, pf.z + TEXT_Z_BIAS);
                    let b = Vec3::new((pf.x + m.width - bar_pad).max(a.x + 1.0), y_bar, pf.z + TEXT_Z_BIAS);
                    let mat = CompileCtx::solid_material(st.color, st.color, rule_h, 0.0);
                    let _ = ctx.emit_capsule(node.id, a, b, 0.5 * rule_h, mat)?;
                }

                // Push denominator then numerator (LIFO -> numerator processed first).
                place_stack.push(MathPlaceFrame {
                    node_id: den_id,
                    x: x_den,
                    baseline_y: y_den,
                    z: pf.z + 0.002,
                    row_ascent: den_m.ascent,
                    row_descent: den_m.descent,
                });
                place_stack.push(MathPlaceFrame {
                    node_id: num_id,
                    x: x_num,
                    baseline_y: y_num,
                    z: pf.z + 0.002,
                    row_ascent: num_m.ascent,
                    row_descent: num_m.descent,
                });
            }
        }
        MathCoreTag::Msqrt => {
            boundary_eq = "Msqrt(analytical radical sign polyline + horizontal vinculum)";
            sdf_eq = "min(f_cap_hook, f_cap_down, f_cap_up, f_cap_vinculum)";
            let rad_m = measure_mrow_children(&kids, s, metrics);
            let hook_w = 0.65 * s;
            let y_top = pf.baseline_y + rad_m.ascent + 0.16 * s;
            let y_bot = pf.baseline_y - rad_m.descent;
            if !st.phantom && !ctx.viewport.is_degenerate_zero() {
                emit_radical_sign(
                    node.id,
                    pf.x,
                    hook_w,
                    rad_m.width + 0.10 * s,
                    y_bot,
                    y_top,
                    pf.z + TEXT_Z_BIAS,
                    s,
                    st.color,
                    ctx,
                )?;
            }
            schedule_horizontal_row(
                &kids,
                pf.x + hook_w,
                pf.baseline_y,
                pf.z + 0.002,
                s,
                rad_m,
                metrics,
                place_stack,
            );
        }
        MathCoreTag::Mroot => {
            boundary_eq = "Mroot(analytical radical sign + upper-left scaled root index)";
            sdf_eq = "min(f_radical_polyline, f_index_upper_left)";
            if kids.len() != 2 {
                extra_arity_note = Some(format!("mroot-fallback-got-{}", kids.len()));
                let rad_m = measure_mrow_children(&kids, s, metrics);
                let hook_w = 0.65 * s;
                let y_top = pf.baseline_y + rad_m.ascent + 0.16 * s;
                let y_bot = pf.baseline_y - rad_m.descent;
                if !st.phantom && !ctx.viewport.is_degenerate_zero() {
                    emit_radical_sign(
                        node.id,
                        pf.x,
                        hook_w,
                        rad_m.width + 0.10 * s,
                        y_bot,
                        y_top,
                        pf.z + TEXT_Z_BIAS,
                        s,
                        st.color,
                        ctx,
                    )?;
                }
                schedule_horizontal_row(
                    &kids,
                    pf.x + hook_w,
                    pf.baseline_y,
                    pf.z + 0.002,
                    s,
                    rad_m,
                    metrics,
                    place_stack,
                );
            } else {
                let base_id = kids[0];
                let idx_id = kids[1];
                let base_m = metrics.get(&base_id).copied().unwrap_or(MathMetrics::ZERO);
                let idx_m = metrics.get(&idx_id).copied().unwrap_or(MathMetrics::ZERO);
                let idx_w = idx_m.width.max(0.32 * s);
                let hook_w = 0.55 * s;
                let x_rad = pf.x + idx_w;
                let y_top = pf.baseline_y + base_m.ascent + 0.16 * s;
                let y_bot = pf.baseline_y - base_m.descent;

                if !st.phantom && !ctx.viewport.is_degenerate_zero() {
                    emit_radical_sign(
                        node.id,
                        x_rad,
                        hook_w,
                        base_m.width + 0.10 * s,
                        y_bot,
                        y_top,
                        pf.z + TEXT_Z_BIAS,
                        s,
                        st.color,
                        ctx,
                    )?;
                }
                // Place radicand base & upper-left index expression (+Y UP!)
                place_stack.push(MathPlaceFrame {
                    node_id: base_id,
                    x: x_rad + hook_w,
                    baseline_y: pf.baseline_y,
                    z: pf.z + 0.002,
                    row_ascent: base_m.ascent,
                    row_descent: base_m.descent,
                });
                place_stack.push(MathPlaceFrame {
                    node_id: idx_id,
                    x: pf.x + 0.05 * s,
                    baseline_y: pf.baseline_y + 0.38 * s,
                    z: pf.z + 0.002,
                    row_ascent: idx_m.ascent,
                    row_descent: idx_m.descent,
                });
            }
        }
        MathCoreTag::Msub => {
            boundary_eq = "Msub(base + subscript at dy = -0.24*s in +Y UP)";
            if kids.len() != 2 {
                extra_arity_note = Some(format!("msub-fallback-got-{}", kids.len()));
                schedule_horizontal_row(&kids, pf.x, pf.baseline_y, pf.z + 0.001, s, m, metrics, place_stack);
            } else {
                let base_m = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let sub_m = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                place_stack.push(MathPlaceFrame {
                    node_id: kids[1],
                    x: pf.x + base_m.width,
                    baseline_y: pf.baseline_y - 0.24 * s,
                    z: pf.z + 0.002,
                    row_ascent: sub_m.ascent,
                    row_descent: sub_m.descent,
                });
                place_stack.push(MathPlaceFrame {
                    node_id: kids[0],
                    x: pf.x,
                    baseline_y: pf.baseline_y,
                    z: pf.z + 0.001,
                    row_ascent: base_m.ascent,
                    row_descent: base_m.descent,
                });
            }
        }
        MathCoreTag::Msup => {
            boundary_eq = "Msup(base + superscript at dy = +0.38*s in +Y UP)";
            if kids.len() != 2 {
                extra_arity_note = Some(format!("msup-fallback-got-{}", kids.len()));
                schedule_horizontal_row(&kids, pf.x, pf.baseline_y, pf.z + 0.001, s, m, metrics, place_stack);
            } else {
                let base_m = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let sup_m = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let shift_y = (0.38 * s).max(base_m.ascent - 0.35 * s);
                place_stack.push(MathPlaceFrame {
                    node_id: kids[1],
                    x: pf.x + base_m.width,
                    baseline_y: pf.baseline_y + shift_y,
                    z: pf.z + 0.002,
                    row_ascent: sup_m.ascent,
                    row_descent: sup_m.descent,
                });
                place_stack.push(MathPlaceFrame {
                    node_id: kids[0],
                    x: pf.x,
                    baseline_y: pf.baseline_y,
                    z: pf.z + 0.001,
                    row_ascent: base_m.ascent,
                    row_descent: base_m.descent,
                });
            }
        }
        MathCoreTag::Msubsup => {
            boundary_eq = "Msubsup(base + aligned sub/sup with >= 0.12*s clearance)";
            if kids.len() != 3 {
                extra_arity_note = Some(format!("msubsup-fallback-got-{}", kids.len()));
                schedule_horizontal_row(&kids, pf.x, pf.baseline_y, pf.z + 0.001, s, m, metrics, place_stack);
            } else {
                let base_m = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let sub_m = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let sup_m = metrics.get(&kids[2]).copied().unwrap_or(MathMetrics::ZERO);
                let (sub_y, sup_y) = compute_subsup_shifts(s, base_m, sub_m, sup_m);
                place_stack.push(MathPlaceFrame {
                    node_id: kids[2],
                    x: pf.x + base_m.width,
                    baseline_y: pf.baseline_y + sup_y,
                    z: pf.z + 0.002,
                    row_ascent: sup_m.ascent,
                    row_descent: sup_m.descent,
                });
                place_stack.push(MathPlaceFrame {
                    node_id: kids[1],
                    x: pf.x + base_m.width,
                    baseline_y: pf.baseline_y + sub_y,
                    z: pf.z + 0.002,
                    row_ascent: sub_m.ascent,
                    row_descent: sub_m.descent,
                });
                place_stack.push(MathPlaceFrame {
                    node_id: kids[0],
                    x: pf.x,
                    baseline_y: pf.baseline_y,
                    z: pf.z + 0.001,
                    row_ascent: base_m.ascent,
                    row_descent: base_m.descent,
                });
            }
        }
        MathCoreTag::Munder => {
            boundary_eq = "Munder(base + centered underscript below -Y)";
            if kids.len() != 2 {
                extra_arity_note = Some(format!("munder-fallback-got-{}", kids.len()));
                schedule_horizontal_row(&kids, pf.x, pf.baseline_y, pf.z + 0.001, s, m, metrics, place_stack);
            } else {
                let base_m = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let under_m = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let y_under = pf.baseline_y - base_m.descent - 0.14 * s - under_m.ascent;
                place_stack.push(MathPlaceFrame {
                    node_id: kids[1],
                    x: pf.x + 0.5 * (m.width - under_m.width),
                    baseline_y: y_under,
                    z: pf.z + 0.002,
                    row_ascent: under_m.ascent,
                    row_descent: under_m.descent,
                });
                place_stack.push(MathPlaceFrame {
                    node_id: kids[0],
                    x: pf.x + 0.5 * (m.width - base_m.width),
                    baseline_y: pf.baseline_y,
                    z: pf.z + 0.001,
                    row_ascent: base_m.ascent,
                    row_descent: base_m.descent,
                });
            }
        }
        MathCoreTag::Mover => {
            boundary_eq = "Mover(base + centered overscript above +Y)";
            if kids.len() != 2 {
                extra_arity_note = Some(format!("mover-fallback-got-{}", kids.len()));
                schedule_horizontal_row(&kids, pf.x, pf.baseline_y, pf.z + 0.001, s, m, metrics, place_stack);
            } else {
                let base_m = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let over_m = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let y_over = pf.baseline_y + base_m.ascent + 0.14 * s + over_m.descent;
                place_stack.push(MathPlaceFrame {
                    node_id: kids[1],
                    x: pf.x + 0.5 * (m.width - over_m.width),
                    baseline_y: y_over,
                    z: pf.z + 0.002,
                    row_ascent: over_m.ascent,
                    row_descent: over_m.descent,
                });
                place_stack.push(MathPlaceFrame {
                    node_id: kids[0],
                    x: pf.x + 0.5 * (m.width - base_m.width),
                    baseline_y: pf.baseline_y,
                    z: pf.z + 0.001,
                    row_ascent: base_m.ascent,
                    row_descent: base_m.descent,
                });
            }
        }
        MathCoreTag::Munderover => {
            boundary_eq = "Munderover(base + centered lower/upper limits)";
            if kids.len() != 3 {
                extra_arity_note = Some(format!("munderover-fallback-got-{}", kids.len()));
                schedule_horizontal_row(&kids, pf.x, pf.baseline_y, pf.z + 0.001, s, m, metrics, place_stack);
            } else {
                let base_m = metrics.get(&kids[0]).copied().unwrap_or(MathMetrics::ZERO);
                let under_m = metrics.get(&kids[1]).copied().unwrap_or(MathMetrics::ZERO);
                let over_m = metrics.get(&kids[2]).copied().unwrap_or(MathMetrics::ZERO);
                let y_under = pf.baseline_y - base_m.descent - 0.14 * s - under_m.ascent;
                let y_over = pf.baseline_y + base_m.ascent + 0.14 * s + over_m.descent;
                place_stack.push(MathPlaceFrame {
                    node_id: kids[2],
                    x: pf.x + 0.5 * (m.width - over_m.width),
                    baseline_y: y_over,
                    z: pf.z + 0.002,
                    row_ascent: over_m.ascent,
                    row_descent: over_m.descent,
                });
                place_stack.push(MathPlaceFrame {
                    node_id: kids[1],
                    x: pf.x + 0.5 * (m.width - under_m.width),
                    baseline_y: y_under,
                    z: pf.z + 0.002,
                    row_ascent: under_m.ascent,
                    row_descent: under_m.descent,
                });
                place_stack.push(MathPlaceFrame {
                    node_id: kids[0],
                    x: pf.x + 0.5 * (m.width - base_m.width),
                    baseline_y: pf.baseline_y,
                    z: pf.z + 0.001,
                    row_ascent: base_m.ascent,
                    row_descent: base_m.descent,
                });
            }
        }
        MathCoreTag::Mmultiscripts => {
            boundary_eq = "Mmultiscripts(pre-script pairs + base + post-script pairs)";
            let (base_opt, post_pairs, pre_pairs) = partition_multiscripts(ctx.dom, &kids);
            let base_m = base_opt
                .and_then(|id| metrics.get(&id).copied())
                .unwrap_or(MathMetrics::ZERO);

            // Emit semantic record for any `<mprescripts>` marker child directly.
            for &cid in &kids {
                if let Some(cn) = ctx.dom.get(cid)
                    && cn.math_tag() == Some(MathCoreTag::Mprescripts)
                {
                    place_stack.push(MathPlaceFrame {
                        node_id: cid,
                        x: pf.x,
                        baseline_y: pf.baseline_y,
                        z: pf.z,
                        row_ascent: 0.0,
                        row_descent: 0.0,
                    });
                }
            }

            let mut cur_x = pf.x;
            let mut scheduled: Vec<MathPlaceFrame> = Vec::new();
            for &(sub_o, sup_o) in &pre_pairs {
                let sm = sub_o
                    .and_then(|id| metrics.get(&id).copied())
                    .unwrap_or(MathMetrics::ZERO);
                let pm = sup_o
                    .and_then(|id| metrics.get(&id).copied())
                    .unwrap_or(MathMetrics::ZERO);
                let col_w = sm.width.max(pm.width);
                let (sub_y, sup_y) = compute_subsup_shifts(s, base_m, sm, pm);
                if let Some(sid) = sub_o {
                    scheduled.push(MathPlaceFrame {
                        node_id: sid,
                        x: cur_x + (col_w - sm.width),
                        baseline_y: pf.baseline_y + sub_y,
                        z: pf.z + 0.002,
                        row_ascent: sm.ascent,
                        row_descent: sm.descent,
                    });
                }
                if let Some(pid) = sup_o {
                    scheduled.push(MathPlaceFrame {
                        node_id: pid,
                        x: cur_x + (col_w - pm.width),
                        baseline_y: pf.baseline_y + sup_y,
                        z: pf.z + 0.002,
                        row_ascent: pm.ascent,
                        row_descent: pm.descent,
                    });
                }
                cur_x += col_w;
            }
            if let Some(bid) = base_opt {
                scheduled.push(MathPlaceFrame {
                    node_id: bid,
                    x: cur_x,
                    baseline_y: pf.baseline_y,
                    z: pf.z + 0.001,
                    row_ascent: base_m.ascent,
                    row_descent: base_m.descent,
                });
                cur_x += base_m.width;
            }
            for &(sub_o, sup_o) in &post_pairs {
                let sm = sub_o
                    .and_then(|id| metrics.get(&id).copied())
                    .unwrap_or(MathMetrics::ZERO);
                let pm = sup_o
                    .and_then(|id| metrics.get(&id).copied())
                    .unwrap_or(MathMetrics::ZERO);
                let col_w = sm.width.max(pm.width);
                let (sub_y, sup_y) = compute_subsup_shifts(s, base_m, sm, pm);
                if let Some(sid) = sub_o {
                    scheduled.push(MathPlaceFrame {
                        node_id: sid,
                        x: cur_x,
                        baseline_y: pf.baseline_y + sub_y,
                        z: pf.z + 0.002,
                        row_ascent: sm.ascent,
                        row_descent: sm.descent,
                    });
                }
                if let Some(pid) = sup_o {
                    scheduled.push(MathPlaceFrame {
                        node_id: pid,
                        x: cur_x,
                        baseline_y: pf.baseline_y + sup_y,
                        z: pf.z + 0.002,
                        row_ascent: pm.ascent,
                        row_descent: pm.descent,
                    });
                }
                cur_x += col_w;
            }
            for item in scheduled.into_iter().rev() {
                place_stack.push(item);
            }
        }
        MathCoreTag::Mprescripts => {
            boundary_eq = "Mprescripts(structural pre/post script separator)";
            sdf_eq = "empty";
        }
        MathCoreTag::Mtable => {
            boundary_eq = "Mtable(aligned 2D math matrix grid centered on y_axis)";
            sdf_eq = "U_{r,c} CellBox(r,c)";
            if let Some(tl) = tables.get(&node.id) {
                let row_ids: Vec<NodeId> = kids
                    .iter()
                    .copied()
                    .filter(|&cid| {
                        ctx.dom
                            .get(cid)
                            .is_some_and(|c| c.math_tag() == Some(MathCoreTag::Mtr))
                    })
                    .collect();

                // Optional subtle matrix grid frame border if `frame` attr specified (or subtle lines).
                if !st.phantom
                    && node.attr("frame").is_some_and(|f| !f.eq_ignore_ascii_case("none"))
                    && !ctx.viewport.is_degenerate_zero()
                {
                    let mat = CompileCtx::solid_material(
                        OklchColor::new(0.0, 0.0, 0.0, 0.0),
                        st.color,
                        1.0,
                        0.0,
                    );
                    let _ = ctx.emit_extruded_rounded_rect(
                        node.id,
                        Vec3::new(
                            pf.x + 0.5 * m.width,
                            pf.baseline_y + 0.5 * (m.ascent - m.descent),
                            pf.z,
                        ),
                        [0.5 * m.width, 0.5 * m.height()],
                        0.0,
                        0.15,
                        0.0,
                        Transform3D::IDENTITY,
                        mat,
                    )?;
                }

                let mut row_top_y = pf.baseline_y + m.ascent;
                let mut scheduled_rows: Vec<(NodeId, f64, f64, f64)> = Vec::new();
                for (ridx, &rid) in row_ids.iter().enumerate() {
                    let r_asc = tl.row_ascs.get(ridx).copied().unwrap_or(0.72 * s);
                    let r_desc = tl.row_descs.get(ridx).copied().unwrap_or(0.22 * s);
                    let r_baseline = row_top_y - r_asc;
                    scheduled_rows.push((rid, r_baseline, r_asc, r_desc));
                    row_top_y -= r_asc + r_desc + tl.row_gap;
                }

                // Emit aligned cells directly per row + record `<mtr>` semantic entries.
                for (rid, r_baseline, r_asc, r_desc) in scheduled_rows.into_iter().rev() {
                    let cells = math_elem_children(ctx.dom, rid);
                    let mut col_x = pf.x;
                    let mut cell_frames = Vec::new();
                    for (cidx, &cell_id) in cells.iter().enumerate() {
                        let cw = tl.col_widths.get(cidx).copied().unwrap_or(s);
                        let cm = metrics.get(&cell_id).copied().unwrap_or(MathMetrics::ZERO);
                        let cx = col_x + 0.5 * (cw - cm.width).max(0.0);
                        cell_frames.push(MathPlaceFrame {
                            node_id: cell_id,
                            x: cx,
                            baseline_y: r_baseline,
                            z: pf.z + 0.002,
                            row_ascent: r_asc,
                            row_descent: r_desc,
                        });
                        col_x += cw + tl.col_gap;
                    }
                    for cf in cell_frames.into_iter().rev() {
                        place_stack.push(cf);
                    }
                    // Emit semantic record for `<mtr>`
                    if let Some(rnode) = ctx.dom.get(rid) {
                        let r_lbox = LayoutBox3D {
                            x: pf.x,
                            y: r_baseline - r_desc,
                            z: pf.z + 0.001,
                            width: m.width,
                            height: r_asc + r_desc,
                            depth: 0.25,
                            content_rect: [pf.x, r_baseline - r_desc, m.width, r_asc + r_desc],
                            visible: true,
                        };
                        let r_rec = SemanticElementRecord::from_dom_node(
                            rnode,
                            VuxElementKind::Math(MathCoreTag::Mtr),
                            r_lbox,
                            ElementEquations {
                                boundary: "Mtr(matrix row baseline)",
                                sdf: "U_c Cell(r, c)",
                                depth: "z = z_table + 0.001",
                                kinematics: "Static math row",
                            },
                            (0, 0),
                            (0, 0),
                        );
                        ctx.emit_semantic_record(r_rec);
                    }
                }
            }
        }
        MathCoreTag::Mtr => {
            // Standalone `<mtr>` outside `<mtable>`: lay out children horizontally safely.
            boundary_eq = "Mtr(standalone math row)";
            schedule_horizontal_row(&kids, pf.x, pf.baseline_y, pf.z + 0.001, s, m, metrics, place_stack);
        }
        MathCoreTag::Semantics => {
            boundary_eq = "Semantics(primary presentation + machine-readable <annotation>)";
            let mut primary: Option<NodeId> = None;
            for &cid in &kids {
                if let Some(cn) = ctx.dom.get(cid) {
                    if cn.math_tag() == Some(MathCoreTag::Annotation) {
                        let ann_txt = String::from(ctx.dom.collect_text_content(cid).trim());
                        if !ann_txt.is_empty() {
                            extra_annotation = Some(ann_txt);
                        }
                        // Schedule `<annotation>` for semantic record emission (zero visual glyphs).
                        place_stack.push(MathPlaceFrame {
                            node_id: cid,
                            x: pf.x,
                            baseline_y: pf.baseline_y,
                            z: pf.z,
                            row_ascent: 0.0,
                            row_descent: 0.0,
                        });
                    } else if primary.is_none() {
                        primary = Some(cid);
                    }
                }
            }
            if let Some(pid) = primary {
                let pm = metrics.get(&pid).copied().unwrap_or(m);
                place_stack.push(MathPlaceFrame {
                    node_id: pid,
                    x: pf.x,
                    baseline_y: pf.baseline_y,
                    z: pf.z + 0.001,
                    row_ascent: pm.ascent,
                    row_descent: pm.descent,
                });
            }
        }
        MathCoreTag::Annotation => {
            boundary_eq = "Annotation(non-visual TeX/Content-MathML machine payload)";
            sdf_eq = "non-visual";
            let txt = String::from(ctx.dom.collect_text_content(node.id).trim());
            if !txt.is_empty() {
                extra_annotation = Some(txt);
            }
        }
    }

    // Avoid duplicating the root `<math>` SemanticElementRecord (emitted in `compile_math_root`).
    if !matches!(node.kind, DomNodeKind::Element { tag: HtmlTag::Math, .. }) {
        let prim_len = (ctx.primitives.len() as u32).saturating_sub(prim_start);
        let run_len = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
        let lbox = LayoutBox3D {
            x: pf.x,
            y: pf.baseline_y - m.descent,
            z: pf.z,
            width: m.width.max(0.0),
            height: m.height().max(0.0),
            depth: 0.25,
            content_rect: [
                pf.x,
                pf.baseline_y - m.descent,
                m.width.max(0.0),
                m.height().max(0.0),
            ],
            visible: !st.phantom,
        };
        let depth_eq = format!("z = {:.4}", pf.z);
        let mut rec = SemanticElementRecord::from_dom_node(
            node,
            VuxElementKind::Math(mtag),
            lbox,
            ElementEquations {
                boundary: boundary_eq,
                sdf: sdf_eq,
                depth: &depth_eq,
                kinematics: "Static analytical MathML Core element",
            },
            (prim_start, prim_len),
            (run_start, run_len),
        );
        if matches!(
            mtag,
            MathCoreTag::Mi | MathCoreTag::Mn | MathCoreTag::Mo | MathCoreTag::Mtext | MathCoreTag::Ms
        ) {
            rec.text_content = String::from(ctx.dom.collect_text_content(node.id).trim());
        }
        if let Some(ann) = extra_annotation {
            rec.text_content = ann.clone();
            rec.attributes
                .insert(String::from("vux-math-annotation"), ann);
        }
        if let Some(note) = extra_arity_note {
            rec.attributes
                .insert(String::from("vux-math-arity-warning"), note);
        }
        if mtag == MathCoreTag::Mtd {
            if let Some(raw_cs) = node.attr("columnspan") {
                let cs = raw_cs.trim().parse::<u64>().unwrap_or(1).clamp(1, MAX_TABLE_SPAN as u64);
                rec.attributes
                    .insert(String::from("vux-math-columnspan"), format!("{cs}"));
            }
            if let Some(raw_rs) = node.attr("rowspan") {
                let rs = raw_rs.trim().parse::<u64>().unwrap_or(1).clamp(1, MAX_TABLE_SPAN as u64);
                rec.attributes
                    .insert(String::from("vux-math-rowspan"), format!("{rs}"));
            }
        }
        ctx.emit_semantic_record(rec);
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn schedule_horizontal_row(
    kids: &[NodeId],
    start_x: f64,
    baseline_y: f64,
    z: f64,
    s: f64,
    row_m: MathMetrics,
    metrics: &BTreeMap<NodeId, MathMetrics>,
    place_stack: &mut Vec<MathPlaceFrame>,
) {
    let gap = 0.06 * s;
    let mut cur_x = start_x;
    let mut frames = Vec::with_capacity(kids.len());
    for (idx, &cid) in kids.iter().enumerate() {
        let cm = metrics.get(&cid).copied().unwrap_or(MathMetrics::ZERO);
        if idx > 0 && cm.width > 0.0 {
            cur_x += gap;
        }
        frames.push(MathPlaceFrame {
            node_id: cid,
            x: cur_x,
            baseline_y,
            z,
            row_ascent: row_m.ascent,
            row_descent: row_m.descent,
        });
        cur_x += cm.width;
    }
    for f in frames.into_iter().rev() {
        place_stack.push(f);
    }
}

fn is_stretchy_math_operator(op: &str) -> bool {
    matches!(
        op,
        "(" | ")" | "[" | "]" | "{" | "}" | "|" | "‖" | "∫" | "∑" | "∏"
    )
}

#[allow(clippy::too_many_arguments)]
fn emit_stretchy_operator(
    node_id: NodeId,
    op: &str,
    x: f64,
    w: f64,
    y_bot: f64,
    y_top: f64,
    z: f64,
    s: f64,
    color: OklchColor,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let stroke_w = (0.065 * s).max(1.0);
    let mat = CompileCtx::solid_material(color, color, stroke_w, 0.0);
    let y_mid = 0.5 * (y_bot + y_top);
    let xr = x + w;
    let xm = x + 0.5 * w;

    match op {
        "(" => {
            let _ = ctx.emit_cubic_bezier(
                node_id,
                Vec3::new(xr, y_top, z),
                Vec3::new(x, y_top - 0.25 * (y_top - y_bot), z),
                Vec3::new(x, y_bot + 0.25 * (y_top - y_bot), z),
                Vec3::new(xr, y_bot, z),
                mat,
            )?;
        }
        ")" => {
            let _ = ctx.emit_cubic_bezier(
                node_id,
                Vec3::new(x, y_top, z),
                Vec3::new(xr, y_top - 0.25 * (y_top - y_bot), z),
                Vec3::new(xr, y_bot + 0.25 * (y_top - y_bot), z),
                Vec3::new(x, y_bot, z),
                mat,
            )?;
        }
        "[" => {
            let _ = ctx.emit_line(node_id, Vec3::new(xr, y_top, z), Vec3::new(x, y_top, z), mat)?;
            let _ = ctx.emit_line(node_id, Vec3::new(x, y_top, z), Vec3::new(x, y_bot, z), mat)?;
            let _ = ctx.emit_line(node_id, Vec3::new(x, y_bot, z), Vec3::new(xr, y_bot, z), mat)?;
        }
        "]" => {
            let _ = ctx.emit_line(node_id, Vec3::new(x, y_top, z), Vec3::new(xr, y_top, z), mat)?;
            let _ = ctx.emit_line(node_id, Vec3::new(xr, y_top, z), Vec3::new(xr, y_bot, z), mat)?;
            let _ = ctx.emit_line(node_id, Vec3::new(xr, y_bot, z), Vec3::new(x, y_bot, z), mat)?;
        }
        "{" => {
            let _ = ctx.emit_cubic_bezier(
                node_id,
                Vec3::new(xr, y_top, z),
                Vec3::new(xm, y_top, z),
                Vec3::new(xm, y_mid, z),
                Vec3::new(x, y_mid, z),
                mat,
            )?;
            let _ = ctx.emit_cubic_bezier(
                node_id,
                Vec3::new(x, y_mid, z),
                Vec3::new(xm, y_mid, z),
                Vec3::new(xm, y_bot, z),
                Vec3::new(xr, y_bot, z),
                mat,
            )?;
        }
        "}" => {
            let _ = ctx.emit_cubic_bezier(
                node_id,
                Vec3::new(x, y_top, z),
                Vec3::new(xm, y_top, z),
                Vec3::new(xm, y_mid, z),
                Vec3::new(xr, y_mid, z),
                mat,
            )?;
            let _ = ctx.emit_cubic_bezier(
                node_id,
                Vec3::new(xr, y_mid, z),
                Vec3::new(xm, y_mid, z),
                Vec3::new(xm, y_bot, z),
                Vec3::new(x, y_bot, z),
                mat,
            )?;
        }
        "|" | "‖" => {
            let _ = ctx.emit_capsule(
                node_id,
                Vec3::new(xm, y_bot, z),
                Vec3::new(xm, y_top, z),
                0.5 * stroke_w,
                mat,
            )?;
        }
        "∫" => {
            let _ = ctx.emit_cubic_bezier(
                node_id,
                Vec3::new(xr, y_top, z),
                Vec3::new(xm, y_top + 0.05 * s, z),
                Vec3::new(xm, y_bot - 0.05 * s, z),
                Vec3::new(x, y_bot, z),
                mat,
            )?;
        }
        "∑" => {
            let _ = ctx.emit_line(node_id, Vec3::new(xr, y_top, z), Vec3::new(x, y_top, z), mat)?;
            let _ = ctx.emit_line(node_id, Vec3::new(x, y_top, z), Vec3::new(xm, y_mid, z), mat)?;
            let _ = ctx.emit_line(node_id, Vec3::new(xm, y_mid, z), Vec3::new(x, y_bot, z), mat)?;
            let _ = ctx.emit_line(node_id, Vec3::new(x, y_bot, z), Vec3::new(xr, y_bot, z), mat)?;
        }
        "∏" => {
            let _ = ctx.emit_line(node_id, Vec3::new(x, y_top, z), Vec3::new(xr, y_top, z), mat)?;
            let _ = ctx.emit_line(
                node_id,
                Vec3::new(x + 0.2 * w, y_top, z),
                Vec3::new(x + 0.2 * w, y_bot, z),
                mat,
            )?;
            let _ = ctx.emit_line(
                node_id,
                Vec3::new(xr - 0.2 * w, y_top, z),
                Vec3::new(xr - 0.2 * w, y_bot, z),
                mat,
            )?;
        }
        _ => {}
    }
    Ok(())
}

/// Emits the analytical 4-segment vector radical sign (`✓` hook + upstroke + horizontal vinculum).
#[allow(clippy::too_many_arguments)]
fn emit_radical_sign(
    node_id: NodeId,
    x_start: f64,
    hook_w: f64,
    bar_w: f64,
    y_bot: f64,
    y_top: f64,
    z: f64,
    s: f64,
    color: OklchColor,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let t = (0.06 * s).max(1.0);
    let r = 0.5 * t;
    let mat = CompileCtx::solid_material(color, color, t, 0.0);
    let y_mid = y_bot + 0.42 * (y_top - y_bot);

    let p0 = Vec3::new(x_start, y_mid, z);
    let p1 = Vec3::new(x_start + 0.22 * hook_w, y_mid + 0.06 * s, z);
    let p2 = Vec3::new(x_start + 0.48 * hook_w, y_bot, z);
    let p3 = Vec3::new(x_start + hook_w, y_top, z);
    let p4 = Vec3::new(x_start + hook_w + bar_w.max(0.2 * s), y_top, z);

    // Emit analytical radical polyline + vinculum bar capsules (zero raster/bitmap symbols!).
    let _ = ctx.emit_capsule(node_id, p0, p1, r, mat)?;
    let _ = ctx.emit_capsule(node_id, p1, p2, r, mat)?;
    let _ = ctx.emit_capsule(node_id, p2, p3, r, mat)?;
    let _ = ctx.emit_capsule(node_id, p3, p4, r, mat)?;
    Ok(())
}
