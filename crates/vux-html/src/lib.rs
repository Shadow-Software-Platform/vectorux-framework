//! `vux-html` — Layer 2A Complete 138-Spec 2026 WHATWG HTML-to-3D-VectorUX Compiler.
//!
//! Architectural guarantees (`VUX-SPEC-03` §3.4):
//! - `#![no_std]` + `alloc` + `f64`, `#![forbid(unsafe_code)]` unconditionally.
//! - Zero third-party dependencies (`core` + `alloc` + `vux-math` + `vux-font` + `vux-bsp`).
//! - Zero OS widgets, zero bitmap fonts, zero raster images stored in `SceneIr`.
//! - Strictly iterative explicit-stack parser, style cascade, 3D layout, compiler dispatch,
//!   ARIA builder, and BFOS vectorizer (zero recursion — survives depth-10,000+ HTML bombs!).
//! - Disjoint 5-way parallel submodule partition (`w1_document_meta` .. `w5_interactive_foreign`)
//!   covering 100% of all 116 `HtmlTag` variants + 22 `InputType` states + 26 `SvgCoreTag`
//!   + 28 `MathCoreTag` + 7 2025/2026 interactive HTML APIs with compile-time exhaustiveness.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod aria;
pub mod canvas_ring;
pub mod hci;
pub mod layout3d;
pub mod parser;
pub mod presentron;
pub mod scene_ir;
pub mod tags;
pub mod vectorizer;

pub mod w1_document_meta;
pub mod w2_sections_text;
pub mod w3_tables_media_embed;
pub mod w4_forms_inputs;
pub mod w5_interactive_foreign;

// Re-export frozen Wave 2A Core public contracts at crate root.
pub use aria::{
    AriaStates, PASSWORD_MASK_CHAR, VUX_ARIA_SCHEMA_VERSION, VuxAriaNode, VuxAriaTree,
    build_aria_tree, build_aria_tree_from_parts,
};
pub use canvas_ring::{
    CANVAS_RING_DEFAULT_CAP, CANVAS_RING_WATERMARK_DEN, CANVAS_RING_WATERMARK_NUM,
    VuxEquationCanvas,
};
pub use hci::{
    CANONICAL_87_CATALOG, ExprEnv, HCI_PATTERN_COUNT, HciAttributeBinding, HciAuthority,
    HciBijectionSummary, HciBinOp, HciCatalogEntry, HciDiagCode, HciDiagnostic, HciEffect,
    HciExpr, HciFamily, HciInputBinding, HciLedgerRow, HciPatternKind, HciRegion, HciRuntime,
    HciRuntimeSnapshot, HciStateMachine, HciTrait, HciTransition, HciValue, HciWave,
    MAX_EXPR_DEPTH, MAX_UNDO_DEPTH, ShippingBlockedReason, ShippingStatus, VerificationPolicy,
    build_state_machine_for_entry, canonical_hci_release_ledger, canonical_hci_state_machines,
    evaluate_expr, validate_state_machine, verify_three_way_bijection,
};
pub use presentron::{
    PresentronDeck, PresentronDiagCode, PresentronError, PresentronLayer, PresentronSlide,
    PresentronSlideGraph, ReachabilityReport, fixture_dense_3x3x2, fixture_rc7_orphan,
    fixture_single_node,
};
pub use layout3d::{
    BASE_Z, CONTROL_Z_BIAS, FenwickTree, IsoDate, IsoWeekDate, LAYER_STEP_Z, LayoutBox3D,
    LayoutCursor3D, TEXT_Z_BIAS, TOP_LAYER_Z_OFFSET, Z_INDEX_STEP, ZLayerAllocator, civil_to_days,
    compute_layout_3d, date_to_iso_week, days_in_month, days_in_year, days_to_civil,
    iso_week_to_monday, iso_weekday, iso_weeks_in_year, is_leap_year, month_calendar_grid,
    parse_iso_date, parse_iso_week,
};
pub use parser::{
    AlignItems, BorderStyle, ComputedStyle3D, CssDisplay, CssRule, CssVisibility, DomDocument,
    DomNode, DomNodeKind, DomTree, FlexDirection, FlexWrap, JustifyContent, MAX_DOM_DEPTH,
    MAX_IFRAME_DEPTH, MAX_SVG_USE_DEPTH, MAX_TABLE_SPAN, NodeId, TextAlign, compute_styles,
    decode_html_entities, parse_css_angle_rad, parse_css_color, parse_css_length,
    parse_finite_f64, parse_html, parse_html_with_diagnostics, parse_inline_style,
};
pub use scene_ir::{
    ChildControl, CompileContext, CompileCtx, CompileOptions, ElementEquations, FormControlValue,
    FormState, HostCapabilityKind, HostCapabilityRequest, InteractiveState3D, SceneIr,
    SemanticElementRecord, SvgFilterPolicy, VUX_IMG_MAGIC, VUX_VID_MAGIC, VectorFieldKind,
    VectorFieldNode, VuxImageAsset, VuxImagePolygon, VuxVideoAsset, VuxVideoKeyframe,
    polygons_to_primitives,
};
pub use tags::{
    HTML_TAG_COUNT, HtmlTag, INPUT_TYPE_COUNT, InputType, InteractiveApiFlag, MATH_CORE_TAG_COUNT,
    MathCoreTag, SVG_CORE_TAG_COUNT, SvgCoreTag, VuxElementKind,
};
pub use vectorizer::{LOSSLESS_PSNR_DB, vectorize_raster, vectorize_raster_rgba};

use alloc::vec::Vec;

use vux_bsp::RenderBsp3D;
use vux_math::{DisplayClass, OklchColor, Vec3, Viewport, VuxError, require_finite};

/// Compiles an HTML5/SVG/MathML string into a complete 3D `SceneIr` at simulation timestamp
/// `time_sec` for `viewport` (defaulting to `DisplayClass::Class3GpuSdf`).
///
/// Strictly iterative across all stages (zero recursion — survives depth-10,000+ DOM bombs!).
pub fn compile_html_to_scene(
    html: &str,
    viewport: Viewport,
    time_sec: f64,
) -> Result<SceneIr, VuxError> {
    compile_html_to_scene_for_class(html, viewport, time_sec, DisplayClass::Class3GpuSdf)
}

/// Compiles an HTML5/SVG/MathML string into a complete 3D `SceneIr` targeting `display_class`.
pub fn compile_html_to_scene_for_class(
    html: &str,
    viewport: Viewport,
    time_sec: f64,
    display_class: DisplayClass,
) -> Result<SceneIr, VuxError> {
    compile_html_to_scene_with_options(
        html,
        viewport,
        time_sec,
        CompileOptions {
            display_class,
            ..CompileOptions::default()
        },
    )
}

/// Compiles an HTML5/SVG/MathML string into a complete 3D `SceneIr` with explicit [`CompileOptions`].
pub fn compile_html_to_scene_with_options(
    html: &str,
    viewport: Viewport,
    time_sec: f64,
    options: CompileOptions,
) -> Result<SceneIr, VuxError> {
    require_finite(viewport.dpi_scale)?;
    require_finite(time_sec)?;
    if viewport.dpi_scale <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }

    let mut parse_diag = Vec::new();
    let mut dom = parse_html_with_diagnostics(html, &mut parse_diag)?;
    let styles = compute_styles(&dom, &mut parse_diag);
    let layout_boxes = compute_layout_3d(&dom, &styles, viewport);

    let scene_bg = styles
        .first()
        .map_or(OklchColor::new(0.14, 0.015, 4.5, 1.0), |s| s.background);

    let mut ctx = CompileCtx::new(
        &dom,
        &styles,
        &layout_boxes,
        viewport,
        time_sec,
        options.display_class,
    );
    ctx.scripting_enabled = options.scripting_enabled;
    ctx.svg_filter_policy = options.svg_filter_policy;
    ctx.diagnostics.extend(parse_diag);

    // Strictly iterative pre-order DOM compilation stack (zero recursion!) tracking inertness.
    struct CompileFrame {
        id: NodeId,
        inert: bool,
    }

    let mut stack: Vec<CompileFrame> = Vec::with_capacity(64);
    stack.push(CompileFrame {
        id: dom.root,
        inert: false,
    });

    while let Some(frame) = stack.pop() {
        let Some(node) = dom.get(frame.id) else {
            continue;
        };

        let mut next_inert = frame.inert;
        let control = match &node.kind {
            DomNodeKind::Document => ChildControl::Descend,
            DomNodeKind::Element { tag, .. } => {
                let is_inert = frame.inert || node.has_attr("inert");
                next_inert = is_inert;
                let is_closed_popover = node.is_closed_popover();
                let style = &styles[node.id.as_usize()];
                let is_metadata_or_special = matches!(
                    *tag,
                    HtmlTag::Head
                        | HtmlTag::Title
                        | HtmlTag::Base
                        | HtmlTag::Link
                        | HtmlTag::Meta
                        | HtmlTag::Style
                        | HtmlTag::Script
                        | HtmlTag::Template
                        | HtmlTag::Datalist
                        | HtmlTag::Source
                        | HtmlTag::Track
                        | HtmlTag::Col
                        | HtmlTag::Colgroup
                        | HtmlTag::Dialog
                ) || node.input_type() == Some(InputType::Hidden);
                let is_hidden_subtree = node.has_attr("hidden")
                    || is_closed_popover
                    || (style.display == CssDisplay::None && !is_metadata_or_special);

                let mut ctrl = dispatch_html_tag(*tag, node, &mut ctx)?;

                // DEF-RT-2A-04: Wire `is=""`, `popover`, `commandfor`, and `draggable` centrally
                // for all standard HTML elements without double-invoking tags that handle them internally.
                if !is_metadata_or_special && !is_inert {
                    if node.has_attr("is")
                        && !matches!(*tag, HtmlTag::Html | HtmlTag::AutonomousCustomElement)
                    {
                        let prim_before = ctx.primitives.len() as u32;
                        if let Some(ov) = w1_document_meta::apply_customized_builtin_is(node, &mut ctx)?
                            && let Some(rec) =
                                ctx.semantic_nodes.iter_mut().rev().find(|r| r.node_id == node.id)
                        {
                            w1_document_meta::attach_is_metadata(&mut rec.attributes, Some(&ov));
                            if ov.overlay_prim_id.is_some()
                                && rec.primitive_range.0.saturating_add(rec.primitive_range.1)
                                    == prim_before
                            {
                                rec.primitive_range.1 =
                                    (ctx.primitives.len() as u32).saturating_sub(rec.primitive_range.0);
                            }
                        }
                    }

                    if !matches!(
                        *tag,
                        HtmlTag::Details
                            | HtmlTag::Summary
                            | HtmlTag::Dialog
                            | HtmlTag::Svg
                            | HtmlTag::Math
                    ) {
                        let flags = node.interactive_flags();
                        if flags.contains(InteractiveApiFlag::POPOVER)
                            || flags.contains(InteractiveApiFlag::COMMANDFOR)
                            || flags.contains(InteractiveApiFlag::DRAGGABLE)
                        {
                            let _ = w5_interactive_foreign::apply_interactive_apis(node, &mut ctx)?;
                        }
                    }
                }

                // DEF-RT-2A-03 & DEF-RT-2A-04: Hidden, display:none, and closed-popover subtrees
                // must never descend into child controls or emit visible child geometry.
                if is_hidden_subtree {
                    ctrl = ChildControl::SkipChildren;
                }
                ctrl
            }
            DomNodeKind::Text(raw_text) => {
                let trimmed = raw_text.trim();
                let lbox = ctx.layout_box(node.id);
                if !trimmed.is_empty() && lbox.visible && !viewport.is_degenerate_zero() {
                    let style = ctx.style(node.id).clone();
                    let font_style = ctx.font_style_from_computed(&style);
                    let origin = Vec3::new(
                        lbox.x,
                        lbox.y + 0.2 * style.font_size,
                        lbox.front_z() + TEXT_Z_BIAS,
                    );
                    let _ = ctx.emit_text_run(node.id, trimmed, origin, font_style, style.color)?;
                }
                ChildControl::SkipChildren
            }
            // Foreign SVG/MathML nodes are normally compiled inside `<svg>` / `<math>` via `compile_w5`
            // (which returns `SkipChildren`); orphaned nodes are safely bypassed without panic.
            DomNodeKind::SvgElement { .. } | DomNodeKind::MathElement { .. } => {
                ChildControl::SkipChildren
            }
        };

        if control == ChildControl::Descend {
            for &child_id in node.children.iter().rev() {
                stack.push(CompileFrame {
                    id: child_id,
                    inert: next_inert,
                });
            }
        }
    }

    let bsp_static = RenderBsp3D::build_layered(&ctx.primitives, 2.5)?;
    let mut aria_tree = aria::build_aria_tree_with_options(
        &dom,
        &styles,
        &layout_boxes,
        &ctx.forms,
        scene_bg,
        ctx.scripting_enabled,
    );

    // DEF-RT-2A-08: Merge element-specific `ctx.aria_nodes` overrides from w1..w5 cleanly.
    aria::merge_aria_overrides(
        &mut aria_tree,
        &ctx.aria_nodes,
        &dom,
        &styles,
        ctx.scripting_enabled,
    );

    // DEF-RT-2A-03: Merge only strictly focus-eligible registrations from w1..w5.
    for fid in &ctx.focus_order {
        if !aria_tree.focus_order.contains(fid)
            && aria::is_focusable_eligible(&dom, &styles, *fid, ctx.scripting_enabled)
        {
            aria_tree.focus_order.push(*fid);
        }
    }
    let focus_order = aria_tree.focus_order.clone();

    let CompileCtx {
        primitives,
        top_layer_primitives,
        gradient_stops,
        contour_segs,
        pattern_prims,
        clip_contours,
        positioned_glyphs,
        glyph_runs,
        dynamic_slabs,
        portals,
        semantic_nodes,
        vector_fields,
        interactive_states,
        forms,
        canvases,
        diagnostics,
        svg_filter_policy,
        conformance_certified,
        host_capabilities,
        ..
    } = ctx;

    // DEF-RT-2A-07: Redact all `<input type="password">` `value` attributes in `SceneIr::dom`
    // before storing `dom` so ZERO cleartext password bytes survive anywhere in `SceneIr`.
    dom.redact_password_values();

    Ok(SceneIr {
        dom,
        styles,
        layout_boxes,
        primitives,
        top_layer_primitives,
        gradient_stops,
        contour_segs,
        pattern_prims,
        clip_contours,
        positioned_glyphs,
        glyph_runs,
        bsp_static,
        dynamic_slabs,
        portals,
        semantic_nodes,
        vector_fields,
        aria_tree,
        interactive_states,
        focus_order,
        forms,
        canvases,
        background: scene_bg,
        viewport,
        time_sec,
        diagnostics,
        svg_filter_policy,
        conformance_certified,
        host_capabilities,
    })
}

/// Compile-time exhaustive 116-variant router across the 5 disjoint parallel element submodules.
#[inline]
fn dispatch_html_tag(
    tag: HtmlTag,
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    match tag {
        // w1_document_meta.rs (12)
        HtmlTag::Html
        | HtmlTag::Head
        | HtmlTag::Title
        | HtmlTag::Base
        | HtmlTag::Link
        | HtmlTag::Meta
        | HtmlTag::Style
        | HtmlTag::Script
        | HtmlTag::Noscript
        | HtmlTag::Template
        | HtmlTag::Slot
        | HtmlTag::AutonomousCustomElement => w1_document_meta::compile_w1(node, ctx),

        // w2_sections_text.rs (62)
        HtmlTag::Body
        | HtmlTag::Article
        | HtmlTag::Section
        | HtmlTag::Nav
        | HtmlTag::Aside
        | HtmlTag::Header
        | HtmlTag::Footer
        | HtmlTag::Main
        | HtmlTag::Address
        | HtmlTag::Hgroup
        | HtmlTag::Search
        | HtmlTag::H1
        | HtmlTag::H2
        | HtmlTag::H3
        | HtmlTag::H4
        | HtmlTag::H5
        | HtmlTag::H6
        | HtmlTag::Div
        | HtmlTag::P
        | HtmlTag::Hr
        | HtmlTag::Pre
        | HtmlTag::Blockquote
        | HtmlTag::Ol
        | HtmlTag::Ul
        | HtmlTag::Menu
        | HtmlTag::Li
        | HtmlTag::Dl
        | HtmlTag::Dt
        | HtmlTag::Dd
        | HtmlTag::Figure
        | HtmlTag::Figcaption
        | HtmlTag::A
        | HtmlTag::Em
        | HtmlTag::Strong
        | HtmlTag::Small
        | HtmlTag::S
        | HtmlTag::Cite
        | HtmlTag::Q
        | HtmlTag::Dfn
        | HtmlTag::Abbr
        | HtmlTag::Data
        | HtmlTag::Time
        | HtmlTag::Code
        | HtmlTag::Var
        | HtmlTag::Samp
        | HtmlTag::Kbd
        | HtmlTag::Sub
        | HtmlTag::Sup
        | HtmlTag::I
        | HtmlTag::B
        | HtmlTag::U
        | HtmlTag::Mark
        | HtmlTag::Span
        | HtmlTag::Bdi
        | HtmlTag::Bdo
        | HtmlTag::Br
        | HtmlTag::Wbr
        | HtmlTag::Ruby
        | HtmlTag::Rt
        | HtmlTag::Rp
        | HtmlTag::Ins
        | HtmlTag::Del => w2_sections_text::compile_w2(node, ctx),

        // w3_tables_media_embed.rs (22)
        HtmlTag::Table
        | HtmlTag::Caption
        | HtmlTag::Colgroup
        | HtmlTag::Col
        | HtmlTag::Tbody
        | HtmlTag::Thead
        | HtmlTag::Tfoot
        | HtmlTag::Tr
        | HtmlTag::Td
        | HtmlTag::Th
        | HtmlTag::Picture
        | HtmlTag::Source
        | HtmlTag::Img
        | HtmlTag::Iframe
        | HtmlTag::Embed
        | HtmlTag::Object
        | HtmlTag::Video
        | HtmlTag::Audio
        | HtmlTag::Track
        | HtmlTag::Map
        | HtmlTag::Area
        | HtmlTag::Canvas => w3_tables_media_embed::compile_w3(node, ctx),

        // w4_forms_inputs.rs (15)
        HtmlTag::Form
        | HtmlTag::Label
        | HtmlTag::Input
        | HtmlTag::Button
        | HtmlTag::Select
        | HtmlTag::SelectedContent
        | HtmlTag::Datalist
        | HtmlTag::Optgroup
        | HtmlTag::Option
        | HtmlTag::Textarea
        | HtmlTag::Output
        | HtmlTag::Progress
        | HtmlTag::Meter
        | HtmlTag::Fieldset
        | HtmlTag::Legend => w4_forms_inputs::compile_w4(node, ctx),

        // w5_interactive_foreign.rs (5)
        HtmlTag::Details
        | HtmlTag::Summary
        | HtmlTag::Dialog
        | HtmlTag::Svg
        | HtmlTag::Math => w5_interactive_foreign::compile_w5(node, ctx),
    }
}
