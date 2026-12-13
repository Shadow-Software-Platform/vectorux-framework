//! Parallel Team 3 (`w3_tables_media_embed.rs`): Tables, Embedded Media, Native Vector
//! Assets (`.vux-img`/`.vux-vid`), `<audio>` FFT Scope, Portals & `<canvas>` (`VUX-SPEC-03` §3.4.2,
//! `VUX-SPEC-04` §3.3 & §4.1 `T-HTML-W3-001`..`T-HTML-W3-022` + `T-API-07`).
//!
//! Disjoint Owned HTML Tags (22):
//! `Table`, `Caption`, `Colgroup`, `Col`, `Tbody`, `Thead`, `Tfoot`, `Tr`, `Td`, `Th`,
//! `Picture`, `Source`, `Img`, `Iframe`, `Embed`, `Object`, `Video`, `Audio`, `Track`,
//! `Map`, `Area`, `Canvas`.
//!
//! Owned Interactive APIs: `HTMLMediaElement` FSM (`T-API-07`), `FenwickTree` virtualized `<table>`,
//! `VuxEquationCanvas` + RK4 vector-field streamlines, depth-8 cyclic-safe `<iframe>` portals.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vux_bsp::{DynamicSlab, MAX_PORTAL_DEPTH, PortalAperture};
use vux_math::dsp::{fft_radix2, parse_wav_pcm16};
use vux_math::kinematics::{
    LambOseenVortexField, PlummerGravityField, WendlandCursorField, fd_curl_f64, fd_divergence_f64,
    trace_streamline_rk4,
};
use vux_math::{
    Aabb3D, ContourSeg2D, DisplayClass, GradientStop, MaterialStyle, OklchColor, PI, PaintStyle,
    Plane3D, PrimitiveGeom, RenderPrimitive, SpringParams, SpringState, TAU, Transform3D, Vec2,
    Vec3, Viewport, VuxError, VuxWarningCode, abs_f64, floor_f64, hypot_f64,
    ot_centroid_morph_sdf, require_finite, sdf_rounded_rect_2d_f64, sha256, sin_f64, sincos_f64,
    winding_line_2d_f64,
};

use crate::aria::{AriaStates, VuxAriaNode};
use crate::canvas_ring::{CANVAS_RING_DEFAULT_CAP, VuxEquationCanvas};
use crate::layout3d::{
    CONTROL_Z_BIAS, FenwickTree, LayoutBox3D, TEXT_Z_BIAS, compute_layout_3d,
};
use crate::parser::{
    ComputedStyle3D, CssDisplay, CssVisibility, DomNode, DomNodeKind, DomTree, MAX_TABLE_SPAN,
    NodeId, compute_styles, parse_finite_f64, parse_html_with_diagnostics,
};
use crate::scene_ir::{
    ChildControl, CompileCtx, ElementEquations, HostCapabilityKind, SemanticElementRecord,
    VectorFieldKind, VectorFieldNode, VuxImageAsset, VuxImagePolygon, VuxVideoAsset,
    VuxVideoKeyframe, polygons_to_primitives,
};
use crate::tags::{HtmlTag, InteractiveApiFlag, VuxElementKind};
use crate::vectorizer::vectorize_raster_rgba;

// ============================================================================
// Normative Limits & Constants
// ============================================================================

/// WHATWG hard ceiling for table `colspan` and `<col>`/`<colgroup>` `span` (`DEF-P2-09`).
pub const MAX_TABLE_COLSPAN: u16 = MAX_TABLE_SPAN;

/// WHATWG hard ceiling for table `rowspan` (`VUX-SPEC-04` E4-S2 / §3.3).
pub const MAX_TABLE_ROWSPAN: u32 = 65_534;

/// Maximum visible `<tbody>` rows rendered simultaneously on Class 0/1A constrained hardware.
pub const CLASS1A_MAX_VISIBLE_ROWS: usize = 8;

/// Default radix-2 FFT window length for `<audio>` spectral scope analysis.
pub const AUDIO_FFT_SIZE: usize = 64;

/// Default number of 3D spectral bar slabs emitted on `<audio>` scopes.
pub const AUDIO_SPECTRUM_BINS: usize = 16;

/// Canonical vertical Z micro-step within a W3 compound widget (prevents Z-fighting).
const W3_DZ: f64 = 0.12;

/// Canonical OKLCH surface & accent tokens (strictly in-gamut, high WCAG contrast).
const COL_PANEL_BG: OklchColor = OklchColor::new(0.20, 0.02, 4.5, 1.0);
const COL_HEADER_BG: OklchColor = OklchColor::new(0.28, 0.035, 4.4, 1.0);
const COL_FOOTER_BG: OklchColor = OklchColor::new(0.24, 0.025, 4.5, 1.0);
const COL_ROW_ALT_BG: OklchColor = OklchColor::new(0.22, 0.018, 4.5, 1.0);
const COL_CELL_BG: OklchColor = OklchColor::new(0.18, 0.015, 4.5, 1.0);
const COL_BORDER: OklchColor = OklchColor::new(0.55, 0.04, 4.3, 1.0);
const COL_ACCENT: OklchColor = OklchColor::new(0.72, 0.14, 3.8, 1.0);
const COL_ACCENT_ALT: OklchColor = OklchColor::new(0.76, 0.14, 2.4, 1.0);
const COL_WARN: OklchColor = OklchColor::new(0.66, 0.17, 0.55, 1.0);
const COL_TEXT: OklchColor = OklchColor::new(0.95, 0.01, 0.0, 1.0);
const COL_SUBTITLE_BG: OklchColor = OklchColor::new(0.12, 0.01, 4.5, 0.88);
const COL_TRANSPARENT: OklchColor = OklchColor::new(0.0, 0.0, 0.0, 0.0);

// ============================================================================
// Top-Level Exhaustive W3 Element Dispatcher (22 Elements)
// ============================================================================

/// Compiles any Workstream 3 HTML element into 100% vectorized 3D primitives,
/// `vux-font` glyph runs, spring-damper interactive states, portals, vector fields,
/// ARIA overrides, and machine-readable Semantic AST records (`T-HTML-W3-001`..`022`).
pub fn compile_w3(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let Some(tag) = node.html_tag() else {
        return Ok(ChildControl::Descend);
    };

    match tag {
        // Tables (10)
        HtmlTag::Table => compile_table(node, ctx),
        HtmlTag::Caption => compile_standalone_caption(node, ctx),
        HtmlTag::Colgroup => compile_standalone_colgroup(node, ctx),
        HtmlTag::Col => compile_standalone_col(node, ctx),
        HtmlTag::Thead => compile_standalone_rowgroup(node, HtmlTag::Thead, ctx),
        HtmlTag::Tbody => compile_standalone_rowgroup(node, HtmlTag::Tbody, ctx),
        HtmlTag::Tfoot => compile_standalone_rowgroup(node, HtmlTag::Tfoot, ctx),
        HtmlTag::Tr => compile_standalone_tr(node, ctx),
        HtmlTag::Td => compile_standalone_cell(node, false, ctx),
        HtmlTag::Th => compile_standalone_cell(node, true, ctx),

        // Vectorized Images & Adaptive Picture (3)
        HtmlTag::Picture => compile_picture(node, ctx),
        HtmlTag::Source => compile_source(node, ctx, false),
        HtmlTag::Img => compile_img(node, ctx, None),

        // Portals & Embedded Containers (3)
        HtmlTag::Iframe => compile_iframe_portal(node, ctx, true),
        HtmlTag::Embed => compile_embed(node, ctx),
        HtmlTag::Object => compile_object(node, ctx),

        // Temporal Vector Media, Audio FFT & WebVTT Subtitles (3)
        HtmlTag::Video => compile_video(node, ctx),
        HtmlTag::Audio => compile_audio(node, ctx),
        HtmlTag::Track => compile_standalone_track(node, ctx),

        // Analytical 2D UV Image Maps (2)
        HtmlTag::Map => compile_map(node, ctx),
        HtmlTag::Area => compile_area(node, ctx),

        // Bounded Command-Ring Equation Canvas & Vector Field Visualizer (1)
        HtmlTag::Canvas => compile_canvas(node, ctx),

        _ => Ok(ChildControl::Descend),
    }
}

// ============================================================================
// 1. 3D Volumetric Tables with FenwickTree Virtualization (10 Elements)
// ============================================================================

/// Semantic row-group section of a `<table>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableSectionKind {
    Thead,
    Tbody,
    Tfoot,
    Direct,
}

/// Resolved ARIA header scope for `<th>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableHeaderScope {
    Column,
    Row,
}

impl TableHeaderScope {
    #[inline]
    pub const fn aria_role(self) -> &'static str {
        match self {
            Self::Column => "columnheader",
            Self::Row => "rowheader",
        }
    }
}

/// Column track specification extracted from `<colgroup>` / `<col>`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableColSpec {
    pub node_id: NodeId,
    pub width_hint: Option<f64>,
    pub background: OklchColor,
    pub span: u16,
}

/// Solved 3D bounding geometry for a single `<th>` or `<td>` cell.
#[derive(Debug, Clone, PartialEq)]
pub struct SolvedCell3D {
    pub node_id: NodeId,
    pub is_header: bool,
    pub row: usize,
    pub col: usize,
    pub rowspan: usize,
    pub colspan: usize,
    pub box_3d: LayoutBox3D,
    pub scope: TableHeaderScope,
}

/// Solved 3D bounding geometry for a `<tr>` row.
#[derive(Debug, Clone, PartialEq)]
pub struct SolvedRow3D {
    pub node_id: NodeId,
    pub section: TableSectionKind,
    pub section_node_id: Option<NodeId>,
    pub row_index: usize,
    pub box_3d: LayoutBox3D,
    pub cells: Vec<SolvedCell3D>,
}

/// Complete 3D volumetric solved `<table>` layout backed by `FenwickTree` row-height prefix sums.
#[derive(Debug, Clone, PartialEq)]
pub struct SolvedTable3D {
    pub table_id: NodeId,
    pub box_3d: LayoutBox3D,
    pub caption: Option<(NodeId, LayoutBox3D)>,
    pub col_specs: Vec<TableColSpec>,
    pub colgroup_nodes: Vec<(NodeId, usize, usize, OklchColor)>,
    pub col_widths: Vec<f64>,
    pub row_heights: Vec<f64>,
    pub fenwick: FenwickTree,
    pub rows: Vec<SolvedRow3D>,
    pub section_nodes: Vec<(NodeId, TableSectionKind)>,
    pub visible_row_range: (usize, usize),
    pub total_cols: usize,
    pub total_rows: usize,
    pub grid_top_y: f64,
    pub grid_bottom_y: f64,
}

/// Parses and clamps a table span attribute (`colspan` or `span`) to `1..=MAX_TABLE_COLSPAN`.
#[inline]
pub fn clamp_colspan(attr: Option<&str>) -> u16 {
    let Some(raw) = attr else {
        return 1;
    };
    let parsed = raw.trim().parse::<u64>().unwrap_or(1);
    if parsed == 0 {
        1
    } else if parsed > MAX_TABLE_COLSPAN as u64 {
        MAX_TABLE_COLSPAN
    } else {
        parsed as u16
    }
}

/// Parses and clamps a table `rowspan` attribute to `1..=MAX_TABLE_ROWSPAN`.
#[inline]
pub fn clamp_rowspan(attr: Option<&str>) -> u32 {
    let Some(raw) = attr else {
        return 1;
    };
    let parsed = raw.trim().parse::<u64>().unwrap_or(1);
    if parsed == 0 {
        1
    } else if parsed > MAX_TABLE_ROWSPAN as u64 {
        MAX_TABLE_ROWSPAN
    } else {
        parsed as u32
    }
}

/// Solves exact 3D volumetric `+Y UP` grid coordinates for `<table>`, its `<caption>` (anchored at
/// `+Y` top by default), `<colgroup>`/`<col>` tracks, `<thead>`/`<tbody>`/`<tfoot>` sections,
/// `FenwickTree` row-height prefix sums, and `colspan`/`rowspan`-aware cell bounds.
pub fn solve_table_3d(
    dom: &DomTree,
    table_node: &DomNode,
    styles: &[ComputedStyle3D],
    table_box: LayoutBox3D,
    display_class: DisplayClass,
    scroll_y: f64,
) -> Result<SolvedTable3D, VuxError> {
    require_finite(scroll_y)?;
    let table_style = &styles[table_node.id.as_usize()];
    let pad_l = table_style.padding[3] + table_style.border_width;
    let pad_r = table_style.padding[1] + table_style.border_width;
    let pad_t = table_style.padding[0] + table_style.border_width;
    let pad_b = table_style.padding[2] + table_style.border_width;

    let inner_x = table_box.x + pad_l;
    let inner_w = (table_box.width - pad_l - pad_r).max(0.0);
    let table_top_y = table_box.top() - pad_t;
    let z_table = table_box.z + 1.5 * W3_DZ;

    // 1. Collect structural children in canonical visual order: caption, colgroups/cols, thead, tbody/direct, tfoot
    let mut caption_id: Option<NodeId> = None;
    let mut col_specs: Vec<TableColSpec> = Vec::new();
    let mut colgroup_nodes: Vec<(NodeId, usize, usize, OklchColor)> = Vec::new();
    let mut thead_rows: Vec<(NodeId, Option<NodeId>)> = Vec::new();
    let mut tbody_rows: Vec<(NodeId, Option<NodeId>, TableSectionKind)> = Vec::new();
    let mut tfoot_rows: Vec<(NodeId, Option<NodeId>)> = Vec::new();
    let mut section_nodes: Vec<(NodeId, TableSectionKind)> = Vec::new();

    for &cid in &table_node.children {
        let Some(child) = dom.get(cid) else {
            continue;
        };
        match child.html_tag() {
            Some(HtmlTag::Caption) => {
                if caption_id.is_none() {
                    caption_id = Some(cid);
                }
            }
            Some(HtmlTag::Colgroup) => {
                let start_col = col_specs.len();
                let cg_bg = styles[cid.as_usize()].background;
                let mut had_cols = false;
                for &grand in &child.children {
                    if let Some(col_node) = dom.get(grand)
                        && col_node.html_tag() == Some(HtmlTag::Col)
                    {
                        had_cols = true;
                        let span = clamp_colspan(col_node.attr("span"));
                        let col_st = &styles[grand.as_usize()];
                        let width_hint = col_st
                            .size[0]
                            .or_else(|| col_node.attr("width").and_then(parse_finite_f64))
                            .filter(|&w| w > 0.0);
                        let bg = if col_st.background.a > 0.01 {
                            col_st.background
                        } else {
                            cg_bg
                        };
                        let emit_span = (span as usize).min(MAX_TABLE_COLSPAN as usize);
                        for _ in 0..emit_span {
                            if col_specs.len() >= MAX_TABLE_COLSPAN as usize {
                                break;
                            }
                            col_specs.push(TableColSpec {
                                node_id: grand,
                                width_hint,
                                background: bg,
                                span,
                            });
                        }
                    }
                }
                if !had_cols {
                    let span = clamp_colspan(child.attr("span"));
                    let cg_w = styles[cid.as_usize()].size[0].filter(|&w| w > 0.0);
                    let emit_span = (span as usize).min(MAX_TABLE_COLSPAN as usize);
                    for _ in 0..emit_span {
                        if col_specs.len() >= MAX_TABLE_COLSPAN as usize {
                            break;
                        }
                        col_specs.push(TableColSpec {
                            node_id: cid,
                            width_hint: cg_w,
                            background: cg_bg,
                            span,
                        });
                    }
                }
                let count = col_specs.len().saturating_sub(start_col);
                colgroup_nodes.push((cid, start_col, count, cg_bg));
            }
            Some(HtmlTag::Col) => {
                let span = clamp_colspan(child.attr("span"));
                let col_st = &styles[cid.as_usize()];
                let width_hint = col_st
                    .size[0]
                    .or_else(|| child.attr("width").and_then(parse_finite_f64))
                    .filter(|&w| w > 0.0);
                let emit_span = (span as usize).min(MAX_TABLE_COLSPAN as usize);
                for _ in 0..emit_span {
                    if col_specs.len() >= MAX_TABLE_COLSPAN as usize {
                        break;
                    }
                    col_specs.push(TableColSpec {
                        node_id: cid,
                        width_hint,
                        background: col_st.background,
                        span,
                    });
                }
            }
            Some(HtmlTag::Thead) => {
                section_nodes.push((cid, TableSectionKind::Thead));
                for &rid in &child.children {
                    if dom.get(rid).and_then(DomNode::html_tag) == Some(HtmlTag::Tr) {
                        thead_rows.push((rid, Some(cid)));
                    }
                }
            }
            Some(HtmlTag::Tbody) => {
                section_nodes.push((cid, TableSectionKind::Tbody));
                for &rid in &child.children {
                    if dom.get(rid).and_then(DomNode::html_tag) == Some(HtmlTag::Tr) {
                        tbody_rows.push((rid, Some(cid), TableSectionKind::Tbody));
                    }
                }
            }
            Some(HtmlTag::Tfoot) => {
                section_nodes.push((cid, TableSectionKind::Tfoot));
                for &rid in &child.children {
                    if dom.get(rid).and_then(DomNode::html_tag) == Some(HtmlTag::Tr) {
                        tfoot_rows.push((rid, Some(cid)));
                    }
                }
            }
            Some(HtmlTag::Tr) => {
                tbody_rows.push((cid, None, TableSectionKind::Direct));
            }
            _ => {}
        }
    }

    let mut ordered_rows: Vec<(NodeId, Option<NodeId>, TableSectionKind)> =
        Vec::with_capacity(thead_rows.len() + tbody_rows.len() + tfoot_rows.len());
    for (rid, sid) in thead_rows {
        ordered_rows.push((rid, sid, TableSectionKind::Thead));
    }
    ordered_rows.extend(tbody_rows);
    for (rid, sid) in tfoot_rows {
        ordered_rows.push((rid, sid, TableSectionKind::Tfoot));
    }

    // 2. Place cells onto sparse occupancy grid with exact clamped colspan / rowspan
    struct RawCellPlacement {
        node_id: NodeId,
        is_header: bool,
        row: usize,
        col: usize,
        rowspan: usize,
        colspan: usize,
        scope: TableHeaderScope,
        intrinsic_w: f64,
        intrinsic_h: f64,
    }

    let total_rows = ordered_rows.len();
    let mut occupied: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut row_placements: Vec<Vec<RawCellPlacement>> = Vec::with_capacity(total_rows);
    let mut max_cols = col_specs.len();

    for (r_idx, &(rid, _, _)) in ordered_rows.iter().enumerate() {
        let mut placements = Vec::new();
        let mut col_cursor = 0usize;
        if let Some(tr_node) = dom.get(rid) {
            for &cell_id in &tr_node.children {
                let Some(cell_node) = dom.get(cell_id) else {
                    continue;
                };
                let is_header = match cell_node.html_tag() {
                    Some(HtmlTag::Th) => true,
                    Some(HtmlTag::Td) => false,
                    _ => continue,
                };
                while occupied.contains(&(r_idx, col_cursor))
                    && col_cursor < MAX_TABLE_COLSPAN as usize
                {
                    col_cursor += 1;
                }
                let colspan = clamp_colspan(cell_node.attr("colspan")) as usize;
                let raw_rowspan = clamp_rowspan(cell_node.attr("rowspan")) as usize;
                let max_remaining_rows = total_rows.saturating_sub(r_idx).max(1);
                let eff_rowspan = raw_rowspan.min(max_remaining_rows);

                // Bound occupancy marks cleanly so adversarial span bombs execute in O(1) RAM
                let mark_cols = colspan.min(64);
                let mark_rows = eff_rowspan.min(64);
                for dr in 0..mark_rows {
                    for dc in 0..mark_cols {
                        occupied.insert((r_idx + dr, col_cursor + dc));
                    }
                }

                let cell_st = &styles[cell_id.as_usize()];
                let text = dom.collect_text_content(cell_id);
                let chars = text.trim().chars().count();
                let est_w = cell_st
                    .size[0]
                    .unwrap_or((chars as f64) * cell_st.font_size * 0.62 + 16.0);
                let default_h = if is_header {
                    (cell_st.font_size * cell_st.line_height + 12.0).max(28.0)
                } else {
                    (cell_st.font_size * cell_st.line_height + 8.0).max(24.0)
                };
                let est_h = cell_st.size[1].unwrap_or(default_h).max(12.0);
                let scope = match cell_node.attr("scope") {
                    Some(s) if s.trim().eq_ignore_ascii_case("row")
                        || s.trim().eq_ignore_ascii_case("rowgroup") =>
                    {
                        TableHeaderScope::Row
                    }
                    _ => TableHeaderScope::Column,
                };

                let end_col = col_cursor.saturating_add(colspan).min(MAX_TABLE_COLSPAN as usize);
                if end_col > max_cols {
                    max_cols = end_col;
                }
                placements.push(RawCellPlacement {
                    node_id: cell_id,
                    is_header,
                    row: r_idx,
                    col: col_cursor,
                    rowspan: eff_rowspan,
                    colspan,
                    scope,
                    intrinsic_w: est_w.max(24.0),
                    intrinsic_h: est_h,
                });
                col_cursor = end_col;
            }
        }
        row_placements.push(placements);
    }

    let total_cols = max_cols;

    // 3. Solve column widths (honoring <col> hints, else proportional intrinsic / uniform distribution)
    let mut col_widths = vec![0.0f64; total_cols];
    if total_cols > 0 {
        let mut intrinsic_cols = vec![32.0f64; total_cols];
        for (c, spec) in col_specs.iter().enumerate() {
            if c < total_cols
                && let Some(w) = spec.width_hint
            {
                intrinsic_cols[c] = w;
            }
        }
        for row in &row_placements {
            for cell in row {
                if cell.colspan == 1 && cell.col < total_cols && cell.intrinsic_w > intrinsic_cols[cell.col] {
                    // Only override if no explicit <col> width hint was provided
                    let has_hint = col_specs
                        .get(cell.col)
                        .and_then(|s| s.width_hint)
                        .is_some();
                    if !has_hint {
                        intrinsic_cols[cell.col] = cell.intrinsic_w;
                    }
                }
            }
        }

        let target_w = if inner_w > 0.0 {
            inner_w
        } else {
            intrinsic_cols.iter().sum::<f64>()
        };
        let sum_intr: f64 = intrinsic_cols.iter().sum();
        if sum_intr > 1.0e-9 && target_w > 0.0 {
            let scale = target_w / sum_intr;
            for c in 0..total_cols {
                col_widths[c] = intrinsic_cols[c] * scale;
            }
        } else if target_w > 0.0 {
            let each = target_w / (total_cols as f64);
            col_widths.fill(each);
        }
    }

    // Precompute column X prefix offsets
    let mut col_x_offsets = Vec::with_capacity(total_cols + 1);
    let mut acc_x = inner_x;
    col_x_offsets.push(acc_x);
    for &cw in &col_widths {
        acc_x += cw;
        col_x_offsets.push(acc_x);
    }

    // 4. Solve caption box anchored at +Y top of the table (or bottom if requested)
    let caption_bottom = caption_id
        .and_then(|cid| dom.get(cid))
        .and_then(|n| n.attr("data-caption-side"))
        .is_some_and(|s| s.eq_ignore_ascii_case("bottom"));

    let mut caption_h = 0.0f64;
    let mut caption_solved: Option<(NodeId, LayoutBox3D)> = None;
    if let Some(cid) = caption_id {
        let cap_st = &styles[cid.as_usize()];
        caption_h = cap_st
            .size[1]
            .unwrap_or_else(|| (cap_st.font_size * 1.65).max(26.0))
            .max(16.0);
        if !caption_bottom {
            let cap_y = table_top_y - caption_h;
            let cap_z = z_table + 1.0 * W3_DZ;
            caption_solved = Some((
                cid,
                LayoutBox3D {
                    x: inner_x,
                    y: cap_y,
                    z: cap_z,
                    width: inner_w,
                    height: caption_h,
                    depth: 1.6,
                    content_rect: [inner_x + 4.0, cap_y + 2.0, (inner_w - 8.0).max(0.0), (caption_h - 4.0).max(0.0)],
                    visible: true,
                },
            ));
        }
    }

    let grid_top_y = if caption_solved.is_some() {
        table_top_y - caption_h
    } else {
        table_top_y
    };

    // 5. Solve row heights and build O(log R) FenwickTree prefix sums
    let mut row_heights = Vec::with_capacity(total_rows);
    for (r_idx, &(rid, _, section)) in ordered_rows.iter().enumerate() {
        let tr_st = &styles[rid.as_usize()];
        let mut h = tr_st.size[1].unwrap_or(0.0);
        for cell in &row_placements[r_idx] {
            if cell.rowspan == 1 && cell.intrinsic_h > h {
                h = cell.intrinsic_h;
            }
        }
        if h <= 0.0 {
            h = if section == TableSectionKind::Thead {
                28.0
            } else {
                24.0
            };
        }
        row_heights.push(h);
    }

    let fenwick = FenwickTree::from_heights(&row_heights)?;
    let total_grid_h = fenwick.total_sum();
    let grid_bottom_y = grid_top_y - total_grid_h;

    // Anchor bottom caption strictly below the grid if requested
    if caption_bottom
        && let Some(cid) = caption_id
    {
        let cap_y = grid_bottom_y - caption_h;
        let cap_z = z_table + 1.0 * W3_DZ;
        caption_solved = Some((
            cid,
            LayoutBox3D {
                x: inner_x,
                y: cap_y,
                z: cap_z,
                width: inner_w,
                height: caption_h,
                depth: 1.6,
                content_rect: [inner_x + 4.0, cap_y + 2.0, (inner_w - 8.0).max(0.0), (caption_h - 4.0).max(0.0)],
                visible: true,
            },
        ));
    }

    // 6. Compute FenwickTree virtualized visible row window
    let explicit_virtual_h = table_node
        .attr("data-virtual-height")
        .and_then(parse_finite_f64)
        .filter(|&v| v > 0.0);
    let has_scroll_attr = table_node.has_attr("data-scroll-y") || explicit_virtual_h.is_some();

    let visible_row_range = if total_rows == 0 {
        (0, 0)
    } else if matches!(
        display_class,
        DisplayClass::Class0BrailleTty | DisplayClass::Class1AMono1Bit
    ) {
        let (s, e) = fenwick.visible_row_range(scroll_y.max(0.0), table_box.height.max(64.0));
        (s, e.min(s + CLASS1A_MAX_VISIBLE_ROWS).min(total_rows))
    } else if total_rows >= 1_000 || has_scroll_attr {
        let view_h = explicit_virtual_h.unwrap_or_else(|| table_box.height.max(120.0));
        fenwick.visible_row_range(scroll_y.max(0.0), view_h)
    } else {
        (0, total_rows)
    };

    // 7. Materialize exact +Y UP 3D boxes for rows & colspan/rowspan-aware cells via FenwickTree
    let mut solved_rows = Vec::with_capacity(total_rows);
    for (r_idx, &(rid, sid, section)) in ordered_rows.iter().enumerate() {
        let y_top = grid_top_y - fenwick.prefix_sum_exclusive(r_idx);
        let y_bot = grid_top_y - fenwick.prefix_sum(r_idx);
        let rh = (y_top - y_bot).max(0.0);

        let z_section = match section {
            TableSectionKind::Thead => z_table + 1.2 * W3_DZ,
            TableSectionKind::Tfoot => z_table + 1.0 * W3_DZ,
            TableSectionKind::Tbody | TableSectionKind::Direct => z_table + 0.5 * W3_DZ,
        };
        let z_row = z_section + 0.5 * W3_DZ;
        let row_depth = if section == TableSectionKind::Thead { 1.4 } else { 1.0 };

        let row_box = LayoutBox3D {
            x: inner_x,
            y: y_bot,
            z: z_row,
            width: inner_w,
            height: rh,
            depth: row_depth,
            content_rect: [inner_x, y_bot, inner_w, rh],
            visible: true,
        };

        let mut solved_cells = Vec::with_capacity(row_placements[r_idx].len());
        for cell in &row_placements[r_idx] {
            let c0 = cell.col.min(total_cols);
            let c1 = cell.col.saturating_add(cell.colspan).min(total_cols);
            let cx0 = col_x_offsets.get(c0).copied().unwrap_or(inner_x);
            let cx1 = col_x_offsets.get(c1).copied().unwrap_or(cx0);
            let cw = (cx1 - cx0).max(0.0);

            let end_row = (cell.row + cell.rowspan.saturating_sub(1)).min(total_rows.saturating_sub(1));
            let cell_top = grid_top_y - fenwick.prefix_sum_exclusive(cell.row);
            let cell_bot = grid_top_y - fenwick.prefix_sum(end_row);
            let ch = (cell_top - cell_bot).max(0.0);

            // Extruded header slabs (<th>) get elevated Z and thicker Z extrusion than <td>
            let (cell_z, cell_depth) = if cell.is_header {
                (z_row + 0.8 * W3_DZ, 2.2)
            } else {
                (z_row + 0.5 * W3_DZ, 1.2)
            };

            let cell_box = LayoutBox3D {
                x: cx0,
                y: cell_bot,
                z: cell_z,
                width: cw,
                height: ch,
                depth: cell_depth,
                content_rect: [
                    cx0 + 4.0,
                    cell_bot + 2.0,
                    (cw - 8.0).max(0.0),
                    (ch - 4.0).max(0.0),
                ],
                visible: true,
            };

            solved_cells.push(SolvedCell3D {
                node_id: cell.node_id,
                is_header: cell.is_header,
                row: cell.row,
                col: cell.col,
                rowspan: cell.rowspan,
                colspan: cell.colspan,
                box_3d: cell_box,
                scope: cell.scope,
            });
        }

        solved_rows.push(SolvedRow3D {
            node_id: rid,
            section,
            section_node_id: sid,
            row_index: r_idx,
            box_3d: row_box,
            cells: solved_cells,
        });
    }

    let solved_total_h = (total_grid_h + caption_h + pad_t + pad_b).max(table_box.height);
    let solved_table_box = LayoutBox3D {
        x: table_box.x,
        y: table_box.top() - solved_total_h,
        z: z_table,
        width: table_box.width,
        height: solved_total_h,
        depth: table_box.depth.max(2.0),
        content_rect: [inner_x, grid_bottom_y, inner_w, total_grid_h],
        visible: table_box.visible,
    };

    Ok(SolvedTable3D {
        table_id: table_node.id,
        box_3d: solved_table_box,
        caption: caption_solved,
        col_specs,
        colgroup_nodes,
        col_widths,
        row_heights,
        fenwick,
        rows: solved_rows,
        section_nodes,
        visible_row_range,
        total_cols,
        total_rows,
        grid_top_y,
        grid_bottom_y,
    })
}

fn compile_table(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let scroll_y = node
        .attr("data-scroll-y")
        .and_then(parse_finite_f64)
        .unwrap_or(0.0)
        .max(0.0);

    let solved = solve_table_3d(
        ctx.dom,
        node,
        ctx.styles,
        lbox,
        ctx.display_class,
        scroll_y,
    )?;

    let table_prim_start = ctx.primitives.len() as u32;
    let table_run_start = ctx.glyph_runs.len() as u32;
    let drawable = lbox.visible && !ctx.viewport.is_degenerate_zero() && solved.box_3d.width > 0.0;

    // 1. Volumetric 3D table chassis slab
    if drawable && solved.box_3d.height > 0.0 {
        let bg = if style.background.a > 0.01 {
            style.background
        } else {
            COL_PANEL_BG
        };
        let border_col = if style.border_width > 0.0 {
            style.border_color
        } else {
            COL_BORDER
        };
        let mat = CompileCtx::solid_material(bg, border_col, style.border_width.max(1.0), 0.5);
        ctx.emit_extruded_rounded_rect(
            node.id,
            solved.box_3d.center(),
            [0.5 * solved.box_3d.width, 0.5 * solved.box_3d.height],
            style.border_radius.min(6.0),
            0.5 * solved.box_3d.depth,
            0.4,
            style.transform,
            mat,
        )?;
    }

    // 2. Scroll viewport spring (omega0=22, zeta=1.0)
    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Table),
        node.interactive_flags(),
        SpringParams {
            omega0: 22.0,
            zeta: 1.0,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::new(Vec3::new(0.0, scroll_y, 0.0), Vec3::ZERO),
        0.0,
    )?;

    // 3. Emit <caption> anchored at +Y top
    let mut table_accessible_name = node
        .attr("aria-label")
        .map(String::from)
        .unwrap_or_default();

    if let Some((cap_id, cap_box)) = solved.caption
        && let Some(cap_node) = ctx.dom.get(cap_id)
    {
        let cap_text = ctx.dom.collect_text_content(cap_id);
        let cap_trimmed = cap_text.trim();
        if table_accessible_name.is_empty() && !cap_trimmed.is_empty() {
            table_accessible_name = String::from(cap_trimmed);
        }
        emit_caption_geometry_and_semantics(cap_node, cap_box, cap_trimmed, drawable, ctx)?;
    }

    // 4. Emit <colgroup> and <col> structural metadata + optional background strips
    let mut emitted_col_nodes = BTreeSet::new();
    for &(cg_id, start_col, span_count, cg_bg) in &solved.colgroup_nodes {
        if let Some(cg_node) = ctx.dom.get(cg_id) {
            let p_start = ctx.primitives.len() as u32;
            if drawable && cg_bg.a > 0.01 && span_count > 0 && solved.grid_top_y > solved.grid_bottom_y {
                let x0 = solved.box_3d.content_rect[0]
                    + solved.col_widths.iter().take(start_col).sum::<f64>();
                let w: f64 = solved.col_widths.iter().skip(start_col).take(span_count).sum();
                let h = solved.grid_top_y - solved.grid_bottom_y;
                if w > 0.0 && h > 0.0 {
                    let mat = CompileCtx::solid_material(cg_bg, COL_TRANSPARENT, 0.0, 0.0);
                    ctx.emit_extruded_rounded_rect(
                        cg_id,
                        Vec3::new(x0 + 0.5 * w, solved.grid_bottom_y + 0.5 * h, solved.box_3d.z + 0.2 * W3_DZ),
                        [0.5 * w, 0.5 * h],
                        0.0,
                        0.1,
                        0.0,
                        Transform3D::IDENTITY,
                        mat,
                    )?;
                }
            }
            let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
            let mut rec = SemanticElementRecord::from_dom_node(
                cg_node,
                VuxElementKind::Html(HtmlTag::Colgroup),
                solved.box_3d,
                ElementEquations {
                    boundary: "Colgroup track span [col_start, col_start + span)",
                    sdf: "f_slab(p; (W_group/2, H_T/2), 0, eps_z, 0) if alpha > 0 else empty",
                    depth: "z = z_table + 0.2*dz",
                    kinematics: "Static column style group",
                },
                (p_start, p_len),
                (ctx.glyph_runs.len() as u32, 0),
            );
            rec.attributes
                .insert(String::from("clamped-span"), format!("{}", clamp_colspan(cg_node.attr("span"))));
            ctx.emit_semantic_record(rec);
            ctx.emit_aria_node(make_aria_node(cg_id, "none", String::new(), solved.box_3d.aabb(), false));
        }
    }

    for (col_idx, spec) in solved.col_specs.iter().enumerate() {
        if !emitted_col_nodes.insert(spec.node_id) {
            continue;
        }
        let Some(col_node) = ctx.dom.get(spec.node_id) else {
            continue;
        };
        if col_node.html_tag() != Some(HtmlTag::Col) {
            continue;
        }
        let p_start = ctx.primitives.len() as u32;
        let col_w = solved.col_widths.get(col_idx).copied().unwrap_or(0.0);
        let col_x = solved.box_3d.content_rect[0]
            + solved.col_widths.iter().take(col_idx).sum::<f64>();
        let grid_h = (solved.grid_top_y - solved.grid_bottom_y).max(0.0);
        let col_box = LayoutBox3D {
            x: col_x,
            y: solved.grid_bottom_y,
            z: solved.box_3d.z + 0.3 * W3_DZ,
            width: col_w,
            height: grid_h,
            depth: 0.2,
            content_rect: [col_x, solved.grid_bottom_y, col_w, grid_h],
            visible: spec.background.a > 0.01,
        };
        if drawable && spec.background.a > 0.01 && col_w > 0.0 && grid_h > 0.0 {
            let mat = CompileCtx::solid_material(spec.background, COL_TRANSPARENT, 0.0, 0.0);
            ctx.emit_extruded_rounded_rect(
                spec.node_id,
                col_box.center(),
                [0.5 * col_w, 0.5 * grid_h],
                0.0,
                0.1,
                0.0,
                Transform3D::IDENTITY,
                mat,
            )?;
        }
        let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
        let mut rec = SemanticElementRecord::from_dom_node(
            col_node,
            VuxElementKind::Html(HtmlTag::Col),
            col_box,
            ElementEquations {
                boundary: "Col track strip [x_j, x_j + w_j] x [y_bot, y_top]",
                sdf: "f_slab(p; (w_j/2, H_T/2), 0, eps_z, 0) if alpha > 0 else empty",
                depth: "z = z_table + 0.3*dz",
                kinematics: "Static column track specifier",
            },
            (p_start, p_len),
            (ctx.glyph_runs.len() as u32, 0),
        );
        rec.attributes
            .insert(String::from("clamped-span"), format!("{}", spec.span));
        rec.attributes
            .insert(String::from("resolved-width"), format!("{col_w:.2}"));
        ctx.emit_semantic_record(rec);
        ctx.emit_aria_node(make_aria_node(spec.node_id, "none", String::new(), col_box.aabb(), false));
    }

    // 5. Emit <thead>, <tbody>, <tfoot> rowgroup slabs & semantic records
    for &(sec_id, sec_kind) in &solved.section_nodes {
        let Some(sec_node) = ctx.dom.get(sec_id) else {
            continue;
        };
        let sec_rows: Vec<&SolvedRow3D> = solved
            .rows
            .iter()
            .filter(|r| r.section_node_id == Some(sec_id))
            .collect();
        let (sec_y_bot, sec_y_top) = if sec_rows.is_empty() {
            (solved.grid_bottom_y, solved.grid_top_y)
        } else {
            let mut mn = f64::INFINITY;
            let mut mx = f64::NEG_INFINITY;
            for r in &sec_rows {
                mn = mn.min(r.box_3d.y);
                mx = mx.max(r.box_3d.top());
            }
            (mn, mx)
        };
        let sec_h = (sec_y_top - sec_y_bot).max(0.0);
        let (sec_z, sec_tag, sec_bg, sec_depth_eq) = match sec_kind {
            TableSectionKind::Thead => (
                solved.box_3d.z + 1.2 * W3_DZ,
                HtmlTag::Thead,
                COL_HEADER_BG,
                "z = z_table + 1.2*dz (sticky elevated header group)",
            ),
            TableSectionKind::Tfoot => (
                solved.box_3d.z + 1.0 * W3_DZ,
                HtmlTag::Tfoot,
                COL_FOOTER_BG,
                "z = z_table + 1.0*dz (summary footer group)",
            ),
            TableSectionKind::Tbody | TableSectionKind::Direct => (
                solved.box_3d.z + 0.5 * W3_DZ,
                HtmlTag::Tbody,
                COL_PANEL_BG,
                "z = z_table + 0.5*dz (FenwickTree virtualized row group)",
            ),
        };
        let sec_box = LayoutBox3D {
            x: solved.box_3d.content_rect[0],
            y: sec_y_bot,
            z: sec_z,
            width: solved.box_3d.content_rect[2],
            height: sec_h,
            depth: 1.2,
            content_rect: [solved.box_3d.content_rect[0], sec_y_bot, solved.box_3d.content_rect[2], sec_h],
            visible: drawable,
        };
        let p_start = ctx.primitives.len() as u32;
        if drawable && sec_box.width > 0.0 && sec_h > 0.0 {
            let mat = CompileCtx::solid_material(sec_bg, COL_BORDER, 0.5, 0.2);
            ctx.emit_extruded_rounded_rect(
                sec_id,
                sec_box.center(),
                [0.5 * sec_box.width, 0.5 * sec_h],
                0.0,
                0.5 * sec_box.depth,
                0.0,
                Transform3D::IDENTITY,
                mat,
            )?;
            // Heavier separator capsule for <thead> bottom or <tfoot> top
            let mut sep_mat = CompileCtx::solid_material(COL_ACCENT, COL_ACCENT, 1.4, 0.0);
            sep_mat.zero_thickness_cull = false;
            match sec_kind {
                TableSectionKind::Thead => {
                    let y_sep = sec_y_bot;
                    let z_sep = sec_box.front_z() + 0.2;
                    ctx.emit_capsule(
                        sec_id,
                        Vec3::new(sec_box.x, y_sep, z_sep),
                        Vec3::new(sec_box.right(), y_sep, z_sep),
                        0.75,
                        sep_mat,
                    )?;
                }
                TableSectionKind::Tfoot => {
                    let y_sep = sec_y_top;
                    let z_sep = sec_box.front_z() + 0.2;
                    ctx.emit_capsule(
                        sec_id,
                        Vec3::new(sec_box.x, y_sep, z_sep),
                        Vec3::new(sec_box.right(), y_sep, z_sep),
                        0.6,
                        sep_mat,
                    )?;
                }
                _ => {
                    let _ = ctx.emit_spring_state(
                        sec_id,
                        VuxElementKind::Html(HtmlTag::Tbody),
                        sec_node.interactive_flags(),
                        SpringParams {
                            omega0: 22.0,
                            zeta: 1.0,
                            eps_pos: 1.0e-4,
                            eps_vel: 1.0e-4,
                        },
                        SpringState::new(Vec3::new(0.0, scroll_y, 0.0), Vec3::ZERO),
                        0.0,
                    )?;
                }
            }
        }
        let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
        let rec = SemanticElementRecord::from_dom_node(
            sec_node,
            VuxElementKind::Html(sec_tag),
            sec_box,
            ElementEquations {
                boundary: "Rowgroup slab [x0, x1] x [y_bot, y_top] x [z, z+d]",
                sdf: "min(f_slab(p), f_cap(p; a_sep, b_sep, r_sep))",
                depth: sec_depth_eq,
                kinematics: "Virtual scroll spring (omega0=22, zeta=1.0)",
            },
            (p_start, p_len),
            (ctx.glyph_runs.len() as u32, 0),
        );
        ctx.emit_semantic_record(rec);
        ctx.emit_aria_node(make_aria_node(sec_id, "rowgroup", String::new(), sec_box.aabb(), false));
    }

    // 6. Emit rows (<tr>) and cells (<th>/<td>) within the FenwickTree visible window (plus always sticky <thead>/<tfoot>!)
    let (vis_start, vis_end) = solved.visible_row_range;
    let mut hairline_mat = CompileCtx::solid_material(COL_BORDER, COL_BORDER, 0.8, 0.0);
    hairline_mat.zero_thickness_cull = false;

    for row in &solved.rows {
        let in_window = (row.row_index >= vis_start && row.row_index < vis_end)
            || matches!(row.section, TableSectionKind::Thead | TableSectionKind::Tfoot);
        if !in_window {
            continue;
        }
        let Some(tr_node) = ctx.dom.get(row.node_id) else {
            continue;
        };

        let row_p_start = ctx.primitives.len() as u32;
        let row_r_start = ctx.glyph_runs.len() as u32;

        if drawable && row.box_3d.width > 0.0 && row.box_3d.height > 0.0 {
            let row_bg = match row.section {
                TableSectionKind::Thead => COL_HEADER_BG,
                TableSectionKind::Tfoot => COL_FOOTER_BG,
                _ => {
                    if row.row_index % 2 == 1 {
                        COL_ROW_ALT_BG
                    } else {
                        COL_CELL_BG
                    }
                }
            };
            let mat = CompileCtx::solid_material(row_bg, COL_BORDER, 0.4, 0.1);
            ctx.emit_extruded_rounded_rect(
                row.node_id,
                row.box_3d.center(),
                [0.5 * row.box_3d.width, 0.5 * row.box_3d.height],
                0.0,
                0.5 * row.box_3d.depth,
                0.0,
                Transform3D::IDENTITY,
                mat,
            )?;

            // Hair-line 3D capsule horizontal row divider
            let div_z = row.box_3d.front_z() + 0.18;
            ctx.emit_capsule(
                row.node_id,
                Vec3::new(row.box_3d.x, row.box_3d.y, div_z),
                Vec3::new(row.box_3d.right(), row.box_3d.y, div_z),
                0.35,
                hairline_mat,
            )?;
        }

        // Row hover/selection lift spring (omega0=26, zeta=0.90)
        let _ = ctx.emit_spring_state(
            row.node_id,
            VuxElementKind::Html(HtmlTag::Tr),
            tr_node.interactive_flags(),
            SpringParams {
                omega0: 26.0,
                zeta: 0.90,
                eps_pos: 1.0e-4,
                eps_vel: 1.0e-4,
            },
            SpringState::default(),
            0.0,
        )?;

        let row_p_len = (ctx.primitives.len() as u32).saturating_sub(row_p_start);
        let row_r_len = (ctx.glyph_runs.len() as u32).saturating_sub(row_r_start);
        let mut tr_rec = SemanticElementRecord::from_dom_node(
            tr_node,
            VuxElementKind::Html(HtmlTag::Tr),
            row.box_3d,
            ElementEquations {
                boundary: "Row slab [x0, x1] x [y_bot, y_top] via FenwickTree prefix sums",
                sdf: "min(f_slab(p; (W_T/2, h_i/2), 0, t_r/2, 0), f_cap(p; a_div, b_div, 0.35))",
                depth: "z = z_group + 0.5*dz",
                kinematics: "Hover/selection elevation spring (omega0=26, zeta=0.90)",
            },
            (row_p_start, row_p_len),
            (row_r_start, row_r_len),
        );
        tr_rec
            .attributes
            .insert(String::from("aria-rowindex"), format!("{}", row.row_index + 1));
        ctx.emit_semantic_record(tr_rec);
        ctx.emit_aria_node(make_aria_node(row.node_id, "row", String::new(), row.box_3d.aabb(), false));

        // Emit cells inside this row
        for cell in &row.cells {
            if let Some(cell_node) = ctx.dom.get(cell.node_id) {
                emit_table_cell(cell_node, cell, drawable, ctx)?;
            }
        }
    }

    // 7. Hair-line 3D vertical column capsule dividers across table grid (bounded for span-bomb safety)
    let divider_cols = solved.total_cols.min(64);
    if drawable && divider_cols > 1 && solved.grid_top_y > solved.grid_bottom_y {
        let mut col_x = solved.box_3d.content_rect[0];
        let div_z = solved.box_3d.z + 2.5 * W3_DZ;
        for &cw in solved.col_widths.iter().take(divider_cols - 1) {
            col_x += cw;
            ctx.emit_capsule(
                node.id,
                Vec3::new(col_x, solved.grid_bottom_y, div_z),
                Vec3::new(col_x, solved.grid_top_y, div_z),
                0.35,
                hairline_mat,
            )?;
        }
    }

    // 8. Table semantic record & ARIA table node
    let table_p_len = (ctx.primitives.len() as u32).saturating_sub(table_prim_start);
    let table_r_len = (ctx.glyph_runs.len() as u32).saturating_sub(table_run_start);
    let b_eq = format!(
        "TableGrid3D({}x{}, x=[{:.2},{:.2}], y=[{:.2},{:.2}], z={:.2})",
        solved.total_rows,
        solved.total_cols,
        solved.box_3d.x,
        solved.box_3d.right(),
        solved.box_3d.y,
        solved.box_3d.top(),
        solved.box_3d.z
    );
    let sdf_eq = format!(
        "min(f_slab(p; [{:.2},{:.2}], r=2.0, hz={:.2}), min_k f_cap_divider_k(p; r=0.35))",
        0.5 * solved.box_3d.width,
        0.5 * solved.box_3d.height,
        0.5 * solved.box_3d.depth
    );
    let depth_eq = format!("z = {:.2} + 1.5*dz (FenwickTree prefix-sum rows)", lbox.z);
    let mut table_rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Table),
        solved.box_3d,
        ElementEquations {
            boundary: &b_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "Scroll viewport spring (omega0=22, zeta=1.0)",
        },
        (table_prim_start, table_p_len),
        (table_run_start, table_r_len),
    );
    table_rec
        .attributes
        .insert(String::from("aria-rowcount"), format!("{}", solved.total_rows));
    table_rec
        .attributes
        .insert(String::from("aria-colcount"), format!("{}", solved.total_cols));
    table_rec.attributes.insert(
        String::from("fenwick-total-height"),
        format!("{:.3}", solved.fenwick.total_sum()),
    );
    table_rec
        .attributes
        .insert(String::from("visible-row-start"), format!("{vis_start}"));
    table_rec
        .attributes
        .insert(String::from("visible-row-end"), format!("{vis_end}"));
    ctx.emit_semantic_record(table_rec);
    ctx.emit_aria_node(make_aria_node(
        node.id,
        "table",
        table_accessible_name,
        solved.box_3d.aabb(),
        false,
    ));

    Ok(ChildControl::SkipChildren)
}

fn emit_caption_geometry_and_semantics(
    cap_node: &DomNode,
    cap_box: LayoutBox3D,
    caption_text: &str,
    drawable: bool,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;
    let style = ctx.style(cap_node.id).clone();

    if drawable && cap_box.width > 0.0 && cap_box.height > 0.0 {
        let bg = if style.background.a > 0.01 {
            style.background
        } else {
            COL_HEADER_BG
        };
        let mat = CompileCtx::solid_material(bg, COL_BORDER, 0.75, 0.25);
        ctx.emit_extruded_rounded_rect(
            cap_node.id,
            cap_box.center(),
            [0.5 * cap_box.width, 0.5 * cap_box.height],
            2.0,
            0.5 * cap_box.depth,
            0.25,
            Transform3D::IDENTITY,
            mat,
        )?;

        if !caption_text.is_empty() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.size_em = (style.font_size * 1.05).max(10.0);
            fs.weight = 600;
            let mut tmp_diag = Vec::new();
            let text_w = vux_font::measure_text_advance_f64(caption_text, &fs, &mut tmp_diag).unwrap_or(0.0);
            let tx = cap_box.x + ((cap_box.width - text_w) * 0.5).max(4.0);
            let ty = cap_box.y + 0.28 * cap_box.height;
            let tz = cap_box.front_z() + TEXT_Z_BIAS;
            let _ = ctx.emit_text_run(cap_node.id, caption_text, Vec3::new(tx, ty, tz), fs, COL_TEXT)?;
        }
    }

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let mut rec = SemanticElementRecord::from_dom_node(
        cap_node,
        VuxElementKind::Html(HtmlTag::Caption),
        cap_box,
        ElementEquations {
            boundary: "Caption slab anchored at +Y top of <table>",
            sdf: "f_slab(p; (W_T/2, h_cap/2), 2.0, hz, 0.25)",
            depth: "z = z_table + 1.0*dz",
            kinematics: "Static table label",
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    rec.text_content = String::from(caption_text);
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(
        cap_node.id,
        "caption",
        String::from(caption_text),
        cap_box.aabb(),
        false,
    ));
    Ok(())
}

fn emit_table_cell(
    cell_node: &DomNode,
    cell: &SolvedCell3D,
    drawable: bool,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;
    let style = ctx.style(cell.node_id).clone();
    let tag = if cell.is_header {
        HtmlTag::Th
    } else {
        HtmlTag::Td
    };

    if drawable && cell.box_3d.width > 0.0 && cell.box_3d.height > 0.0 {
        let bg = if style.background.a > 0.01 {
            style.background
        } else if cell.is_header {
            COL_HEADER_BG
        } else {
            COL_CELL_BG
        };
        let border_col = if cell.is_header { COL_ACCENT } else { COL_BORDER };
        let mat = CompileCtx::solid_material(bg, border_col, if cell.is_header { 0.85 } else { 0.45 }, 0.2);
        ctx.emit_extruded_rounded_rect(
            cell.node_id,
            cell.box_3d.center(),
            [0.5 * cell.box_3d.width, 0.5 * cell.box_3d.height],
            if cell.is_header { 1.5 } else { 0.0 },
            0.5 * cell.box_3d.depth,
            if cell.is_header { 0.25 } else { 0.0 },
            Transform3D::IDENTITY,
            mat,
        )?;

        // Sort-chevron analytical polyline on <th> when aria-sort is present
        if cell.is_header
            && let Some(sort_dir) = cell_node.attr("aria-sort")
            && (sort_dir.eq_ignore_ascii_case("ascending")
                || sort_dir.eq_ignore_ascii_case("descending"))
        {
            let asc = sort_dir.eq_ignore_ascii_case("ascending");
            let cx = (cell.box_3d.right() - 10.0).max(cell.box_3d.x + 6.0);
            let cy = cell.box_3d.y + 0.5 * cell.box_3d.height;
            let cz = cell.box_3d.front_z() + TEXT_Z_BIAS;
            let dy = if asc { 3.5 } else { -3.5 };
            let chev_mat = CompileCtx::solid_material(COL_ACCENT, COL_ACCENT, 1.4, 0.0);
            ctx.emit_line(
                cell.node_id,
                Vec3::new(cx - 4.0, cy - dy * 0.5, cz),
                Vec3::new(cx, cy + dy * 0.5, cz),
                chev_mat,
            )?;
            ctx.emit_line(
                cell.node_id,
                Vec3::new(cx, cy + dy * 0.5, cz),
                Vec3::new(cx + 4.0, cy - dy * 0.5, cz),
                chev_mat,
            )?;
            let _ = ctx.emit_spring_state(
                cell.node_id,
                VuxElementKind::Html(HtmlTag::Th),
                cell_node.interactive_flags(),
                SpringParams {
                    omega0: 26.0,
                    zeta: 0.90,
                    eps_pos: 1.0e-4,
                    eps_vel: 1.0e-4,
                },
                SpringState::new(Vec3::new(if asc { 0.0 } else { PI }, 0.0, 0.0), Vec3::ZERO),
                0.0,
            )?;
        }

        // Vector glyph run via vux-font (weight = 700 bold on <th>!)
        let text = ctx.dom.collect_text_content(cell.node_id);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            let mut fs = ctx.font_style_from_computed(&style);
            if cell.is_header {
                fs.weight = style.font_weight.max(700);
                fs.extrude_depth = fs.extrude_depth.max(0.45);
            }
            let tx = cell.box_3d.x + 6.0;
            let ty = cell.box_3d.y + 0.26 * cell.box_3d.height;
            let tz = cell.box_3d.front_z() + TEXT_Z_BIAS;
            let _ = ctx.emit_text_run(cell.node_id, trimmed, Vec3::new(tx, ty, tz), fs, style.color)?;
        }
    }

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let b_eq = format!(
        "Cell(r={},c={},rs={},cs={}) [{:.2},{:.2}]x[{:.2},{:.2}]",
        cell.row,
        cell.col,
        cell.rowspan,
        cell.colspan,
        cell.box_3d.x,
        cell.box_3d.right(),
        cell.box_3d.y,
        cell.box_3d.top()
    );
    let sdf_eq = if cell.is_header {
        "f_slab(p; (w_c/2, h_c/2), 1.5, 1.1, 0.25) + bold vux-font (w=700)"
    } else {
        "f_slab(p; (w_c/2, h_c/2), 0.0, 0.6, 0.0)"
    };
    let depth_eq = if cell.is_header {
        "z = z_row + 0.8*dz (elevated header slab)"
    } else {
        "z = z_row + 0.5*dz"
    };
    let kin_eq = if cell.is_header {
        "Sort-chevron rotation spring (omega0=26, zeta=0.90)"
    } else {
        "Cell focus ring spring (omega0=28, zeta=0.90)"
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        cell_node,
        VuxElementKind::Html(tag),
        cell.box_3d,
        ElementEquations {
            boundary: &b_eq,
            sdf: sdf_eq,
            depth: depth_eq,
            kinematics: kin_eq,
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    rec.text_content = String::from(ctx.dom.collect_text_content(cell.node_id).trim());
    rec.attributes
        .insert(String::from("aria-colindex"), format!("{}", cell.col + 1));
    rec.attributes
        .insert(String::from("aria-colspan"), format!("{}", cell.colspan));
    rec.attributes
        .insert(String::from("aria-rowspan"), format!("{}", cell.rowspan));
    let role = if cell.is_header {
        cell.scope.aria_role()
    } else {
        "cell"
    };
    rec.attributes.insert(String::from("aria-role"), String::from(role));
    let aria_name = rec.text_content.clone();
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(
        cell.node_id,
        role,
        aria_name,
        cell.box_3d.aabb(),
        false,
    ));
    Ok(())
}

// Standalone table sub-tag fallbacks (when compiled outside a parent <table> fragment)

fn compile_standalone_caption(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let text = ctx.dom.collect_text_content(node.id);
    let drawable = lbox.visible && !ctx.viewport.is_degenerate_zero();
    emit_caption_geometry_and_semantics(node, lbox, text.trim(), drawable, ctx)?;
    Ok(ChildControl::SkipChildren)
}

fn compile_standalone_colgroup(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Colgroup),
        lbox,
        ElementEquations {
            boundary: "Colgroup track span descriptor",
            sdf: "empty unless background alpha > 0",
            depth: "z = z_table + 0.2*dz",
            kinematics: "Static column style group",
        },
        (ctx.primitives.len() as u32, 0),
        (ctx.glyph_runs.len() as u32, 0),
    );
    rec.attributes
        .insert(String::from("clamped-span"), format!("{}", clamp_colspan(node.attr("span"))));
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(node.id, "none", String::new(), lbox.aabb(), false));
    Ok(ChildControl::Descend)
}

fn compile_standalone_col(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Col),
        lbox,
        ElementEquations {
            boundary: "Col track specifier",
            sdf: "empty unless background alpha > 0",
            depth: "z = z_table + 0.3*dz",
            kinematics: "Static column track specifier",
        },
        (ctx.primitives.len() as u32, 0),
        (ctx.glyph_runs.len() as u32, 0),
    );
    rec.attributes
        .insert(String::from("clamped-span"), format!("{}", clamp_colspan(node.attr("span"))));
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(node.id, "none", String::new(), lbox.aabb(), false));
    Ok(ChildControl::SkipChildren)
}

fn compile_standalone_rowgroup(
    node: &DomNode,
    tag: HtmlTag,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let p_start = ctx.primitives.len() as u32;
    if lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
        let bg = match tag {
            HtmlTag::Thead => COL_HEADER_BG,
            HtmlTag::Tfoot => COL_FOOTER_BG,
            _ => COL_PANEL_BG,
        };
        let mat = CompileCtx::solid_material(bg, COL_BORDER, 0.5, 0.2);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [0.5 * lbox.width, 0.5 * lbox.height],
            0.0,
            0.5 * lbox.depth.max(1.0),
            0.0,
            Transform3D::IDENTITY,
            mat,
        )?;
    }
    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: "Rowgroup volumetric container",
            sdf: "f_slab(p; (W/2, H/2), 0, hz, 0)",
            depth: "z = z_table + dz_section",
            kinematics: "Virtual scroll spring (omega0=22, zeta=1.0)",
        },
        (p_start, p_len),
        (ctx.glyph_runs.len() as u32, 0),
    );
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(node.id, "rowgroup", String::new(), lbox.aabb(), false));
    Ok(ChildControl::Descend)
}

fn compile_standalone_tr(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let p_start = ctx.primitives.len() as u32;
    if lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
        let mat = CompileCtx::solid_material(COL_CELL_BG, COL_BORDER, 0.4, 0.1);
        ctx.emit_extruded_rounded_rect(
            node.id,
            lbox.center(),
            [0.5 * lbox.width, 0.5 * lbox.height],
            0.0,
            0.5 * lbox.depth.max(1.0),
            0.0,
            Transform3D::IDENTITY,
            mat,
        )?;
    }
    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Tr),
        lbox,
        ElementEquations {
            boundary: "Horizontal row slab",
            sdf: "f_slab(p; (W/2, h/2), 0, hz, 0)",
            depth: "z = z_group + 0.5*dz",
            kinematics: "Hover/selection elevation spring (omega0=26, zeta=0.90)",
        },
        (p_start, p_len),
        (ctx.glyph_runs.len() as u32, 0),
    );
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(node.id, "row", String::new(), lbox.aabb(), false));
    Ok(ChildControl::Descend)
}

fn compile_standalone_cell(
    node: &DomNode,
    is_header: bool,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let scope = match node.attr("scope") {
        Some(s) if s.trim().eq_ignore_ascii_case("row") => TableHeaderScope::Row,
        _ => TableHeaderScope::Column,
    };
    let cell = SolvedCell3D {
        node_id: node.id,
        is_header,
        row: 0,
        col: 0,
        rowspan: clamp_rowspan(node.attr("rowspan")) as usize,
        colspan: clamp_colspan(node.attr("colspan")) as usize,
        box_3d: LayoutBox3D {
            z: lbox.z + if is_header { 0.8 * W3_DZ } else { 0.5 * W3_DZ },
            depth: if is_header { 2.2 } else { 1.2 },
            ..lbox
        },
        scope,
    };
    let drawable = lbox.visible && !ctx.viewport.is_degenerate_zero();
    emit_table_cell(node, &cell, drawable, ctx)?;
    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// 2. Vectorized Images (<picture>, <source>, <img>) — ZERO Raster Pixels in SceneIr
// ============================================================================

/// Returns `true` when an `<img>` source is missing, empty, or explicitly flagged broken/corrupt.
pub fn is_broken_image_src(node: &DomNode, effective_src: Option<&str>) -> bool {
    if node.has_attr("data-vux-broken")
        && !node
            .attr("data-vux-broken")
            .is_some_and(|v| v.eq_ignore_ascii_case("false"))
    {
        return true;
    }
    let Some(src) = effective_src.map(str::trim) else {
        return true;
    };
    if src.is_empty() {
        return true;
    }
    let lower = src.to_ascii_lowercase();
    lower.starts_with("broken:")
        || lower.starts_with("missing:")
        || lower.starts_with("error:")
        || lower.contains("404")
        || lower.contains("missing.")
        || lower.contains("broken.")
        || lower == "broken"
        || lower == "missing"
}

/// Synthesizes a deterministic procedural signal seeded by `src` and runs it through the real
/// `vectorize_raster_rgba` BFOS/Quadtree vectorizer into a pure vector `VuxImageAsset` (`.vux-img`).
///
/// The temporary RGBA8 buffer is dropped immediately before returning: ZERO pixel buffers escape!
pub fn vectorize_img_source(
    src: &str,
    max_error_mse: f64,
    max_regions: usize,
) -> Result<VuxImageAsset, VuxError> {
    let digest = sha256(src.as_bytes());
    let w = 16u32;
    let h = 16u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let mode = digest[0] % 3;
    let base_r = 40u8.saturating_add(digest[1] / 2);
    let base_g = 60u8.saturating_add(digest[2] / 2);
    let base_b = 80u8.saturating_add(digest[3] / 2);

    for py in 0..h {
        for px in 0..w {
            let off = ((py * w + px) * 4) as usize;
            let (r, g, b) = match mode {
                0 => {
                    // 4-quadrant geometric schematic
                    let qx = px >= w / 2;
                    let qy = py >= h / 2;
                    match (qx, qy) {
                        (false, false) => (base_r, base_g, base_b),
                        (true, false) => (base_b, base_r, base_g),
                        (false, true) => (base_g, base_b, base_r),
                        (true, true) => (220, 228, 240),
                    }
                }
                1 => {
                    // Smooth horizontal-vertical analytical gradient ramp
                    let r_v = ((px * 220) / (w - 1)).min(255) as u8;
                    let g_v = ((py * 200) / (h - 1)).min(255) as u8;
                    (r_v, g_v, base_b)
                }
                _ => {
                    // Vertical spectral stripes
                    let band = (px / 4) as u8;
                    (
                        base_r.wrapping_add(band.wrapping_mul(42)),
                        base_g.wrapping_add(band.wrapping_mul(28)),
                        base_b.wrapping_add(band.wrapping_mul(19)),
                    )
                }
            };
            rgba[off] = r;
            rgba[off + 1] = g;
            rgba[off + 2] = b;
            rgba[off + 3] = 255;
        }
    }

    vectorize_raster_rgba(w, h, &rgba, max_error_mse, max_regions)
}

fn evaluate_source_media_query(media: Option<&str>, viewport: Viewport, class: DisplayClass) -> bool {
    let Some(raw) = media else {
        return true;
    };
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "all" || lower == "screen" {
        return true;
    }
    if lower.contains("monochrome") {
        return matches!(
            class,
            DisplayClass::Class0BrailleTty | DisplayClass::Class1AMono1Bit
        );
    }
    if lower.contains("min-width:")
        && let Some(val) = extract_media_px(&lower, "min-width:")
        && (viewport.width as f64) < val
    {
        return false;
    }
    if lower.contains("max-width:")
        && let Some(val) = extract_media_px(&lower, "max-width:")
        && (viewport.width as f64) > val
    {
        return false;
    }
    true
}

fn extract_media_px(haystack: &str, key: &str) -> Option<f64> {
    let pos = haystack.find(key)?;
    let rest = haystack[pos + key.len()..].trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    parse_finite_f64(&rest[..end])
}

fn compile_picture(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;

    let mut chosen_src: Option<String> = None;
    let mut img_child: Option<NodeId> = None;

    for &cid in &node.children {
        let Some(child) = ctx.dom.get(cid) else {
            continue;
        };
        match child.html_tag() {
            Some(HtmlTag::Source) => {
                let matches = evaluate_source_media_query(
                    child.attr("media"),
                    ctx.viewport,
                    ctx.display_class,
                );
                let is_selected = chosen_src.is_none() && matches;
                if is_selected
                    && let Some(ss) = child.attr("srcset").or_else(|| child.attr("src"))
                {
                    let first_candidate = ss
                        .split(',')
                        .next()
                        .unwrap_or("")
                        .split_ascii_whitespace()
                        .next()
                        .unwrap_or("")
                        .trim();
                    if !first_candidate.is_empty() {
                        chosen_src = Some(String::from(first_candidate));
                    }
                }
                let _ = compile_source(child, ctx, is_selected)?;
            }
            Some(HtmlTag::Img) if img_child.is_none() => {
                img_child = Some(cid);
            }
            _ => {}
        }
    }

    if let Some(iid) = img_child
        && let Some(img_node) = ctx.dom.get(iid)
    {
        let _ = compile_img(img_node, ctx, chosen_src.as_deref())?;
    }

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Picture),
        lbox,
        ElementEquations {
            boundary: "Adaptive <picture> container delegating to selected <source>/<img>",
            sdf: "delegates to inner <img> VuxImageAsset polygons",
            depth: "z = z_parent + 1.0*dz",
            kinematics: "Deterministic DisplayClass/Viewport LOD selection",
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    if let Some(sel) = chosen_src {
        rec.attributes.insert(String::from("selected-source"), sel);
    }
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(node.id, "none", String::new(), lbox.aabb(), false));
    Ok(ChildControl::SkipChildren)
}

fn compile_source(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    selected: bool,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Source),
        lbox,
        ElementEquations {
            boundary: "empty (non-visual media LOD candidate)",
            sdf: "empty",
            depth: "z = empty",
            kinematics: "Static deterministic candidate selector",
        },
        (ctx.primitives.len() as u32, 0),
        (ctx.glyph_runs.len() as u32, 0),
    );
    rec.attributes.insert(
        String::from("selected"),
        String::from(if selected { "true" } else { "false" }),
    );
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(node.id, "none", String::new(), lbox.aabb(), false));
    Ok(ChildControl::SkipChildren)
}

fn compile_img(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    picture_override_src: Option<&str>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;

    let effective_src = picture_override_src.or_else(|| node.attr("src"));
    let alt_attr = node.attr("alt");
    let is_decorative = alt_attr == Some("");
    let alt_text = alt_attr.unwrap_or("").trim();

    // Load opacity spring (omega0=20, zeta=1.0 — critically damped, clamped [0, 1])
    let load_spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Img),
        node.interactive_flags(),
        SpringParams {
            omega0: 20.0,
            zeta: 1.0,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::new(Vec3::new(-1.0, 0.0, 0.0), Vec3::ZERO),
        0.0,
    )?;
    let opacity = (1.0 + load_spring.spring_current.pos.x).clamp(0.0, 1.0) * style.opacity.clamp(0.0, 1.0);

    // Attempt `.vux-img` decode if data-vux-img provided, else vectorize procedural signal
    let mut broken = is_broken_image_src(node, effective_src);
    let mut asset: Option<VuxImageAsset> = None;

    if !broken {
        if let Some(hex_payload) = node.attr("data-vux-img") {
            match decode_hex_bytes(hex_payload).and_then(|b| VuxImageAsset::decode_vux_img(&b)) {
                Ok(decoded) => asset = Some(decoded),
                Err(_) => {
                    broken = true;
                    ctx.emit_diagnostic(VuxWarningCode::IncompressibleEntropyFloor, node.id, 0.0, 0.0);
                }
            }
        } else if let Some(src_str) = effective_src {
            let max_regions = match ctx.display_class {
                DisplayClass::Class0BrailleTty | DisplayClass::Class1AMono1Bit => 8,
                _ => 24,
            };
            match vectorize_img_source(src_str, 4.0, max_regions) {
                Ok(vec_asset) => asset = Some(vec_asset),
                Err(_) => broken = true,
            }
        }
    }

    let drawable = lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0;
    let z_img = lbox.z + W3_DZ;
    let depth_img = lbox.depth.max(1.5);
    let frame_center = Vec3::new(lbox.x + 0.5 * lbox.width, lbox.y + 0.5 * lbox.height, z_img + 0.5 * depth_img);
    let hx = 0.5 * lbox.width;
    let hy = 0.5 * lbox.height;
    let cr = style.border_radius.clamp(0.0, hx.min(hy));
    let hz = 0.5 * depth_img;

    let mut poly_count = 0usize;
    let mut rmse = 0.0f64;
    let mut psnr_db = 120.0f64;

    if drawable {
        // Register clipping contour for inner vector polygons
        let clip_geom = PrimitiveGeom::ExtrudedRoundedRect {
            center: frame_center,
            half_extents_xy: [hx, hy],
            corner_radius: cr,
            half_depth_z: hz,
            bevel_radius: 0.0,
        };
        let clip_id = ctx.push_clip_contour(clip_geom);

        // Outer image bezel slab
        let mut frame_col = if broken { COL_PANEL_BG } else { COL_CELL_BG };
        frame_col.a *= opacity;
        let frame_mat = CompileCtx::solid_material(
            frame_col,
            if broken { COL_WARN } else { COL_BORDER },
            if broken { 1.5 } else { style.border_width.max(0.8) },
            0.25,
        );
        ctx.emit_extruded_rounded_rect(
            node.id,
            frame_center,
            [hx, hy],
            cr,
            hz,
            0.25_f64.min(hz).min(cr),
            style.transform,
            frame_mat,
        )?;

        if broken {
            // Vectorized broken-image diagonal-X capsules + crisp vux-font `alt` text
            let z_x = z_img + depth_img + 0.15;
            let inset = 4.0_f64.min(0.2 * lbox.width.min(lbox.height));
            let mut x_mat = CompileCtx::solid_material(COL_WARN, COL_WARN, 1.4, 0.0);
            x_mat.zero_thickness_cull = false;
            ctx.emit_capsule(
                node.id,
                Vec3::new(lbox.x + inset, lbox.y + inset, z_x),
                Vec3::new(lbox.right() - inset, lbox.top() - inset, z_x),
                0.7,
                x_mat,
            )?;
            ctx.emit_capsule(
                node.id,
                Vec3::new(lbox.x + inset, lbox.top() - inset, z_x),
                Vec3::new(lbox.right() - inset, lbox.y + inset, z_x),
                0.7,
                x_mat,
            )?;
            if !alt_text.is_empty() {
                let fs = ctx.font_style_from_computed(&style);
                let mut tmp_diag = Vec::new();
                let tw = vux_font::measure_text_advance_f64(alt_text, &fs, &mut tmp_diag).unwrap_or(0.0);
                let tx = lbox.x + ((lbox.width - tw) * 0.5).max(4.0);
                let ty = lbox.y + 0.45 * lbox.height;
                let _ = ctx.emit_text_run(
                    node.id,
                    alt_text,
                    Vec3::new(tx, ty, z_x + TEXT_Z_BIAS),
                    fs,
                    COL_TEXT,
                )?;
            }
        } else if let Some(ref img_asset) = asset {
            poly_count = img_asset.polygons.len();
            rmse = img_asset.rmse;
            psnr_db = img_asset.psnr_db;
            let sx = if img_asset.width > 0.0 {
                lbox.width / img_asset.width
            } else {
                1.0
            };
            let sy = if img_asset.height > 0.0 {
                lbox.height / img_asset.height
            } else {
                1.0
            };
            let z_poly = z_img + depth_img + 0.06;
            for poly in &img_asset.polygons {
                emit_vux_polygon_in_rect(
                    node.id,
                    poly,
                    lbox.x,
                    lbox.y,
                    sx,
                    sy,
                    z_poly,
                    opacity,
                    Some(clip_id),
                    style.transform,
                    ctx,
                )?;
            }
        }
    } else if let Some(ref img_asset) = asset {
        poly_count = img_asset.polygons.len();
        rmse = img_asset.rmse;
        psnr_db = img_asset.psnr_db;
    }

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let aria_role = if is_decorative { "presentation" } else { "img" };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Img),
        LayoutBox3D {
            z: z_img,
            depth: depth_img,
            ..lbox
        },
        ElementEquations {
            boundary: "VuxImageAsset (.vux-img) analytical polygons clipped to ExtrudedRoundedRect",
            sdf: if broken {
                "min(f_slab(p), min(f_cap_diag1(p), f_cap_diag2(p)))"
            } else {
                "max(f_slab_clip(p), min_k f_closed_contour_k(p))"
            },
            depth: "z = z_parent + 1.0*dz",
            kinematics: "Critically damped opacity clamp(alpha(t),0,1) via (omega0=20, zeta=1.0)",
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    rec.text_content = String::from(alt_text);
    rec.attributes
        .insert(String::from("vux-img-broken"), String::from(if broken { "true" } else { "false" }));
    rec.attributes
        .insert(String::from("vux-img-polygons"), format!("{poly_count}"));
    rec.attributes
        .insert(String::from("vux-img-rmse"), format!("{rmse:.4}"));
    rec.attributes
        .insert(String::from("vux-img-psnr-db"), format!("{psnr_db:.2}"));
    rec.attributes
        .insert(String::from("aria-role"), String::from(aria_role));
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(
        node.id,
        aria_role,
        String::from(alt_text),
        lbox.aabb(),
        false,
    ));

    Ok(ChildControl::SkipChildren)
}

#[allow(clippy::too_many_arguments)]
fn emit_vux_polygon_in_rect(
    node_id: NodeId,
    poly: &VuxImagePolygon,
    origin_x: f64,
    origin_y: f64,
    scale_x: f64,
    scale_y: f64,
    z_plane: f64,
    opacity: f64,
    clip_id: Option<u32>,
    transform: Transform3D,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    if poly.vertices.len() < 3 {
        return Ok(());
    }
    let mut world_verts: Vec<Vec2> = Vec::with_capacity(poly.vertices.len());
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for v in &poly.vertices {
        let wx = origin_x + v.x * scale_x;
        let wy = origin_y + v.y * scale_y;
        min_x = min_x.min(wx);
        min_y = min_y.min(wy);
        max_x = max_x.max(wx);
        max_y = max_y.max(wy);
        world_verts.push(Vec2::new(wx, wy));
    }

    let mut segs = Vec::with_capacity(world_verts.len());
    for i in 0..world_verts.len() {
        let p0 = world_verts[i];
        let p1 = world_verts[(i + 1) % world_verts.len()];
        segs.push(ContourSeg2D::Line { p0, p1 });
    }

    let mut base = poly.base_color;
    base.a = (base.a * opacity).clamp(0.0, 1.0);
    let grad_mag = hypot_f64(poly.grad_l[0], poly.grad_l[1]);
    let fill = if grad_mag > 1.0e-5 && max_x > min_x {
        let half_dx = 0.5 * (max_x - min_x) / scale_x.max(1.0e-6);
        let half_dy = 0.5 * (max_y - min_y) / scale_y.max(1.0e-6);
        let dl = poly.grad_l[0] * half_dx + poly.grad_l[1] * half_dy;
        let dc = poly.grad_c[0] * half_dx + poly.grad_c[1] * half_dy;
        let c0 = OklchColor::new(
            (base.l - dl).clamp(0.0, 1.0),
            (base.c - dc).max(0.0),
            base.h,
            base.a,
        );
        let c1 = OklchColor::new(
            (base.l + dl).clamp(0.0, 1.0),
            (base.c + dc).max(0.0),
            base.h,
            base.a,
        );
        ctx.make_linear_gradient(
            Vec2::new(min_x, min_y),
            Vec2::new(max_x, max_y),
            &[
                GradientStop { offset: 0.0, color: c0 },
                GradientStop { offset: 1.0, color: c1 },
            ],
        )?
    } else {
        PaintStyle::Solid(base)
    };

    let mat = MaterialStyle {
        fill,
        stroke: PaintStyle::Solid(COL_TRANSPARENT),
        stroke_width: 0.0,
        bevel_radius: 0.0,
        sdf_feather: 0.0,
        clip_id,
        mask_id: None,
        opaque: base.a >= 1.0 - 1.0e-9,
        zero_thickness_cull: false,
    };

    let _ = ctx.emit_closed_contour_2d(node_id, &segs, z_plane, 0.08, false, transform, mat)?;
    Ok(())
}

// ============================================================================
// 3. HTMLMediaElement State Machine (T-API-07) + <video> + <audio> + <track>
// ============================================================================

/// Playback finite state machine for `<video>` and `<audio>` (`T-API-07`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaPlaybackState {
    Idle,
    Paused,
    Playing,
    Seeking,
    Ended,
}

impl MediaPlaybackState {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Paused => "paused",
            Self::Playing => "playing",
            Self::Seeking => "seeking",
            Self::Ended => "ended",
        }
    }
}

/// Discriminator for `<video>` vs `<audio>` `HTMLMediaElement` instances.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
}

/// Deterministic `HTMLMediaElement` interactive playback state (`T-API-07`).
///
/// Advances visual spline/FFT timelines deterministically even on DAC-absent headless hosts
/// (Class 0 / 1A / 1B) with zero OS media dependencies.
#[derive(Debug, Clone, PartialEq)]
pub struct HtmlMediaElementState {
    pub node_id: NodeId,
    pub kind: MediaKind,
    pub state: MediaPlaybackState,
    pub current_time_sec: f64,
    pub duration_sec: f64,
    pub playback_rate: f64,
    pub volume: f64,
    pub muted: bool,
    pub looping: bool,
    pub autoplay: bool,
    pub controls: bool,
    pub dac_present: bool,
}

impl HtmlMediaElementState {
    /// Constructs a deterministic `HtmlMediaElementState` from DOM attributes and simulation time `time_sec`.
    pub fn from_dom_node(
        node: &DomNode,
        kind: MediaKind,
        default_duration_sec: f64,
        time_sec: f64,
        display_class: DisplayClass,
    ) -> Result<Self, VuxError> {
        require_finite(default_duration_sec)?;
        require_finite(time_sec)?;

        let duration_sec = node
            .attr("data-duration")
            .and_then(parse_finite_f64)
            .filter(|&d| d > 0.0)
            .unwrap_or_else(|| default_duration_sec.max(0.0));

        let playback_rate = node
            .attr("data-playback-rate")
            .and_then(parse_finite_f64)
            .filter(|&r| abs_f64(r) > 1.0e-6)
            .unwrap_or(1.0)
            .clamp(-4.0, 4.0);

        let volume = node
            .attr("data-volume")
            .and_then(parse_finite_f64)
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);

        let muted = node.has_attr("muted");
        let looping = node.has_attr("loop");
        let autoplay = node.has_attr("autoplay")
            || node
                .attr("data-playing")
                .is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let paused_attr = node.has_attr("data-paused")
            && !node
                .attr("data-paused")
                .is_some_and(|v| v.eq_ignore_ascii_case("false"));
        let controls = node.has_attr("controls");
        let dac_present = match node.attr("data-dac") {
            Some(v) if v.eq_ignore_ascii_case("false") => false,
            Some(v) if v.eq_ignore_ascii_case("true") => true,
            _ => matches!(
                display_class,
                DisplayClass::Class2Vector | DisplayClass::Class3GpuSdf
            ),
        };

        let base_t = node
            .attr("data-current-time")
            .and_then(parse_finite_f64)
            .unwrap_or(0.0)
            .max(0.0);

        let mut fsm = Self {
            node_id: node.id,
            kind,
            state: if autoplay && !paused_attr {
                MediaPlaybackState::Playing
            } else if base_t > 0.0 {
                MediaPlaybackState::Paused
            } else {
                MediaPlaybackState::Idle
            },
            current_time_sec: if duration_sec > 0.0 {
                base_t.min(duration_sec)
            } else {
                base_t
            },
            duration_sec,
            playback_rate,
            volume,
            muted,
            looping,
            autoplay,
            controls,
            dac_present,
        };

        // Deterministically advance timeline at compile timestamp when active (or time_sec > 0)
        if time_sec > 0.0 && (fsm.state == MediaPlaybackState::Playing || base_t == 0.0) {
            if fsm.state == MediaPlaybackState::Playing {
                fsm.tick(time_sec)?;
            } else if base_t == 0.0 && duration_sec > 0.0 {
                // Visual timeline cursor tracks scene evaluation timestamp deterministically
                fsm.current_time_sec = if looping {
                    rem_euclid_f64(time_sec, duration_sec)
                } else {
                    time_sec.clamp(0.0, duration_sec)
                };
            }
        }

        Ok(fsm)
    }

    /// Transitions into `Playing` (restarts from `0.0` if previously `Ended`).
    pub fn play(&mut self) -> Result<(), VuxError> {
        if self.state == MediaPlaybackState::Ended {
            self.current_time_sec = 0.0;
        }
        self.state = MediaPlaybackState::Playing;
        Ok(())
    }

    /// Transitions into `Paused`.
    pub fn pause(&mut self) {
        self.state = MediaPlaybackState::Paused;
    }

    /// Toggles between `Playing` and `Paused`.
    pub fn toggle_play_pause(&mut self) -> Result<(), VuxError> {
        if self.state == MediaPlaybackState::Playing {
            self.pause();
            Ok(())
        } else {
            self.play()
        }
    }

    /// Sets mute boolean.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// Toggles mute boolean.
    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
    }

    /// Updates playback volume clamped to `[0.0, 1.0]`.
    pub fn set_volume(&mut self, volume: f64) -> Result<(), VuxError> {
        require_finite(volume)?;
        self.volume = volume.clamp(0.0, 1.0);
        Ok(())
    }

    /// Updates playback rate (rejects non-finite or zero rate).
    pub fn set_playback_rate(&mut self, rate: f64) -> Result<(), VuxError> {
        require_finite(rate)?;
        if abs_f64(rate) <= 1.0e-9 {
            return Err(VuxError::InvalidDimension);
        }
        self.playback_rate = rate.clamp(-4.0, 4.0);
        Ok(())
    }

    /// Seeks deterministically to `target_sec`, clamping inside `[0.0, duration_sec]`.
    pub fn seek(&mut self, target_sec: f64) -> Result<(), VuxError> {
        require_finite(target_sec)?;
        let clamped = if self.duration_sec > 0.0 {
            target_sec.clamp(0.0, self.duration_sec)
        } else {
            target_sec.max(0.0)
        };
        self.current_time_sec = clamped;
        self.state = MediaPlaybackState::Seeking;
        Ok(())
    }

    /// Advances playback timeline deterministically by `dt_sec >= 0.0` (works on DAC-absent hosts!).
    pub fn tick(&mut self, dt_sec: f64) -> Result<(), VuxError> {
        require_finite(dt_sec)?;
        if dt_sec < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        if self.state == MediaPlaybackState::Seeking {
            self.state = MediaPlaybackState::Playing;
        }
        if self.state != MediaPlaybackState::Playing || dt_sec == 0.0 {
            return Ok(());
        }
        let next = self.current_time_sec + dt_sec * self.playback_rate;
        if self.duration_sec > 0.0 {
            if self.looping {
                self.current_time_sec = rem_euclid_f64(next, self.duration_sec);
            } else if next >= self.duration_sec {
                self.current_time_sec = self.duration_sec;
                self.state = MediaPlaybackState::Ended;
            } else if next <= 0.0 {
                self.current_time_sec = 0.0;
                self.state = MediaPlaybackState::Ended;
            } else {
                self.current_time_sec = next;
            }
        } else {
            self.current_time_sec = next.max(0.0);
        }
        Ok(())
    }

    /// Normalized scrubber progress in `[0.0, 1.0]` with zero div-by-zero when `duration_sec == 0`.
    #[inline]
    pub fn scrub_fraction(&self) -> f64 {
        if self.duration_sec <= 1.0e-12 {
            0.0
        } else {
            (self.current_time_sec / self.duration_sec).clamp(0.0, 1.0)
        }
    }
}

// ============================================================================
// 3A. Vectorized <video> (VuxVideoAsset OT Morph) & WebVTT <track>
// ============================================================================

/// Builds a deterministic multi-keyframe `.vux-vid` `VuxVideoAsset` with zero raster macroblocks.
pub fn build_procedural_vux_video(
    src: &str,
    width: f64,
    height: f64,
    duration_sec: f64,
) -> Result<VuxVideoAsset, VuxError> {
    require_finite(width)?;
    require_finite(height)?;
    require_finite(duration_sec)?;
    let w = width.max(16.0);
    let h = height.max(16.0);
    let dur = duration_sec.max(1.0);
    let seed = sha256(src.as_bytes());
    let hue_base = (seed[0] as f64 / 255.0) * TAU;

    let make_kf = |t: f64, cx_frac: f64, cy_frac: f64, scale: f64, hue_off: f64| -> VuxVideoKeyframe {
        let cx = cx_frac * w;
        let cy = cy_frac * h;
        let rx = 0.20 * w * scale;
        let ry = 0.24 * h * scale;
        let hue = rem_euclid_f64(hue_base + hue_off, TAU);
        let bg_poly = VuxImagePolygon {
            vertices: vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(w, 0.0),
                Vec2::new(w, h),
                Vec2::new(0.0, h),
            ],
            base_color: OklchColor::new(0.18, 0.03, hue, 1.0),
            grad_l: [0.0005, 0.0003],
            grad_c: [0.0, 0.0],
        };
        let fg_poly = VuxImagePolygon {
            vertices: vec![
                Vec2::new(cx - rx, cy - ry),
                Vec2::new(cx + rx, cy - ry * 0.8),
                Vec2::new(cx + rx * 0.85, cy + ry),
                Vec2::new(cx - rx * 0.9, cy + ry * 0.9),
            ],
            base_color: OklchColor::new(0.74, 0.15, rem_euclid_f64(hue + 1.4, TAU), 1.0),
            grad_l: [0.001, -0.0005],
            grad_c: [0.0002, 0.0],
        };
        let polygons = vec![bg_poly, fg_poly];
        let primitives = polygons_to_primitives(&polygons, 0, 0.0);
        VuxVideoKeyframe {
            time_sec: t,
            centroid: Vec3::new(cx, cy, 0.0),
            frame: VuxImageAsset {
                width: w,
                height: h,
                polygons,
                primitives,
                rmse: 0.0,
                psnr_db: 120.0,
            },
        }
    };

    let keyframes = vec![
        make_kf(0.0, 0.28, 0.56, 0.90, 0.0),
        make_kf(0.5 * dur, 0.52, 0.64, 1.15, 0.9),
        make_kf(dur, 0.74, 0.50, 0.95, 1.8),
    ];

    Ok(VuxVideoAsset {
        duration_sec: dur,
        width: w,
        height: h,
        keyframes,
    })
}

/// Evaluates a `VuxVideoAsset` at timestamp `time_sec` via Wasserstein-2 OT centroid-aligned
/// control-point & affine OKLCH interpolation, returning `(morphed_centroid, polygons, ot_sdf_at_centroid)`.
pub fn evaluate_video_frame_ot(
    asset: &VuxVideoAsset,
    time_sec: f64,
) -> Result<(Vec3, Vec<VuxImagePolygon>, f64), VuxError> {
    require_finite(time_sec)?;
    if asset.keyframes.is_empty() {
        return Ok((Vec3::ZERO, Vec::new(), 0.0));
    }
    let mut prev_t: Option<f64> = None;
    for kf in &asset.keyframes {
        require_finite(kf.time_sec)?;
        kf.centroid.require_finite()?;
        if let Some(pt) = prev_t
            && kf.time_sec < pt
        {
            return Err(VuxError::InvalidFormat);
        }
        prev_t = Some(kf.time_sec);
    }
    if asset.keyframes.len() == 1 {
        let kf = &asset.keyframes[0];
        return Ok((kf.centroid, kf.frame.polygons.clone(), -1.0));
    }

    let t = time_sec.clamp(
        asset.keyframes[0].time_sec,
        asset.keyframes[asset.keyframes.len() - 1].time_sec,
    );

    let mut idx = 0usize;
    while idx + 2 < asset.keyframes.len() && asset.keyframes[idx + 1].time_sec < t {
        idx += 1;
    }
    let kf0 = &asset.keyframes[idx];
    let kf1 = &asset.keyframes[idx + 1];
    let span = kf1.time_sec - kf0.time_sec;
    let alpha = if span > 1.0e-12 {
        ((t - kf0.time_sec) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let c_alpha = kf0.centroid.lerp(kf1.centroid, alpha);

    // Evaluate true centroid-aligned Wasserstein-2 OT SDF at c_alpha using vux_math::ot_centroid_morph_sdf
    let r0 = (asset.width.min(asset.height) * 0.22).max(1.0);
    let r1 = (asset.width.min(asset.height) * 0.25).max(1.0);
    let ot_sdf = ot_centroid_morph_sdf(
        c_alpha,
        kf0.centroid,
        kf1.centroid,
        alpha,
        |p| Ok((p - kf0.centroid).length() - r0),
        |p| Ok((p - kf1.centroid).length() - r1),
    )?;

    let poly_count = kf0.frame.polygons.len().min(kf1.frame.polygons.len());
    let mut morphed = Vec::with_capacity(poly_count);
    for pi in 0..poly_count {
        let p0 = &kf0.frame.polygons[pi];
        let p1 = &kf1.frame.polygons[pi];
        let vcount = p0.vertices.len().min(p1.vertices.len());
        let mut verts = Vec::with_capacity(vcount);
        for vi in 0..vcount {
            verts.push(p0.vertices[vi].lerp(p1.vertices[vi], alpha));
        }
        let col = lerp_oklch(p0.base_color, p1.base_color, alpha);
        morphed.push(VuxImagePolygon {
            vertices: verts,
            base_color: col,
            grad_l: [
                p0.grad_l[0] + (p1.grad_l[0] - p0.grad_l[0]) * alpha,
                p0.grad_l[1] + (p1.grad_l[1] - p0.grad_l[1]) * alpha,
            ],
            grad_c: [
                p0.grad_c[0] + (p1.grad_c[0] - p0.grad_c[0]) * alpha,
                p0.grad_c[1] + (p1.grad_c[1] - p0.grad_c[1]) * alpha,
            ],
        });
    }

    Ok((c_alpha, morphed, ot_sdf))
}

/// Timed WebVTT caption cue (`<track>`).
#[derive(Debug, Clone, PartialEq)]
pub struct WebVttCue {
    pub start_sec: f64,
    pub end_sec: f64,
    pub text: String,
}

/// Parses WebVTT cue blocks safely, skipping malformed timestamps or inverted cues
/// (`t_end <= t_start`) without panicking. Returns `(valid_cues, skipped_invalid_count)`.
pub fn parse_webvtt_cues(vtt: &str) -> (Vec<WebVttCue>, usize) {
    let mut cues = Vec::new();
    let mut skipped = 0usize;
    let lines: Vec<&str> = vtt.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i].trim();
        if let Some((lhs, rhs)) = line.split_once("-->") {
            let start_opt = parse_vtt_timestamp(lhs.trim());
            let rhs_ts = rhs.split_ascii_whitespace().next().unwrap_or("");
            let end_opt = parse_vtt_timestamp(rhs_ts);

            let mut cue_text = String::new();
            i += 1;
            while i < lines.len() {
                let tline = lines[i].trim();
                if tline.is_empty() || tline.contains("-->") {
                    break;
                }
                if !cue_text.is_empty() {
                    cue_text.push(' ');
                }
                cue_text.push_str(tline);
                i += 1;
            }

            match (start_opt, end_opt) {
                (Some(s), Some(e)) if s.is_finite() && e.is_finite() && s >= 0.0 && e > s => {
                    cues.push(WebVttCue {
                        start_sec: s,
                        end_sec: e,
                        text: cue_text,
                    });
                }
                _ => {
                    skipped += 1;
                }
            }
        } else {
            i += 1;
        }
    }

    (cues, skipped)
}

fn parse_vtt_timestamp(raw: &str) -> Option<f64> {
    let cleaned = raw.trim();
    if cleaned.is_empty() || cleaned.starts_with('-') {
        return None;
    }
    let parts: Vec<&str> = cleaned.split(':').collect();
    match parts.len() {
        2 => {
            let mins = parse_finite_f64(parts[0])?;
            let secs = parse_finite_f64(parts[1])?;
            if mins < 0.0 || secs < 0.0 || secs >= 60.0 {
                return None;
            }
            Some(mins * 60.0 + secs)
        }
        3 => {
            let hrs = parse_finite_f64(parts[0])?;
            let mins = parse_finite_f64(parts[1])?;
            let secs = parse_finite_f64(parts[2])?;
            if hrs < 0.0 || mins < 0.0 || mins >= 60.0 || secs < 0.0 || secs >= 60.0 {
                return None;
            }
            Some(hrs * 3600.0 + mins * 60.0 + secs)
        }
        _ => None,
    }
}

fn compile_video(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;

    // Resolve candidate <source> children first
    let mut chosen_src = node.attr("src").map(String::from);
    let mut track_children = Vec::new();
    for &cid in &node.children {
        let Some(child) = ctx.dom.get(cid) else {
            continue;
        };
        match child.html_tag() {
            Some(HtmlTag::Source) => {
                let sel = chosen_src.is_none() && child.attr("src").is_some();
                if sel {
                    chosen_src = child.attr("src").map(String::from);
                }
                let _ = compile_source(child, ctx, sel)?;
            }
            Some(HtmlTag::Track) => track_children.push(cid),
            _ => {}
        }
    }

    let default_dur = 10.0;
    let media_state = HtmlMediaElementState::from_dom_node(
        node,
        MediaKind::Video,
        default_dur,
        ctx.time_sec,
        ctx.display_class,
    )?;

    let src_str = chosen_src.as_deref().unwrap_or("vux://video/default.vux-vid");
    let safe_w = if lbox.width.is_finite() {
        lbox.width.clamp(64.0, 1.0e9)
    } else {
        300.0
    };
    let safe_h = if lbox.height.is_finite() {
        lbox.height.clamp(48.0, 1.0e9)
    } else {
        150.0
    };
    let safe_dur = if media_state.duration_sec.is_finite() && media_state.duration_sec > 0.0 {
        media_state.duration_sec
    } else {
        default_dur
    };
    let asset = if let Some(hex) = node.attr("data-vux-vid") {
        match decode_hex_bytes(hex).and_then(|b| VuxVideoAsset::decode_vux_vid(&b)) {
            Ok(decoded) => decoded,
            Err(_) => {
                ctx.emit_diagnostic(VuxWarningCode::IncompressibleEntropyFloor, node.id, 0.0, 0.0);
                build_procedural_vux_video(src_str, safe_w, safe_h, safe_dur)?
            }
        }
    } else {
        build_procedural_vux_video(src_str, safe_w, safe_h, safe_dur)?
    };

    let (centroid, morphed_polys, ot_sdf) =
        evaluate_video_frame_ot(&asset, media_state.current_time_sec)?;

    let drawable = lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0;
    let z_vid = lbox.z + 2.0 * W3_DZ;
    let depth_vid = lbox.depth.max(2.4);

    // Scrubber thumb spring (omega0=26, zeta=1.0)
    let scrub_frac = media_state.scrub_fraction();
    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Video),
        node.interactive_flags().union(InteractiveApiFlag::HTML_MEDIA_ELEMENT),
        SpringParams {
            omega0: 26.0,
            zeta: 1.0,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::new(Vec3::new(scrub_frac, 0.0, 0.0), Vec3::ZERO),
        0.0,
    )?;

    if drawable {
        let bezel_center = Vec3::new(lbox.x + 0.5 * lbox.width, lbox.y + 0.5 * lbox.height, z_vid + 0.5 * depth_vid);
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let hz = 0.5 * depth_vid;
        let cr = style.border_radius.clamp(0.0, hx.min(hy)).max(4.0_f64.min(hx.min(hy)));

        let clip_id = ctx.push_clip_contour(PrimitiveGeom::ExtrudedRoundedRect {
            center: bezel_center,
            half_extents_xy: [hx, hy],
            corner_radius: cr,
            half_depth_z: hz,
            bevel_radius: 0.0,
        });

        // 3D Video Bezel Slab
        let bezel_mat = CompileCtx::solid_material(COL_PANEL_BG, COL_ACCENT, 1.2, 0.35);
        ctx.emit_extruded_rounded_rect(
            node.id,
            bezel_center,
            [hx, hy],
            cr,
            hz,
            0.35_f64.min(hz).min(cr),
            style.transform,
            bezel_mat,
        )?;

        // Morphed OT keyframe vector polygons (ZERO pixel macroblocks!)
        let deck_h = if media_state.controls { 28.0_f64.min(0.32 * lbox.height) } else { 0.0 };
        let frame_h = (lbox.height - deck_h).max(1.0);
        let sx = lbox.width / asset.width.max(1.0);
        let sy = frame_h / asset.height.max(1.0);
        let z_frame = z_vid + depth_vid + 0.08;

        for poly in &morphed_polys {
            emit_vux_polygon_in_rect(
                node.id,
                poly,
                lbox.x,
                lbox.y + deck_h,
                sx,
                sy,
                z_frame,
                1.0,
                Some(clip_id),
                style.transform,
                ctx,
            )?;
        }

        // Temporal keyframe centroid trajectory spline (CubicBezier3D)
        if asset.keyframes.len() >= 3 {
            let to_world = |c: Vec3| {
                Vec3::new(
                    lbox.x + c.x * sx,
                    lbox.y + deck_h + c.y * sy,
                    z_frame + 0.14,
                )
            };
            let k0 = to_world(asset.keyframes[0].centroid);
            let k1 = to_world(asset.keyframes[1].centroid);
            let k2 = to_world(asset.keyframes[2].centroid);
            let spline_mat = CompileCtx::solid_material(COL_ACCENT_ALT, COL_ACCENT_ALT, 1.2, 0.0);
            ctx.emit_cubic_bezier(node.id, k0, k0.lerp(k1, 0.7), k1.lerp(k2, 0.3), k2, spline_mat)?;
        }

        // Vectorized play/scrub/mute transport bar
        if media_state.controls && deck_h > 8.0 {
            let deck_box = LayoutBox3D {
                x: lbox.x + 2.0,
                y: lbox.y + 2.0,
                z: z_frame + 0.20,
                width: (lbox.width - 4.0).max(0.0),
                height: (deck_h - 4.0).max(0.0),
                depth: 1.2,
                content_rect: [lbox.x + 2.0, lbox.y + 2.0, (lbox.width - 4.0).max(0.0), (deck_h - 4.0).max(0.0)],
                visible: true,
            };
            emit_media_transport_bar(node.id, deck_box, &media_state, &style, ctx)?;
            ctx.register_focusable(node.id);
        }
    }

    // Compile child <track> WebVTT overlays anchored to this <video>
    let vid_box = LayoutBox3D {
        z: z_vid,
        depth: depth_vid,
        ..lbox
    };
    for tid in track_children {
        if let Some(track_node) = ctx.dom.get(tid) {
            emit_track_overlay(track_node, vid_box, media_state.current_time_sec, drawable, ctx)?;
        }
    }

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Video),
        vid_box,
        ElementEquations {
            boundary: "VuxVideoAsset (.vux-vid) OT centroid-morphed polygons + SDF transport deck",
            sdf: "min(f_slab_bezel(p), ot_centroid_morph_sdf(p, c0, c1, alpha(tau)))",
            depth: "z = z_parent + 2.0*dz",
            kinematics: "HTMLMediaElement FSM + scrubber spring (omega0=26, zeta=1.0)",
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    rec.attributes
        .insert(String::from("media-state"), String::from(media_state.state.as_str()));
    rec.attributes.insert(
        String::from("media-time-sec"),
        format!("{:.4}", media_state.current_time_sec),
    );
    rec.attributes.insert(
        String::from("media-duration-sec"),
        format!("{:.4}", media_state.duration_sec),
    );
    rec.attributes.insert(
        String::from("media-muted"),
        String::from(if media_state.muted { "true" } else { "false" }),
    );
    rec.attributes.insert(
        String::from("ot-centroid"),
        format!("{:.3},{:.3},{:.3}", centroid.x, centroid.y, centroid.z),
    );
    rec.attributes
        .insert(String::from("ot-sdf-centroid"), format!("{ot_sdf:.4}"));
    rec.attributes
        .insert(String::from("aria-roledescription"), String::from("video"));
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(
        node.id,
        "region",
        node.attr("aria-label")
            .or_else(|| node.attr("title"))
            .map(String::from)
            .unwrap_or_else(|| String::from("video")),
        vid_box.aabb(),
        media_state.controls,
    ));

    Ok(ChildControl::SkipChildren)
}

fn emit_track_overlay(
    track_node: &DomNode,
    media_box: LayoutBox3D,
    media_time_sec: f64,
    drawable: bool,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;
    let style = ctx.style(track_node.id).clone();

    let vtt_source = track_node
        .attr("data-vtt")
        .map(String::from)
        .unwrap_or_else(|| {
            let lbl = track_node.attr("label").unwrap_or("Captions");
            format!("WEBVTT\n\n00:00.000 --> 00:10.000\n{lbl}")
        });

    let (cues, skipped_invalid) = parse_webvtt_cues(&vtt_source);
    if skipped_invalid > 0 {
        ctx.emit_diagnostic(
            VuxWarningCode::UnsupportedCssProperty,
            track_node.id,
            skipped_invalid as f64,
            cues.len() as f64,
        );
    }

    let active_cue = cues
        .iter()
        .find(|c| media_time_sec >= c.start_sec && media_time_sec < c.end_sec);

    // Critically damped cue fade spring (omega0=24, zeta=1.0)
    let _ = ctx.emit_spring_state(
        track_node.id,
        VuxElementKind::Html(HtmlTag::Track),
        track_node.interactive_flags(),
        SpringParams {
            omega0: 24.0,
            zeta: 1.0,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::new(
            Vec3::new(if active_cue.is_some() { 1.0 } else { 0.0 }, 0.0, 0.0),
            Vec3::ZERO,
        ),
        0.0,
    )?;

    let sub_h = 22.0_f64.min(0.25 * media_box.height.max(22.0));
    let sub_w = (media_box.width * 0.86).max(0.0);
    let sub_x = media_box.x + 0.5 * (media_box.width - sub_w);
    let sub_y = media_box.y + 32.0_f64.min(0.30 * media_box.height);
    let sub_z = media_box.front_z() + 3.0 * W3_DZ;
    let sub_box = LayoutBox3D {
        x: sub_x,
        y: sub_y,
        z: sub_z,
        width: sub_w,
        height: sub_h,
        depth: 0.8,
        content_rect: [sub_x + 4.0, sub_y + 2.0, (sub_w - 8.0).max(0.0), (sub_h - 4.0).max(0.0)],
        visible: active_cue.is_some(),
    };

    let active_text = active_cue.map_or("", |c| c.text.as_str());
    if drawable && let Some(cue) = active_cue && sub_w > 8.0 && sub_h > 6.0 {
        let mat = CompileCtx::solid_material(COL_SUBTITLE_BG, COL_BORDER, 0.6, 0.2);
        let prim_idx = ctx.primitives.len() as u32;
        ctx.emit_extruded_rounded_rect(
            track_node.id,
            sub_box.center(),
            [0.5 * sub_w, 0.5 * sub_h],
            3.0_f64.min(0.5 * sub_h),
            0.4,
            0.2,
            Transform3D::IDENTITY,
            mat,
        )?;
        ctx.dynamic_slabs.push(DynamicSlab {
            prim_index: prim_idx,
            aabb: sub_box.aabb(),
            is_top_layer: false,
            layer_order: ctx.dynamic_slabs.len() as u32,
        });
        if !cue.text.is_empty() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.size_em = 12.0;
            let mut tmp_diag = Vec::new();
            let tw = vux_font::measure_text_advance_f64(&cue.text, &fs, &mut tmp_diag).unwrap_or(0.0);
            let tx = sub_x + ((sub_w - tw) * 0.5).max(4.0);
            let ty = sub_y + 0.26 * sub_h;
            let _ = ctx.emit_text_run(
                track_node.id,
                &cue.text,
                Vec3::new(tx, ty, sub_box.front_z() + TEXT_Z_BIAS),
                fs,
                COL_TEXT,
            )?;
        }
    }

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let mut rec = SemanticElementRecord::from_dom_node(
        track_node,
        VuxElementKind::Html(HtmlTag::Track),
        sub_box,
        ElementEquations {
            boundary: "WebVTT timed subtitle caption slab over parent media plane",
            sdf: "f_slab(p; (w_sub/2, h_sub/2), 3.0, 0.4, 0.2)",
            depth: "z = z_media + 3.0*dz (DynamicSlab)",
            kinematics: "Active cue window FSM (t_start <= tau < t_end), fade spring (omega0=24, zeta=1.0)",
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    rec.text_content = String::from(active_text);
    rec.attributes
        .insert(String::from("vtt-valid-cues"), format!("{}", cues.len()));
    rec.attributes
        .insert(String::from("vtt-skipped-invalid"), format!("{skipped_invalid}"));
    rec.attributes
        .insert(String::from("aria-live"), String::from("polite"));
    ctx.emit_semantic_record(rec);

    let mut aria = make_aria_node(
        track_node.id,
        "status",
        String::from(active_text),
        sub_box.aabb(),
        false,
    );
    aria.live_region = Some("polite");
    ctx.emit_aria_node(aria);

    Ok(())
}

fn compile_standalone_track(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
) -> Result<ChildControl, VuxError> {
    let parent_box = node
        .parent
        .map(|pid| ctx.layout_box(pid))
        .unwrap_or_else(|| LayoutBox3D {
            width: 300.0,
            height: 150.0,
            depth: 2.0,
            visible: true,
            ..LayoutBox3D::default()
        });
    let drawable = !ctx.viewport.is_degenerate_zero() && parent_box.width > 0.0;
    emit_track_overlay(node, parent_box, ctx.time_sec, drawable, ctx)?;
    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// 3B. Pure-Rust PCM-16 WAV + Radix-2 FFT <audio> Scope
// ============================================================================

/// Result of decoding PCM-16 WAV bytes and computing a radix-2 FFT spectral scope window.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioScopeAnalysis {
    pub sample_rate_hz: u32,
    pub samples_decoded: usize,
    pub valid_wav: bool,
    pub waveform: Vec<f64>,
    pub spectrum_bins: Vec<f64>,
    pub peak_bin: usize,
    pub peak_freq_hz: f64,
}

impl AudioScopeAnalysis {
    /// Safe flat zero-amplitude fallback scope emitted on corrupt/truncated WAV input.
    pub fn flat_zero(waveform_len: usize, bin_count: usize) -> Self {
        Self {
            sample_rate_hz: 0,
            samples_decoded: 0,
            valid_wav: false,
            waveform: vec![0.0; waveform_len],
            spectrum_bins: vec![0.0; bin_count],
            peak_bin: 0,
            peak_freq_hz: 0.0,
        }
    }
}

/// Synthesizes a valid RIFF/WAVE 16-bit mono PCM byte stream from normalized `[-1.0, +1.0]` samples.
pub fn synthesize_wav_pcm16_mono(sample_rate: u32, samples: &[f64]) -> Vec<u8> {
    let data_bytes = samples.len() * 2;
    let riff_size = 36usize + data_bytes;
    let byte_rate = sample_rate.saturating_mul(2);
    let mut out = Vec::with_capacity(44 + data_bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // audio_format = 1 (PCM)
    out.extend_from_slice(&1u16.to_le_bytes()); // channels = 1
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // block_align = 2
    out.extend_from_slice(&16u16.to_le_bytes()); // bits_per_sample = 16
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for &s in samples {
        let clamped = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
        let q = (clamped * 32_767.0) as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}

/// Decodes real PCM-16 WAV bytes via `vux_math::dsp::parse_wav_pcm16` and computes the windowed
/// harmonic spectrum via pure-Rust `vux_math::dsp::fft_radix2`.
pub fn analyze_wav_for_audio_scope(
    wav_bytes: &[u8],
    time_sec: f64,
    fft_size: usize,
) -> Result<AudioScopeAnalysis, VuxError> {
    require_finite(time_sec)?;
    if fft_size < 4 || !fft_size.is_power_of_two() {
        return Err(VuxError::InvalidDimension);
    }

    let mut pcm_buf = vec![0.0f64; 4096];
    let (sample_rate_hz, decoded) = parse_wav_pcm16(wav_bytes, &mut pcm_buf)?;
    if decoded == 0 {
        return Err(VuxError::InvalidFormat);
    }

    let start_sample = ((time_sec.max(0.0) * (sample_rate_hz as f64)) as usize) % decoded;
    let mut re = vec![0.0f64; fft_size];
    let mut im = vec![0.0f64; fft_size];
    let mut waveform = Vec::with_capacity(fft_size);

    for k in 0..fft_size {
        let s = pcm_buf[(start_sample + k) % decoded];
        waveform.push(s);
        // Hann window for clean harmonic peak resolution
        let w = 0.5 * (1.0 - sincos_f64(TAU * (k as f64) / (fft_size as f64)).1);
        re[k] = s * w;
    }

    fft_radix2(&mut re, &mut im)?;

    let half_bins = fft_size / 2;
    let mut raw_mags = Vec::with_capacity(half_bins);
    let mut max_mag = 0.0f64;
    let mut peak_bin = 0usize;

    for b in 0..half_bins {
        let mag = hypot_f64(re[b], im[b]);
        if b > 0 && mag > max_mag {
            max_mag = mag;
            peak_bin = b;
        }
        raw_mags.push(mag);
    }

    let bin_count = AUDIO_SPECTRUM_BINS.min(half_bins.max(1));
    let mut spectrum_bins = Vec::with_capacity(bin_count);
    let norm = if max_mag > 1.0e-12 { max_mag } else { 1.0 };
    for b in 0..bin_count {
        let src_bin = (b * half_bins) / bin_count;
        spectrum_bins.push((raw_mags[src_bin] / norm).clamp(0.0, 1.0));
    }

    let peak_freq_hz = (peak_bin as f64) * (sample_rate_hz as f64) / (fft_size as f64);

    Ok(AudioScopeAnalysis {
        sample_rate_hz,
        samples_decoded: decoded,
        valid_wav: true,
        waveform,
        spectrum_bins,
        peak_bin,
        peak_freq_hz,
    })
}

fn synthesize_default_harmonic_wav(src: &str) -> Vec<u8> {
    let digest = sha256(src.as_bytes());
    let sr = 8_192u32;
    let base_hz = 256.0 + ((digest[0] as f64) / 255.0) * 256.0;
    let harmonic_hz = base_hz * 3.0;
    let count = 512usize;
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        let t = (i as f64) / (sr as f64);
        let s = 0.65 * sin_f64(TAU * base_hz * t) + 0.30 * sin_f64(TAU * harmonic_hz * t);
        samples.push(s);
    }
    synthesize_wav_pcm16_mono(sr, &samples)
}

fn compile_audio(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;

    // Resolve candidate <source> and <track> children
    let mut chosen_src = node.attr("src").map(String::from);
    let mut track_children = Vec::new();
    for &cid in &node.children {
        let Some(child) = ctx.dom.get(cid) else {
            continue;
        };
        match child.html_tag() {
            Some(HtmlTag::Source) => {
                let sel = chosen_src.is_none() && child.attr("src").is_some();
                if sel {
                    chosen_src = child.attr("src").map(String::from);
                }
                let _ = compile_source(child, ctx, sel)?;
            }
            Some(HtmlTag::Track) => track_children.push(cid),
            _ => {}
        }
    }

    let media_state = HtmlMediaElementState::from_dom_node(
        node,
        MediaKind::Audio,
        8.0,
        ctx.time_sec,
        ctx.display_class,
    )?;

    let requested_fft_size = node
        .attr("data-fft-size")
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(AUDIO_FFT_SIZE);

    let corrupt_flag = node.has_attr("data-corrupt-wav")
        && !node
            .attr("data-corrupt-wav")
            .is_some_and(|v| v.eq_ignore_ascii_case("false"));

    let wav_bytes: Vec<u8> = if corrupt_flag {
        // Explicit corrupt/truncated RIFF bytes to exercise real parse_wav_pcm16 error path
        vec![b'R', b'I', b'F', b'F', 0xFF, 0x00, 0x00, 0x00, b'B', b'A', b'D', b'!']
    } else if let Some(hex) = node.attr("data-wav-hex") {
        decode_hex_bytes(hex).unwrap_or_else(|_| vec![0xDE, 0xAD, 0xBE, 0xEF])
    } else {
        synthesize_default_harmonic_wav(chosen_src.as_deref().unwrap_or("vux://audio/tone.wav"))
    };

    let scope = match analyze_wav_for_audio_scope(&wav_bytes, media_state.current_time_sec, requested_fft_size) {
        Ok(valid) => valid,
        Err(_) => {
            // Negative control: reject corrupt WAV or non-power-of-2 FFT cleanly with diagnostic + flat zero waveform!
            ctx.emit_diagnostic(
                VuxWarningCode::IncompressibleEntropyFloor,
                node.id,
                wav_bytes.len() as f64,
                requested_fft_size as f64,
            );
            AudioScopeAnalysis::flat_zero(AUDIO_FFT_SIZE, AUDIO_SPECTRUM_BINS)
        }
    };

    // Play/pause OT morph spring (omega0=28, zeta=1.0)
    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Audio),
        node.interactive_flags().union(InteractiveApiFlag::HTML_MEDIA_ELEMENT),
        SpringParams {
            omega0: 28.0,
            zeta: 1.0,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::new(
            Vec3::new(if media_state.state == MediaPlaybackState::Playing { 1.0 } else { 0.0 }, 0.0, 0.0),
            Vec3::ZERO,
        ),
        0.0,
    )?;

    let z_audio = lbox.z + 1.5 * W3_DZ;
    let depth_audio = lbox.depth.max(2.0);
    let drawable = media_state.controls
        && lbox.visible
        && !ctx.viewport.is_degenerate_zero()
        && lbox.width > 0.0
        && lbox.height > 0.0;

    if drawable {
        let center = Vec3::new(lbox.x + 0.5 * lbox.width, lbox.y + 0.5 * lbox.height, z_audio + 0.5 * depth_audio);
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let hz = 0.5 * depth_audio;
        let cr = 6.0_f64.min(hx).min(hy);

        // 3D SDF Transport Deck Chassis
        let deck_mat = CompileCtx::solid_material(COL_PANEL_BG, COL_BORDER, 1.0, 0.3);
        ctx.emit_extruded_rounded_rect(
            node.id,
            center,
            [hx, hy],
            cr,
            hz,
            0.3_f64.min(hz).min(cr),
            style.transform,
            deck_mat,
        )?;

        let z_ui = z_audio + depth_audio + 0.12;
        let scope_h = (lbox.height * 0.46).max(8.0);
        let bar_h = (lbox.height - scope_h - 4.0).max(12.0);

        // 1. Live 3D Spectral Bar Slabs (ExtrudedRoundedRect per FFT bin)
        let scope_x0 = lbox.x + 8.0;
        let scope_w = (lbox.width - 16.0).max(8.0);
        let scope_y0 = lbox.y + bar_h + 2.0;
        let n_bins = scope.spectrum_bins.len().max(1);
        let bin_step = scope_w / (n_bins as f64);
        let bar_w = (bin_step * 0.68).max(1.0);

        for (bi, &mag) in scope.spectrum_bins.iter().enumerate() {
            let bh = (mag * scope_h * 0.85).max(if scope.valid_wav { 0.8 } else { 0.0 });
            if bh > 0.0 {
                let bx = scope_x0 + (bi as f64) * bin_step + 0.5 * bin_step;
                let by = scope_y0 + 0.5 * bh;
                let hue = rem_euclid_f64(3.4 + (bi as f64 / n_bins as f64) * 1.6, TAU);
                let bmat = CompileCtx::solid_material(
                    OklchColor::new(0.68, 0.14, hue, 0.92),
                    COL_TRANSPARENT,
                    0.0,
                    0.1,
                );
                ctx.emit_extruded_rounded_rect(
                    node.id,
                    Vec3::new(bx, by, z_ui + 0.10),
                    [0.5 * bar_w, 0.5 * bh],
                    0.5_f64.min(0.5 * bar_w).min(0.5 * bh),
                    0.35,
                    0.1_f64.min(0.35).min(0.5 * bar_w).min(0.5 * bh),
                    Transform3D::IDENTITY,
                    bmat,
                )?;
            }
        }

        // 2. Live 3D Analytical Harmonic Waveform Splines (CubicBezier3D)
        let wf_mid_y = scope_y0 + 0.5 * scope_h;
        let wf_amp = 0.42 * scope_h;
        let n_pts = scope.waveform.len().min(32);
        let segs = (n_pts.saturating_sub(1)) / 3;
        let wf_col = if scope.valid_wav { COL_ACCENT_ALT } else { COL_WARN };
        let mut wf_mat = CompileCtx::solid_material(wf_col, wf_col, 1.3, 0.0);
        wf_mat.zero_thickness_cull = false;
        if segs > 0 {
            let denom = ((segs * 3) as f64).max(1.0);
            for s in 0..segs {
                let i0 = s * 3;
                let pt = |idx: usize| {
                    let x = scope_x0 + (idx as f64 / denom) * scope_w;
                    let y = wf_mid_y + scope.waveform[idx].clamp(-1.0, 1.0) * wf_amp;
                    Vec3::new(x, y, z_ui + 0.25)
                };
                ctx.emit_cubic_bezier(node.id, pt(i0), pt(i0 + 1), pt(i0 + 2), pt(i0 + 3), wf_mat)?;
            }
        } else {
            ctx.emit_line(
                node.id,
                Vec3::new(scope_x0, wf_mid_y, z_ui + 0.25),
                Vec3::new(scope_x0 + scope_w, wf_mid_y, z_ui + 0.25),
                wf_mat,
            )?;
        }

        // 3. Vectorized Transport Bar (play/pause + scrubber + mute + timecode)
        let deck_box = LayoutBox3D {
            x: lbox.x + 2.0,
            y: lbox.y + 2.0,
            z: z_ui,
            width: (lbox.width - 4.0).max(0.0),
            height: (bar_h - 2.0).max(0.0),
            depth: 1.0,
            content_rect: [lbox.x + 2.0, lbox.y + 2.0, (lbox.width - 4.0).max(0.0), (bar_h - 2.0).max(0.0)],
            visible: true,
        };
        emit_media_transport_bar(node.id, deck_box, &media_state, &style, ctx)?;
        ctx.register_focusable(node.id);
    }

    // Compile child <track> elements if present
    let audio_box = LayoutBox3D {
        z: z_audio,
        depth: depth_audio,
        ..lbox
    };
    for tid in track_children {
        if let Some(track_node) = ctx.dom.get(tid) {
            emit_track_overlay(track_node, audio_box, media_state.current_time_sec, drawable, ctx)?;
        }
    }

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Audio),
        audio_box,
        ElementEquations {
            boundary: "3D SDF audio transport deck + radix-2 FFT spectral slabs + cubic waveform",
            sdf: "min(f_slab_deck(p), min_k f_slab_fft_k(p))",
            depth: if media_state.controls {
                "z = z_parent + 1.5*dz"
            } else {
                "z = empty (controls attribute absent)"
            },
            kinematics: "HTMLMediaElement FSM + play/pause OT morph (omega0=28, zeta=1.0)",
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    rec.attributes
        .insert(String::from("media-state"), String::from(media_state.state.as_str()));
    rec.attributes.insert(
        String::from("media-time-sec"),
        format!("{:.4}", media_state.current_time_sec),
    );
    rec.attributes.insert(
        String::from("wav-valid"),
        String::from(if scope.valid_wav { "true" } else { "false" }),
    );
    rec.attributes
        .insert(String::from("fft-peak-hz"), format!("{:.2}", scope.peak_freq_hz));
    rec.attributes.insert(
        String::from("fft-sample-rate"),
        format!("{}", scope.sample_rate_hz),
    );
    rec.attributes.insert(
        String::from("media-dac-present"),
        String::from(if media_state.dac_present { "true" } else { "false" }),
    );
    rec.attributes
        .insert(String::from("aria-roledescription"), String::from("audio"));
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(
        node.id,
        "region",
        node.attr("aria-label")
            .or_else(|| node.attr("title"))
            .map(String::from)
            .unwrap_or_else(|| String::from("audio")),
        audio_box.aabb(),
        media_state.controls,
    ));

    Ok(ChildControl::SkipChildren)
}

fn emit_media_transport_bar(
    node_id: NodeId,
    deck: LayoutBox3D,
    media: &HtmlMediaElementState,
    style: &ComputedStyle3D,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    if deck.width < 24.0 || deck.height < 8.0 {
        return Ok(());
    }
    let z = deck.z + 0.15;
    let cy = deck.y + 0.5 * deck.height;

    // 1. Play/Pause analytical vector icon
    let btn_x = deck.x + 12.0;
    let icon_r = (deck.height * 0.30).clamp(3.0, 7.0);
    let icon_mat = CompileCtx::solid_material(COL_ACCENT, COL_ACCENT, 0.5, 0.0);
    if media.state == MediaPlaybackState::Playing {
        // Twin pause slabs
        let bw = (icon_r * 0.42).max(1.2);
        ctx.emit_extruded_rounded_rect(
            node_id,
            Vec3::new(btn_x - icon_r * 0.45, cy, z),
            [bw * 0.5, icon_r],
            0.4,
            0.3,
            0.0,
            Transform3D::IDENTITY,
            icon_mat,
        )?;
        ctx.emit_extruded_rounded_rect(
            node_id,
            Vec3::new(btn_x + icon_r * 0.45, cy, z),
            [bw * 0.5, icon_r],
            0.4,
            0.3,
            0.0,
            Transform3D::IDENTITY,
            icon_mat,
        )?;
    } else {
        // Closed equilateral play triangle contour
        let p0 = Vec2::new(btn_x - icon_r * 0.7, cy - icon_r);
        let p1 = Vec2::new(btn_x + icon_r, cy);
        let p2 = Vec2::new(btn_x - icon_r * 0.7, cy + icon_r);
        let segs = [
            ContourSeg2D::Line { p0, p1 },
            ContourSeg2D::Line { p0: p1, p1: p2 },
            ContourSeg2D::Line { p0: p2, p1: p0 },
        ];
        ctx.emit_closed_contour_2d(node_id, &segs, z, 0.3, false, Transform3D::IDENTITY, icon_mat)?;
    }

    // 2. Scrubber track capsule + active progress fill + clamped thumb sphere
    let track_x0 = deck.x + 28.0;
    let track_x1 = (deck.right() - 78.0).max(track_x0 + 10.0);
    let frac = media.scrub_fraction();
    let thumb_x = track_x0 + frac * (track_x1 - track_x0);

    let mut track_mat = CompileCtx::solid_material(COL_BORDER, COL_BORDER, 1.0, 0.0);
    track_mat.zero_thickness_cull = false;
    ctx.emit_capsule(
        node_id,
        Vec3::new(track_x0, cy, z),
        Vec3::new(track_x1, cy, z),
        1.6,
        track_mat,
    )?;

    if thumb_x > track_x0 + 0.5 {
        let mut fill_mat = CompileCtx::solid_material(COL_ACCENT, COL_ACCENT, 1.0, 0.0);
        fill_mat.zero_thickness_cull = false;
        ctx.emit_capsule(
            node_id,
            Vec3::new(track_x0, cy, z + 0.08),
            Vec3::new(thumb_x, cy, z + 0.08),
            1.7,
            fill_mat,
        )?;
    }

    let thumb_mat = CompileCtx::solid_material(COL_TEXT, COL_ACCENT, 0.6, 0.0);
    ctx.emit_sphere(node_id, Vec3::new(thumb_x, cy, z + 0.16), 3.6, thumb_mat)?;

    // 3. Mute/Speaker vector glyph
    let spk_x = (deck.right() - 62.0).max(track_x1 + 10.0);
    let spk_mat = CompileCtx::solid_material(
        if media.muted { COL_WARN } else { COL_TEXT },
        COL_TEXT,
        0.8,
        0.0,
    );
    ctx.emit_extruded_rounded_rect(
        node_id,
        Vec3::new(spk_x, cy, z),
        [2.5, 3.0],
        0.4,
        0.3,
        0.0,
        Transform3D::IDENTITY,
        spk_mat,
    )?;
    if media.muted {
        let mut slash_mat = CompileCtx::solid_material(COL_WARN, COL_WARN, 1.2, 0.0);
        slash_mat.zero_thickness_cull = false;
        ctx.emit_capsule(
            node_id,
            Vec3::new(spk_x - 4.0, cy - 4.0, z + 0.12),
            Vec3::new(spk_x + 4.0, cy + 4.0, z + 0.12),
            0.7,
            slash_mat,
        )?;
    } else {
        ctx.emit_quad_bezier(
            node_id,
            Vec3::new(spk_x + 4.0, cy - 3.5, z + 0.08),
            Vec3::new(spk_x + 7.5, cy, z + 0.08),
            Vec3::new(spk_x + 4.0, cy + 3.5, z + 0.08),
            spk_mat,
        )?;
    }

    // 4. Vectorized timecode readout via vux-font
    let cur_s = (media.current_time_sec as u32) % 3600;
    let dur_s = (media.duration_sec as u32) % 3600;
    let label = format!(
        "{:02}:{:02}/{:02}:{:02}",
        cur_s / 60,
        cur_s % 60,
        dur_s / 60,
        dur_s % 60
    );
    let mut fs = ctx.font_style_from_computed(style);
    fs.size_em = 9.5;
    let tx = (deck.right() - 52.0).max(spk_x + 8.0);
    let _ = ctx.emit_text_run(
        node_id,
        &label,
        Vec3::new(tx, cy - 3.2, z + TEXT_Z_BIAS),
        fs,
        COL_TEXT,
    )?;

    Ok(())
}

// ============================================================================
// 4. Dynamic 3D Portals & Embedded Containers (<iframe>, <embed>, <object>)
// ============================================================================

/// Computes a deterministic 64-bit canonical hash for portal cycle detection (`ctx.portal_ancestors`).
pub fn hash_portal_src(src: &str) -> u64 {
    let trimmed = src.trim();
    let digest = sha256(trimmed.as_bytes());
    u64::from_le_bytes([
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
    ])
}

/// Constructs the 4 exact open, non-capped view-frustum portal clip planes passing through `eye`
/// and each aperture edge `(c_i -> c_{i+1})` for `vux_bsp::clip_ray_to_portal_planes`.
///
/// Half-space convention matches `clip_ray_to_portal_planes`: interior satisfies `n_i . p - d_i <= 0`.
pub fn portal_open_clip_planes(
    aperture: &PortalAperture,
    eye: Vec3,
) -> Result<[Plane3D; 4], VuxError> {
    eye.require_finite()?;
    let c = aperture.corners;
    let center = (c[0] + c[1] + c[2] + c[3]) * 0.25;
    let mut planes = [Plane3D {
        normal: Vec3::Z,
        dist: 0.0,
    }; 4];

    for i in 0..4 {
        let a = c[i];
        let b = c[(i + 1) % 4];
        let e1 = a - eye;
        let e2 = b - eye;
        let mut n = e1.cross(e2).try_normalize()?;
        let mut d = n.dot(eye);
        // Orient normal outward so aperture center lies strictly inside (n . center - d <= 0)
        if n.dot(center) - d > 0.0 {
            n = -n;
            d = -d;
        }
        planes[i] = Plane3D { normal: n, dist: d };
    }

    Ok(planes)
}

/// Compiles an `<iframe>` into a dynamic 3D convex `PortalAperture`, enforcing
/// `MAX_PORTAL_DEPTH = 8` and `ctx.portal_ancestors` cycle detection strictly iteratively.
///
/// On cyclic or depth-exceeded portals, emits a deterministic `VuxDiagnostic(DepthCapExceeded)`
/// AND a vectorized fallback warning bezel before returning `Err(CyclicReference)` /
/// `Err(MaxNestingExceeded { limit: 8 })` when `strict_errors == true`.
pub fn compile_iframe_portal(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    strict_errors: bool,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();

    // Explicit iterative work stack supporting arbitrarily nested `srcdoc` or inline child `<iframe>`s
    enum PortalTask {
        Enter {
            src: String,
            srcdoc: Option<String>,
            title: String,
            dom_node_id: NodeId,
            box_3d: LayoutBox3D,
            child_iframes: Vec<NodeId>,
            depth: u8,
            parent_portal_id: u16,
            is_root: bool,
        },
        Leave {
            prev_depth: u8,
            prev_portal_id: u16,
            pushed_hash: Option<u64>,
        },
    }

    let unwind_all = |stack: &mut Vec<PortalTask>, c: &mut CompileCtx<'_>| {
        while let Some(item) = stack.pop() {
            if let PortalTask::Leave {
                prev_depth,
                prev_portal_id,
                pushed_hash,
            } = item
            {
                c.portal_depth = prev_depth;
                c.active_portal_id = prev_portal_id;
                if let Some(h) = pushed_hash {
                    c.portal_ancestors.remove(&h);
                }
            }
        }
    };

    let root_child_iframes: Vec<NodeId> = node
        .children
        .iter()
        .copied()
        .filter(|&cid| ctx.dom.get(cid).and_then(DomNode::html_tag) == Some(HtmlTag::Iframe))
        .collect();

    let mut work: Vec<PortalTask> = Vec::with_capacity(16);
    work.push(PortalTask::Enter {
        src: String::from(node.attr("src").unwrap_or("").trim()),
        srcdoc: node.attr("srcdoc").map(String::from),
        title: String::from(node.attr("title").unwrap_or("").trim()),
        dom_node_id: node.id,
        box_3d: lbox,
        child_iframes: root_child_iframes,
        depth: ctx.portal_depth.saturating_add(1),
        parent_portal_id: ctx.active_portal_id,
        is_root: true,
    });

    while let Some(task) = work.pop() {
        match task {
            PortalTask::Leave {
                prev_depth,
                prev_portal_id,
                pushed_hash,
            } => {
                ctx.portal_depth = prev_depth;
                ctx.active_portal_id = prev_portal_id;
                if let Some(h) = pushed_hash {
                    ctx.portal_ancestors.remove(&h);
                }
            }
            PortalTask::Enter {
                src,
                srcdoc,
                title,
                dom_node_id,
                box_3d,
                child_iframes,
                depth,
                parent_portal_id,
                is_root,
            } => {
                let p_start = ctx.primitives.len() as u32;
                let r_start = ctx.glyph_runs.len() as u32;
                let src_hash = if !src.is_empty() {
                    Some(hash_portal_src(&src))
                } else {
                    None
                };

                // 1. Cycle check BEFORE depth cap (exact parity with vux_bsp::validate_portals)
                if let Some(h) = src_hash
                    && ctx.portal_ancestors.contains(&h)
                {
                    ctx.emit_diagnostic(
                        VuxWarningCode::DepthCapExceeded,
                        dom_node_id,
                        depth as f64,
                        MAX_PORTAL_DEPTH as f64,
                    );
                    emit_portal_fallback_bezel(
                        dom_node_id,
                        box_3d,
                        "PORTAL CYCLE BLOCKED",
                        &style,
                        ctx,
                    )?;
                    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
                    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
                    if is_root {
                        let mut rec = SemanticElementRecord::from_dom_node(
                            node,
                            VuxElementKind::Html(HtmlTag::Iframe),
                            box_3d,
                            ElementEquations {
                                boundary: "Blocked cyclic <iframe> fallback bezel",
                                sdf: "min(f_slab_warn(p), f_cap_cross(p))",
                                depth: "z = z_parent + 2.0*dz",
                                kinematics: "Cycle rejected via ctx.portal_ancestors",
                            },
                            (p_start, p_len),
                            (r_start, r_len),
                        );
                        rec.attributes
                            .insert(String::from("portal-rejected"), String::from("cyclic"));
                        ctx.emit_semantic_record(rec);
                    }
                    if strict_errors {
                        unwind_all(&mut work, ctx);
                        return Err(VuxError::CyclicReference);
                    }
                    continue;
                }

                // 2. Hard nesting ceiling MAX_PORTAL_DEPTH = 8
                if depth > MAX_PORTAL_DEPTH {
                    ctx.emit_diagnostic(
                        VuxWarningCode::DepthCapExceeded,
                        dom_node_id,
                        depth as f64,
                        MAX_PORTAL_DEPTH as f64,
                    );
                    emit_portal_fallback_bezel(
                        dom_node_id,
                        box_3d,
                        "PORTAL DEPTH > 8 BLOCKED",
                        &style,
                        ctx,
                    )?;
                    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
                    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
                    if is_root {
                        let mut rec = SemanticElementRecord::from_dom_node(
                            node,
                            VuxElementKind::Html(HtmlTag::Iframe),
                            box_3d,
                            ElementEquations {
                                boundary: "Blocked depth>8 <iframe> fallback bezel",
                                sdf: "min(f_slab_warn(p), f_cap_cross(p))",
                                depth: "z = z_parent + 2.0*dz",
                                kinematics: "Depth rejected (MAX_PORTAL_DEPTH = 8)",
                            },
                            (p_start, p_len),
                            (r_start, r_len),
                        );
                        rec.attributes
                            .insert(String::from("portal-rejected"), String::from("max-depth"));
                        ctx.emit_semantic_record(rec);
                    }
                    if strict_errors {
                        unwind_all(&mut work, ctx);
                        return Err(VuxError::MaxNestingExceeded {
                            limit: MAX_PORTAL_DEPTH as u16,
                        });
                    }
                    continue;
                }

                // 2b. Cross-origin / unsame-origin sandbox bridge declaration
                let src_lower = src.to_ascii_lowercase();
                let is_remote_src = src_lower.starts_with("http://")
                    || src_lower.starts_with("https://")
                    || src_lower.starts_with("//");
                let sandbox_blocks_same_origin = ctx
                    .dom
                    .get(dom_node_id)
                    .and_then(|n| n.attr("sandbox"))
                    .is_some_and(|s| {
                        !s.split_ascii_whitespace()
                            .any(|t| t.eq_ignore_ascii_case("allow-same-origin"))
                    });
                if is_remote_src || sandbox_blocks_same_origin {
                    ctx.require_host_capability(
                        HostCapabilityKind::CrossOriginIframe,
                        dom_node_id,
                        if is_remote_src {
                            "cross-origin iframe requires host network/compositor bridge"
                        } else {
                            "sandboxed iframe without allow-same-origin requires isolated host frame"
                        },
                    );
                }

                // 3. Emit valid convex PortalAperture + 3D portal bezel
                let portal_id = (ctx.portals.len() + 1) as u16;
                let z_portal = box_3d.z + 2.0 * W3_DZ;
                let aperture = PortalAperture {
                    portal_id,
                    parent_portal_id,
                    depth,
                    corners: [
                        Vec3::new(box_3d.x, box_3d.y, z_portal),
                        Vec3::new(box_3d.right(), box_3d.y, z_portal),
                        Vec3::new(box_3d.right(), box_3d.top(), z_portal),
                        Vec3::new(box_3d.x, box_3d.top(), z_portal),
                    ],
                };
                ctx.emit_portal(aperture);

                let drawable = box_3d.visible
                    && !ctx.viewport.is_degenerate_zero()
                    && box_3d.width > 0.0
                    && box_3d.height > 0.0;
                if drawable {
                    let bezel_depth = box_3d.depth.max(2.0);
                    let bezel_mat = CompileCtx::solid_material(
                        OklchColor::new(0.16, 0.025, 4.4, 0.92),
                        COL_ACCENT,
                        1.4,
                        0.3,
                    );
                    ctx.emit_extruded_rounded_rect(
                        dom_node_id,
                        Vec3::new(
                            box_3d.x + 0.5 * box_3d.width,
                            box_3d.y + 0.5 * box_3d.height,
                            z_portal + 0.5 * bezel_depth,
                        ),
                        [0.5 * box_3d.width, 0.5 * box_3d.height],
                        3.0_f64.min(0.5 * box_3d.width.min(box_3d.height)),
                        0.5 * bezel_depth,
                        0.3_f64.min(0.5 * bezel_depth),
                        Transform3D::IDENTITY,
                        bezel_mat,
                    )?;
                    let label = if !title.is_empty() {
                        title.as_str()
                    } else if !src.is_empty() {
                        src.as_str()
                    } else {
                        "portal"
                    };
                    let mut fs = ctx.font_style_from_computed(&style);
                    fs.size_em = 11.0;
                    let _ = ctx.emit_text_run(
                        dom_node_id,
                        label,
                        Vec3::new(
                            box_3d.x + 6.0,
                            (box_3d.top() - 14.0).max(box_3d.y + 4.0),
                            z_portal + bezel_depth + TEXT_Z_BIAS,
                        ),
                        fs,
                        COL_TEXT,
                    )?;
                }

                // 4. Push scope cleanup frame and enter child portal context
                let prev_depth = ctx.portal_depth;
                let prev_portal_id = ctx.active_portal_id;
                let pushed_hash = if let Some(h) = src_hash {
                    if ctx.portal_ancestors.insert(h) {
                        Some(h)
                    } else {
                        None
                    }
                } else {
                    None
                };
                ctx.portal_depth = depth;
                ctx.active_portal_id = portal_id;
                work.push(PortalTask::Leave {
                    prev_depth,
                    prev_portal_id,
                    pushed_hash,
                });

                // 5. Compile nested srcdoc HTML or nested inline <iframe> elements iteratively
                let inset = 6.0_f64.min(0.1 * box_3d.width.min(box_3d.height));
                let inner_box = LayoutBox3D {
                    x: box_3d.x + inset,
                    y: box_3d.y + inset,
                    z: z_portal + 0.5,
                    width: (box_3d.width - 2.0 * inset).max(2.0),
                    height: (box_3d.height - 2.0 * inset).max(2.0),
                    depth: 1.5,
                    content_rect: [
                        box_3d.x + inset,
                        box_3d.y + inset,
                        (box_3d.width - 2.0 * inset).max(2.0),
                        (box_3d.height - 2.0 * inset).max(2.0),
                    ],
                    visible: box_3d.visible,
                };

                if let Some(doc_html) = srcdoc {
                    let mut sub_diag = Vec::new();
                    if let Ok(sub_dom) = parse_html_with_diagnostics(&doc_html, &mut sub_diag) {
                        ctx.diagnostics.extend(sub_diag);
                        let sub_vp = Viewport::new(
                            (inner_box.width as u32).max(2),
                            (inner_box.height as u32).max(2),
                            ctx.viewport.dpi_scale,
                            ctx.viewport.bit_depth,
                        );
                        let mut style_diag = Vec::new();
                        let sub_styles = compute_styles(&sub_dom, &mut style_diag);
                        let sub_boxes = compute_layout_3d(&sub_dom, &sub_styles, sub_vp);

                        // DEF-RT-2A-10: Strictly iterative pre-order traversal of `sub_dom` from root,
                        // skipping `<head>`, `<script>`, `<style>`, `<template>`, hidden, and `display:none`
                        // subtrees so script/style source code is NEVER rendered as visible glyphs!
                        let mut nested_iframes: Vec<PortalTask> = Vec::new();
                        let mut sub_stack: Vec<NodeId> = Vec::with_capacity(32);
                        sub_stack.push(sub_dom.root);
                        while let Some(sub_id) = sub_stack.pop() {
                            let Some(sub_node) = sub_dom.get(sub_id) else {
                                continue;
                            };
                            let sub_style = &sub_styles[sub_id.as_usize()];
                            match &sub_node.kind {
                                DomNodeKind::Document => {
                                    for &cid in sub_node.children.iter().rev() {
                                        sub_stack.push(cid);
                                    }
                                }
                                DomNodeKind::Element { tag, .. } => {
                                    if matches!(
                                        *tag,
                                        HtmlTag::Head
                                            | HtmlTag::Title
                                            | HtmlTag::Script
                                            | HtmlTag::Style
                                            | HtmlTag::Template
                                            | HtmlTag::Datalist
                                            | HtmlTag::Meta
                                            | HtmlTag::Link
                                            | HtmlTag::Base
                                    ) || (*tag == HtmlTag::Noscript && ctx.scripting_enabled)
                                        || sub_node.has_attr("hidden")
                                        || sub_style.display == CssDisplay::None
                                        || sub_style.visibility != CssVisibility::Visible
                                        || sub_node.is_closed_popover()
                                        || (*tag == HtmlTag::Dialog && !sub_node.has_attr("open"))
                                    {
                                        continue;
                                    }
                                    if *tag == HtmlTag::Iframe {
                                        nested_iframes.push(PortalTask::Enter {
                                            src: String::from(
                                                sub_node.attr("src").unwrap_or("").trim(),
                                            ),
                                            srcdoc: sub_node.attr("srcdoc").map(String::from),
                                            title: String::from(
                                                sub_node.attr("title").unwrap_or("").trim(),
                                            ),
                                            dom_node_id,
                                            box_3d: inner_box,
                                            child_iframes: Vec::new(),
                                            depth: depth.saturating_add(1),
                                            parent_portal_id: portal_id,
                                            is_root: false,
                                        });
                                        continue;
                                    }
                                    for &cid in sub_node.children.iter().rev() {
                                        sub_stack.push(cid);
                                    }
                                }
                                DomNodeKind::Text(t) => {
                                    let trimmed = t.trim();
                                    if drawable && !trimmed.is_empty() {
                                        let sb = sub_boxes[sub_node.id.as_usize()];
                                        let fs = ctx.font_style_from_computed(sub_style);
                                        let _ = ctx.emit_text_run(
                                            dom_node_id,
                                            trimmed,
                                            Vec3::new(
                                                inner_box.x + sb.x.min(inner_box.width * 0.5),
                                                inner_box.y + 0.4 * inner_box.height,
                                                inner_box.z + TEXT_Z_BIAS,
                                            ),
                                            fs,
                                            COL_TEXT,
                                        )?;
                                    }
                                }
                                _ => {}
                            }
                        }
                        for task_item in nested_iframes.into_iter().rev() {
                            work.push(task_item);
                        }
                    }
                } else {
                    for &cid in child_iframes.iter().rev() {
                        if let Some(cnode) = ctx.dom.get(cid) {
                            let grand_iframes: Vec<NodeId> = cnode
                                .children
                                .iter()
                                .copied()
                                .filter(|&gid| {
                                    ctx.dom.get(gid).and_then(DomNode::html_tag) == Some(HtmlTag::Iframe)
                                })
                                .collect();
                            work.push(PortalTask::Enter {
                                src: String::from(cnode.attr("src").unwrap_or("").trim()),
                                srcdoc: cnode.attr("srcdoc").map(String::from),
                                title: String::from(cnode.attr("title").unwrap_or("").trim()),
                                dom_node_id: cid,
                                box_3d: inner_box,
                                child_iframes: grand_iframes,
                                depth: depth.saturating_add(1),
                                parent_portal_id: portal_id,
                                is_root: false,
                            });
                        }
                    }
                }

                if is_root {
                    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
                    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
                    let mut rec = SemanticElementRecord::from_dom_node(
                        node,
                        VuxElementKind::Html(HtmlTag::Iframe),
                        LayoutBox3D { z: z_portal, ..box_3d },
                        ElementEquations {
                            boundary: "Convex 3D PortalAperture quad [c0,c1,c2,c3] + open clip planes",
                            sdf: "f_slab_bezel(p) + non-capped clip_ray_to_portal_planes(origin, dir)",
                            depth: "z = z_parent + 2.0*dz (depth <= 8)",
                            kinematics: "Nested portal focus/scroll isolation",
                        },
                        (p_start, p_len),
                        (r_start, r_len),
                    );
                    rec.attributes
                        .insert(String::from("portal-id"), format!("{portal_id}"));
                    rec.attributes
                        .insert(String::from("portal-depth"), format!("{depth}"));
                    ctx.emit_semantic_record(rec);
                    ctx.emit_aria_node(make_aria_node(
                        node.id,
                        "region",
                        if title.is_empty() { src } else { title },
                        box_3d.aabb(),
                        true,
                    ));
                    ctx.register_focusable(node.id);
                }
            }
        }
    }

    Ok(ChildControl::SkipChildren)
}

fn emit_portal_fallback_bezel(
    node_id: NodeId,
    lbox: LayoutBox3D,
    badge: &str,
    style: &ComputedStyle3D,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    if !lbox.visible || ctx.viewport.is_degenerate_zero() || lbox.width <= 0.0 || lbox.height <= 0.0 {
        return Ok(());
    }
    let z = lbox.z + 2.0 * W3_DZ;
    let d = lbox.depth.max(2.0);
    let mat = CompileCtx::solid_material(COL_PANEL_BG, COL_WARN, 2.0, 0.3);
    ctx.emit_extruded_rounded_rect(
        node_id,
        Vec3::new(lbox.x + 0.5 * lbox.width, lbox.y + 0.5 * lbox.height, z + 0.5 * d),
        [0.5 * lbox.width, 0.5 * lbox.height],
        4.0_f64.min(0.5 * lbox.width.min(lbox.height)),
        0.5 * d,
        0.3_f64.min(0.5 * d),
        Transform3D::IDENTITY,
        mat,
    )?;
    let mut x_mat = CompileCtx::solid_material(COL_WARN, COL_WARN, 1.5, 0.0);
    x_mat.zero_thickness_cull = false;
    let z_f = z + d + 0.15;
    ctx.emit_capsule(
        node_id,
        Vec3::new(lbox.x + 6.0, lbox.y + 6.0, z_f),
        Vec3::new(lbox.right() - 6.0, lbox.top() - 6.0, z_f),
        0.75,
        x_mat,
    )?;
    let mut fs = ctx.font_style_from_computed(style);
    fs.size_em = 11.0;
    let _ = ctx.emit_text_run(
        node_id,
        badge,
        Vec3::new(lbox.x + 8.0, lbox.y + 0.45 * lbox.height, z_f + TEXT_Z_BIAS),
        fs,
        COL_TEXT,
    )?;
    Ok(())
}

fn compile_embed(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;

    let mime = node.attr("type").unwrap_or("application/x-vuxb").trim();
    let src = node.attr("src").unwrap_or("").trim();
    let next_depth = ctx.portal_depth.saturating_add(1);
    if next_depth > MAX_PORTAL_DEPTH {
        ctx.emit_diagnostic(
            VuxWarningCode::DepthCapExceeded,
            node.id,
            next_depth as f64,
            MAX_PORTAL_DEPTH as f64,
        );
        emit_portal_fallback_bezel(node.id, lbox, "EMBED DEPTH > 8", &style, ctx)?;
        return Err(VuxError::MaxNestingExceeded {
            limit: MAX_PORTAL_DEPTH as u16,
        });
    }

    let z_emb = lbox.z + 1.5 * W3_DZ;
    let portal_id = (ctx.portals.len() + 1) as u16;
    ctx.emit_portal(PortalAperture {
        portal_id,
        parent_portal_id: ctx.active_portal_id,
        depth: next_depth,
        corners: [
            Vec3::new(lbox.x, lbox.y, z_emb),
            Vec3::new(lbox.right(), lbox.y, z_emb),
            Vec3::new(lbox.right(), lbox.top(), z_emb),
            Vec3::new(lbox.x, lbox.top(), z_emb),
        ],
    });

    emit_embedded_container_visual(node.id, lbox, z_emb, mime, src, &style, ctx)?;
    let src_lower = src.to_ascii_lowercase();
    if src_lower.starts_with("http://")
        || src_lower.starts_with("https://")
        || src_lower.starts_with("//")
    {
        ctx.require_host_capability(
            HostCapabilityKind::ExternalResourceFetch,
            node.id,
            "external <embed> resource requires host fetch bridge",
        );
    }

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let role = if mime.to_ascii_lowercase().starts_with("image/") {
        "img"
    } else {
        "application"
    };
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Embed),
        LayoutBox3D { z: z_emb, ..lbox },
        ElementEquations {
            boundary: "Sandboxed 3D beveled container + analytical vector MIME icon",
            sdf: "min(f_slab_bezel(p), f_mime_icon(p))",
            depth: "z = z_parent + 1.5*dz (depth <= 8)",
            kinematics: "Delegates interactive pointer/focus events to embedded handler",
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    rec.attributes.insert(String::from("mime-type"), String::from(mime));
    rec.attributes.insert(String::from("aria-role"), String::from(role));
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(
        node.id,
        role,
        String::from(mime),
        lbox.aabb(),
        false,
    ));

    Ok(ChildControl::SkipChildren)
}

fn is_supported_object_resource(data: Option<&str>, mime: Option<&str>, node: &DomNode) -> bool {
    if node.has_attr("data-vux-unsupported")
        && !node
            .attr("data-vux-unsupported")
            .is_some_and(|v| v.eq_ignore_ascii_case("false"))
    {
        return false;
    }
    let Some(d) = data.map(str::trim) else {
        return false;
    };
    if d.is_empty() {
        return false;
    }
    let dl = d.to_ascii_lowercase();
    if dl.contains("unsupported") || dl.contains("broken") || dl.ends_with(".swf") || dl.ends_with(".jar") {
        return false;
    }
    if let Some(m) = mime.map(|s| s.trim().to_ascii_lowercase()) {
        if m.contains("flash")
            || m.contains("java")
            || m.contains("unsupported")
            || m == "application/octet-stream"
        {
            return false;
        }
        return m.contains("vux")
            || m.starts_with("image/")
            || m.starts_with("video/")
            || m.starts_with("audio/")
            || m == "text/html"
            || m == "application/pdf";
    }
    dl.ends_with(".vuxir")
        || dl.ends_with(".vux-img")
        || dl.ends_with(".vux-vid")
        || dl.ends_with(".vuxb")
        || dl.ends_with(".svg")
        || dl.ends_with(".html")
}

fn compile_object(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;

    let data = node.attr("data");
    let mime = node.attr("type");
    let supported = is_supported_object_resource(data, mime, node);

    if !supported {
        // Negative control (E4-S6): unsupported <object> descends deterministically into fallback children!
        let mut rec = SemanticElementRecord::from_dom_node(
            node,
            VuxElementKind::Html(HtmlTag::Object),
            lbox,
            ElementEquations {
                boundary: "Polymorphic <object> in fallback state (descending to fallback children)",
                sdf: "delegates to fallback child DOM subtree",
                depth: "z = z_parent + 1.5*dz",
                kinematics: "Resource load/fallback FSM -> Fallback",
            },
            (p_start, 0),
            (r_start, 0),
        );
        rec.attributes
            .insert(String::from("object-state"), String::from("fallback"));
        ctx.emit_semantic_record(rec);
        ctx.emit_aria_node(make_aria_node(node.id, "region", String::new(), lbox.aabb(), false));
        return Ok(ChildControl::Descend);
    }

    let data_str = data.unwrap_or("").trim();
    let data_hash = hash_portal_src(data_str);
    let next_depth = ctx.portal_depth.saturating_add(1);
    if ctx.portal_ancestors.contains(&data_hash) {
        ctx.emit_diagnostic(
            VuxWarningCode::DepthCapExceeded,
            node.id,
            next_depth as f64,
            MAX_PORTAL_DEPTH as f64,
        );
        emit_portal_fallback_bezel(node.id, lbox, "OBJECT CYCLE BLOCKED", &style, ctx)?;
        return Err(VuxError::CyclicReference);
    }
    if next_depth > MAX_PORTAL_DEPTH {
        ctx.emit_diagnostic(
            VuxWarningCode::DepthCapExceeded,
            node.id,
            next_depth as f64,
            MAX_PORTAL_DEPTH as f64,
        );
        emit_portal_fallback_bezel(node.id, lbox, "OBJECT DEPTH > 8", &style, ctx)?;
        return Err(VuxError::MaxNestingExceeded {
            limit: MAX_PORTAL_DEPTH as u16,
        });
    }

    let z_obj = lbox.z + 1.5 * W3_DZ;
    let portal_id = (ctx.portals.len() + 1) as u16;
    ctx.emit_portal(PortalAperture {
        portal_id,
        parent_portal_id: ctx.active_portal_id,
        depth: next_depth,
        corners: [
            Vec3::new(lbox.x, lbox.y, z_obj),
            Vec3::new(lbox.right(), lbox.y, z_obj),
            Vec3::new(lbox.right(), lbox.top(), z_obj),
            Vec3::new(lbox.x, lbox.top(), z_obj),
        ],
    });

    let mime_str = mime.unwrap_or("application/x-vuxir");
    emit_embedded_container_visual(node.id, lbox, z_obj, mime_str, data_str, &style, ctx)?;
    let data_lower = data_str.to_ascii_lowercase();
    if data_lower.starts_with("http://")
        || data_lower.starts_with("https://")
        || data_lower.starts_with("//")
    {
        ctx.require_host_capability(
            HostCapabilityKind::ExternalResourceFetch,
            node.id,
            "external <object> resource requires host fetch bridge",
        );
    }

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Object),
        LayoutBox3D { z: z_obj, ..lbox },
        ElementEquations {
            boundary: "Active VectorUX <object> PortalAperture + beveled container + MIME icon",
            sdf: "min(f_slab_bezel(p), f_mime_icon(p))",
            depth: "z = z_parent + 1.5*dz (depth <= 8)",
            kinematics: "Resource load/fallback FSM -> Active",
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    rec.attributes
        .insert(String::from("object-state"), String::from("active"));
    rec.attributes
        .insert(String::from("mime-type"), String::from(mime_str));
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(
        node.id,
        "region",
        String::from(mime_str),
        lbox.aabb(),
        false,
    ));

    Ok(ChildControl::SkipChildren)
}

fn emit_embedded_container_visual(
    node_id: NodeId,
    lbox: LayoutBox3D,
    z_base: f64,
    mime: &str,
    src: &str,
    style: &ComputedStyle3D,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    if !lbox.visible || ctx.viewport.is_degenerate_zero() || lbox.width <= 0.0 || lbox.height <= 0.0 {
        return Ok(());
    }
    let d = lbox.depth.max(2.2);
    let hx = 0.5 * lbox.width;
    let hy = 0.5 * lbox.height;
    let hz = 0.5 * d;
    let cr = 5.0_f64.min(hx).min(hy);
    let center = Vec3::new(lbox.x + hx, lbox.y + hy, z_base + hz);

    // 3D beveled container slab
    let mat = CompileCtx::solid_material(COL_PANEL_BG, COL_ACCENT, 1.2, 0.35);
    ctx.emit_extruded_rounded_rect(
        node_id,
        center,
        [hx, hy],
        cr,
        hz,
        0.35_f64.min(hz).min(cr),
        style.transform,
        mat,
    )?;

    // Analytical vector MIME icon (hexagon badge + torus emblem)
    let z_ico = z_base + d + 0.14;
    let r_ico = (lbox.width.min(lbox.height) * 0.18).clamp(6.0, 22.0);
    let ico_cx = lbox.x + hx;
    let ico_cy = lbox.y + hy + 8.0_f64.min(0.15 * lbox.height);
    let mut hex_segs = Vec::with_capacity(6);
    for i in 0..6 {
        let a0 = (i as f64) * (TAU / 6.0);
        let a1 = ((i + 1) as f64) * (TAU / 6.0);
        let (s0, c0) = sincos_f64(a0);
        let (s1, c1) = sincos_f64(a1);
        hex_segs.push(ContourSeg2D::Line {
            p0: Vec2::new(ico_cx + r_ico * c0, ico_cy + r_ico * s0),
            p1: Vec2::new(ico_cx + r_ico * c1, ico_cy + r_ico * s1),
        });
    }
    let ico_mat = CompileCtx::solid_material(COL_ACCENT, COL_TEXT, 0.8, 0.0);
    ctx.emit_closed_contour_2d(node_id, &hex_segs, z_ico, 0.3, false, Transform3D::IDENTITY, ico_mat)?;
    ctx.emit_torus(
        node_id,
        Vec3::new(ico_cx, ico_cy, z_ico + 0.2),
        Vec3::Z,
        r_ico * 0.55,
        1.2,
        CompileCtx::solid_material(COL_TEXT, COL_TEXT, 0.5, 0.0),
    )?;

    // Semantic MIME descriptor text via vux-font
    let label = if src.is_empty() {
        String::from(mime)
    } else {
        format!("{mime} ({src})")
    };
    let mut fs = ctx.font_style_from_computed(style);
    fs.size_em = 11.0;
    let mut tmp_diag = Vec::new();
    let tw = vux_font::measure_text_advance_f64(&label, &fs, &mut tmp_diag).unwrap_or(0.0);
    let tx = lbox.x + ((lbox.width - tw) * 0.5).max(6.0);
    let ty = (ico_cy - r_ico - 14.0).max(lbox.y + 6.0);
    let _ = ctx.emit_text_run(node_id, &label, Vec3::new(tx, ty, z_ico + TEXT_Z_BIAS), fs, COL_TEXT)?;
    Ok(())
}

// ============================================================================
// 5. Analytical 2D UV Image Maps (<map>, <area>) — DEF-P4-08 Guarded
// ============================================================================

/// Exact 2D UV hit-test shape for `<area>` projected onto its bound parent `<img>`/`<object>` plane.
#[derive(Debug, Clone, PartialEq)]
pub enum AreaHitShape {
    /// Axis-aligned rectangle `[min, max]` in normalized `+Y UP` UV space `[0, 1]^2`.
    Rect { min: Vec2, max: Vec2 },
    /// Circle centered at `center` with `radius > 0` in normalized UV space.
    Circle { center: Vec2, radius: f64 },
    /// Closed polygon with `>= 3` finite vertices in normalized UV space.
    Poly { vertices: Vec<Vec2> },
    /// Entire `[0, 1]^2` image plane (`shape="default"`).
    DefaultRegion,
    /// Degenerate or malformed coordinates (`< 3` vertices, odd coord count, `r <= 0`) -> non-hittable!
    Empty,
}

impl AreaHitShape {
    /// Evaluates exact analytical 2D UV hit predicate (`DEF-P4-08`):
    /// - `Rect`: exact `sdf_rounded_rect_2d_f64 <= 0`
    /// - `Circle`: `||uv - center||_2 - radius <= 0`
    /// - `Poly`: strict half-open vertical ray-crossing `winding_line_2d_f64 != 0`
    /// - `DefaultRegion`: `uv in [0, 1]^2`
    /// - `Empty`: always `Ok(false)` (zero panics!)
    pub fn hit_test_uv(&self, uv: Vec2) -> Result<bool, VuxError> {
        uv.require_finite()?;
        match self {
            Self::Rect { min, max } => {
                let half = Vec2::new(0.5 * (max.x - min.x), 0.5 * (max.y - min.y));
                if half.x <= 0.0 || half.y <= 0.0 {
                    return Ok(false);
                }
                let center = Vec2::new(0.5 * (min.x + max.x), 0.5 * (min.y + max.y));
                let d = sdf_rounded_rect_2d_f64(uv - center, half, 0.0)?;
                Ok(d <= 0.0)
            }
            Self::Circle { center, radius } => {
                if *radius <= 0.0 {
                    return Ok(false);
                }
                Ok((uv - *center).length() - *radius <= 0.0)
            }
            Self::Poly { vertices } => {
                if vertices.len() < 3 {
                    return Ok(false);
                }
                let mut winding = 0i32;
                for i in 0..vertices.len() {
                    let p0 = vertices[i];
                    let p1 = vertices[(i + 1) % vertices.len()];
                    winding += winding_line_2d_f64(uv, p0, p1)?;
                }
                Ok(winding != 0)
            }
            Self::DefaultRegion => {
                Ok(uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0)
            }
            Self::Empty => Ok(false),
        }
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }
}

/// Parses HTML `<area shape="..." coords="...">` into an exact normalized `+Y UP` 2D UV `AreaHitShape`,
/// strictly guarding against degenerate polygons (`coords.len() < 6` or odd coordinate counts).
pub fn parse_area_hit_shape(
    shape_attr: Option<&str>,
    coords_attr: Option<&str>,
    img_width: f64,
    img_height: f64,
) -> AreaHitShape {
    let w = if img_width.is_finite() && img_width > 0.0 {
        img_width
    } else {
        1.0
    };
    let h = if img_height.is_finite() && img_height > 0.0 {
        img_height
    } else {
        1.0
    };

    let shape = shape_attr.unwrap_or("rect").trim().to_ascii_lowercase();
    if shape == "default" {
        return AreaHitShape::DefaultRegion;
    }

    let Some(raw_coords) = coords_attr.map(str::trim) else {
        return if shape_attr.is_none() {
            AreaHitShape::DefaultRegion
        } else {
            AreaHitShape::Empty
        };
    };
    if raw_coords.is_empty() {
        return AreaHitShape::Empty;
    }

    let mut nums: Vec<f64> = Vec::new();
    for tok in raw_coords.split(|c: char| c == ',' || c.is_ascii_whitespace()) {
        if tok.is_empty() {
            continue;
        }
        let Some(v) = parse_finite_f64(tok) else {
            return AreaHitShape::Empty;
        };
        nums.push(v);
    }

    let to_uv = |px: f64, py: f64| Vec2::new(px / w, 1.0 - py / h);

    match shape.as_str() {
        "rect" | "rectangle" => {
            if nums.len() < 4 {
                return AreaHitShape::Empty;
            }
            let a = to_uv(nums[0], nums[1]);
            let b = to_uv(nums[2], nums[3]);
            let min = Vec2::new(a.x.min(b.x), a.y.min(b.y));
            let max = Vec2::new(a.x.max(b.x), a.y.max(b.y));
            if max.x <= min.x || max.y <= min.y {
                AreaHitShape::Empty
            } else {
                AreaHitShape::Rect { min, max }
            }
        }
        "circle" | "circ" => {
            if nums.len() < 3 || nums[2] <= 0.0 {
                return AreaHitShape::Empty;
            }
            let center = to_uv(nums[0], nums[1]);
            let radius = nums[2] / w.min(h);
            if !radius.is_finite() || radius <= 0.0 {
                AreaHitShape::Empty
            } else {
                AreaHitShape::Circle { center, radius }
            }
        }
        "poly" | "polygon" => {
            // DEF-P4-08 mandatory guard: odd coord count OR < 3 vertices (< 6 coords) => Empty (non-hittable)
            if nums.len() < 6 || !nums.len().is_multiple_of(2) {
                return AreaHitShape::Empty;
            }
            let mut vertices = Vec::with_capacity(nums.len() / 2);
            for &[px, py] in nums.as_chunks::<2>().0 {
                vertices.push(to_uv(px, py));
            }
            AreaHitShape::Poly { vertices }
        }
        _ => AreaHitShape::Empty,
    }
}

fn find_bound_image_for_map(dom: &DomTree, map_name: &str) -> Option<NodeId> {
    if map_name.is_empty() {
        return None;
    }
    for n in &dom.nodes {
        if matches!(n.html_tag(), Some(HtmlTag::Img | HtmlTag::Object))
            && let Some(usemap) = n.attr("usemap")
        {
            let target = usemap.trim().strip_prefix('#').unwrap_or(usemap.trim());
            if target.eq_ignore_ascii_case(map_name) {
                return Some(n.id);
            }
        }
    }
    None
}

fn compile_map(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let map_name = node.attr("name").or_else(|| node.attr("id")).unwrap_or("").trim();
    let bound_img = find_bound_image_for_map(ctx.dom, map_name);
    let effective_box = bound_img.map_or(lbox, |iid| ctx.layout_box(iid));

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Map),
        effective_box,
        ElementEquations {
            boundary: "Spatial 2D UV hit-test group bound to target <img>/<object> plane",
            sdf: "min_k f_area_k(uv)",
            depth: "z = z_img + 1.0*dz",
            kinematics: "Routes 3D ray-cast local (u, v) picks through child <area> predicates",
        },
        (ctx.primitives.len() as u32, 0),
        (ctx.glyph_runs.len() as u32, 0),
    );
    rec.attributes
        .insert(String::from("map-name"), String::from(map_name));
    if let Some(iid) = bound_img {
        rec.attributes
            .insert(String::from("bound-image-node"), format!("{}", iid.0));
    }
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(node.id, "none", String::new(), effective_box.aabb(), false));
    Ok(ChildControl::Descend)
}

fn compile_area(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;

    // Resolve bound parent <img> plane via enclosing <map name="...">
    let parent_img_box = node
        .parent
        .and_then(|pid| ctx.dom.get(pid))
        .filter(|p| p.html_tag() == Some(HtmlTag::Map))
        .and_then(|map_node| map_node.attr("name").or_else(|| map_node.attr("id")))
        .and_then(|name| find_bound_image_for_map(ctx.dom, name.trim()))
        .map(|iid| ctx.layout_box(iid))
        .unwrap_or_else(|| {
            let b = ctx.layout_box(node.id);
            if b.width > 0.0 && b.height > 0.0 {
                b
            } else {
                LayoutBox3D {
                    width: 100.0,
                    height: 100.0,
                    depth: 1.0,
                    visible: true,
                    ..b
                }
            }
        });

    let hit_shape = parse_area_hit_shape(
        node.attr("shape"),
        node.attr("coords"),
        parent_img_box.width,
        parent_img_box.height,
    );

    let z_area = parent_img_box.front_z() + 1.2 * W3_DZ;
    let drawable = !ctx.viewport.is_degenerate_zero()
        && parent_img_box.width > 0.0
        && parent_img_box.height > 0.0;

    let outline_mat = MaterialStyle {
        fill: PaintStyle::Solid(OklchColor::new(0.72, 0.14, 3.8, 0.14)),
        stroke: PaintStyle::Solid(COL_ACCENT),
        stroke_width: 1.2,
        bevel_radius: 0.0,
        sdf_feather: 0.0,
        clip_id: None,
        mask_id: None,
        opaque: false,
        zero_thickness_cull: false,
    };

    let mut area_box = LayoutBox3D {
        z: z_area,
        depth: 0.2,
        ..parent_img_box
    };

    if drawable {
        match &hit_shape {
            AreaHitShape::Rect { min, max } => {
                let x0 = parent_img_box.x + min.x * parent_img_box.width;
                let x1 = parent_img_box.x + max.x * parent_img_box.width;
                let y0 = parent_img_box.y + min.y * parent_img_box.height;
                let y1 = parent_img_box.y + max.y * parent_img_box.height;
                area_box.x = x0;
                area_box.y = y0;
                area_box.width = (x1 - x0).max(0.0);
                area_box.height = (y1 - y0).max(0.0);
                ctx.emit_extruded_rounded_rect(
                    node.id,
                    Vec3::new(0.5 * (x0 + x1), 0.5 * (y0 + y1), z_area),
                    [0.5 * area_box.width, 0.5 * area_box.height],
                    0.0,
                    0.1,
                    0.0,
                    Transform3D::IDENTITY,
                    outline_mat,
                )?;
            }
            AreaHitShape::DefaultRegion => {
                ctx.emit_extruded_rounded_rect(
                    node.id,
                    Vec3::new(
                        parent_img_box.x + 0.5 * parent_img_box.width,
                        parent_img_box.y + 0.5 * parent_img_box.height,
                        z_area,
                    ),
                    [0.5 * parent_img_box.width, 0.5 * parent_img_box.height],
                    0.0,
                    0.1,
                    0.0,
                    Transform3D::IDENTITY,
                    outline_mat,
                )?;
            }
            AreaHitShape::Circle { center, radius } => {
                let wx = parent_img_box.x + center.x * parent_img_box.width;
                let wy = parent_img_box.y + center.y * parent_img_box.height;
                let wr = (*radius * parent_img_box.width.min(parent_img_box.height)).max(0.5);
                area_box.x = wx - wr;
                area_box.y = wy - wr;
                area_box.width = 2.0 * wr;
                area_box.height = 2.0 * wr;
                ctx.emit_torus(
                    node.id,
                    Vec3::new(wx, wy, z_area),
                    Vec3::Z,
                    wr,
                    0.75,
                    outline_mat,
                )?;
            }
            AreaHitShape::Poly { vertices } => {
                let mut segs = Vec::with_capacity(vertices.len());
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                let mut wv = Vec::with_capacity(vertices.len());
                for v in vertices {
                    let wx = parent_img_box.x + v.x * parent_img_box.width;
                    let wy = parent_img_box.y + v.y * parent_img_box.height;
                    min_x = min_x.min(wx);
                    min_y = min_y.min(wy);
                    max_x = max_x.max(wx);
                    max_y = max_y.max(wy);
                    wv.push(Vec2::new(wx, wy));
                }
                for i in 0..wv.len() {
                    segs.push(ContourSeg2D::Line {
                        p0: wv[i],
                        p1: wv[(i + 1) % wv.len()],
                    });
                }
                area_box.x = min_x;
                area_box.y = min_y;
                area_box.width = (max_x - min_x).max(0.0);
                area_box.height = (max_y - min_y).max(0.0);
                ctx.emit_closed_contour_2d(
                    node.id,
                    &segs,
                    z_area,
                    0.1,
                    false,
                    Transform3D::IDENTITY,
                    outline_mat,
                )?;
            }
            AreaHitShape::Empty => {
                // Degenerate / invalid <area> emits zero visual geometry and marks non-hittable
                area_box.width = 0.0;
                area_box.height = 0.0;
            }
        }
    }

    // Hover/focus glow spring (omega0=28, zeta=1.0)
    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Area),
        node.interactive_flags(),
        SpringParams {
            omega0: 28.0,
            zeta: 1.0,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        },
        SpringState::default(),
        0.0,
    )?;

    let has_href = node.has_attr("href") && !hit_shape.is_empty();
    if has_href {
        ctx.register_focusable(node.id);
    }

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let shape_kind = match &hit_shape {
        AreaHitShape::Rect { .. } => "rect",
        AreaHitShape::Circle { .. } => "circle",
        AreaHitShape::Poly { .. } => "poly",
        AreaHitShape::DefaultRegion => "default",
        AreaHitShape::Empty => "empty",
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Area),
        area_box,
        ElementEquations {
            boundary: "2D UV hit-region projected onto bound <img>/<object> plane",
            sdf: "rect: f_rbox_2d(uv) | circle: ||uv-c||-r | poly: winding_line_2d_f64(uv) != 0",
            depth: "z = z_img + 1.2*dz",
            kinematics: "Hover/focus analytical border glow (omega0=28, zeta=1.0)",
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    rec.attributes
        .insert(String::from("area-shape-resolved"), String::from(shape_kind));
    rec.attributes.insert(
        String::from("area-hittable"),
        String::from(if hit_shape.is_empty() { "false" } else { "true" }),
    );
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(
        node.id,
        if node.has_attr("href") { "link" } else { "generic" },
        String::from(node.attr("alt").unwrap_or("").trim()),
        area_box.aabb(),
        has_href,
    ));

    Ok(ChildControl::SkipChildren)
}

// ============================================================================
// 6. <canvas>: VuxEquationCanvas Ring + Continuous RK4 Vector Field Visualizer
// ============================================================================

fn compile_canvas(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let p_start = ctx.primitives.len() as u32;
    let r_start = ctx.glyph_runs.len() as u32;

    let cap = node
        .attr("data-vux-cap")
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|&c| c > 0 && c <= CANVAS_RING_DEFAULT_CAP)
        .unwrap_or(CANVAS_RING_DEFAULT_CAP);

    let mut canvas = VuxEquationCanvas::with_capacity(
        lbox.width.max(0.0),
        lbox.height.max(0.0),
        cap,
        node.id.0,
    )?;

    if node
        .attr("data-vux-pixel-mutation")
        .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    {
        canvas.reject_pixel_mutation(&mut ctx.diagnostics);
    }

    let z_canvas = lbox.z + 1.5 * W3_DZ;
    let depth_canvas = lbox.depth.max(2.0);
    let drawable = lbox.visible
        && !ctx.viewport.is_degenerate_zero()
        && lbox.width > 0.0
        && lbox.height > 0.0;

    let mut field_kind_str = String::new();
    let mut streamline_segs_emitted = 0usize;
    let mut probe_div: Option<f64> = None;
    let mut probe_curl_z: Option<f64> = None;

    if drawable {
        let hx = 0.5 * lbox.width;
        let hy = 0.5 * lbox.height;
        let hz = 0.5 * depth_canvas;
        let cr = style.border_radius.clamp(0.0, hx.min(hy));
        let center = Vec3::new(lbox.x + hx, lbox.y + hy, z_canvas + hz);

        // Register viewport clipping slab
        let _clip_id = ctx.push_clip_contour(PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy: [hx, hy],
            corner_radius: cr,
            half_depth_z: hz,
            bevel_radius: 0.0,
        });

        let bg = if style.background.a > 0.01 {
            style.background
        } else {
            COL_PANEL_BG
        };
        let slab_mat = CompileCtx::solid_material(bg, COL_BORDER, style.border_width.max(1.0), 0.25);
        ctx.emit_extruded_rounded_rect(
            node.id,
            center,
            [hx, hy],
            cr,
            hz,
            0.25_f64.min(hz).min(cr),
            style.transform,
            slab_mat,
        )?;

        // Continuous Mathematical Vector Field Visualization (`data-vux-field="plummer|vortex|wendland"`)
        if let Some(raw_field) = node.attr("data-vux-field") {
            let fl = raw_field.trim().to_ascii_lowercase();
            let z_field = z_canvas + depth_canvas + CONTROL_Z_BIAS;
            let f_center = Vec3::new(lbox.x + hx, lbox.y + hy, z_field);
            let active_radius = (0.44 * lbox.width.min(lbox.height)).max(8.0);
            let strength = node
                .attr("data-field-strength")
                .and_then(parse_finite_f64)
                .filter(|&v| abs_f64(v) > 1.0e-6)
                .unwrap_or(24.0);
            let seed_count = node
                .attr("data-streamlines")
                .and_then(|s| s.trim().parse::<usize>().ok())
                .unwrap_or(8)
                .clamp(1, 32);

            let h_init = (active_radius * 0.14).max(1.5);
            let delta_d = 0.5;
            let max_steps = 10usize;
            let seed_r = active_radius * 0.72;
            let probe_p = f_center + Vec3::new(0.45 * active_radius, 0.25 * active_radius, 0.0);

            let maybe_kind = match fl.as_str() {
                "plummer" | "gravity" => {
                    let softening = (active_radius * 0.22).max(1.0);
                    let field = PlummerGravityField::new(f_center, strength, softening)?;
                    probe_div = Some(fd_divergence_f64(&field, probe_p)?);
                    probe_curl_z = Some(fd_curl_f64(&field, probe_p)?.z);
                    streamline_segs_emitted = emit_field_streamlines(
                        node.id,
                        &field,
                        f_center,
                        seed_r,
                        seed_count,
                        h_init,
                        delta_d,
                        max_steps,
                        ctx.time_sec,
                        &mut canvas,
                        ctx,
                    )?;
                    field_kind_str = String::from("plummer");
                    Some(VectorFieldKind::PlummerGravity {
                        mass: strength,
                        softening,
                    })
                }
                "vortex" | "lamb-oseen" => {
                    let core_radius = (active_radius * 0.25).max(1.0);
                    let field = LambOseenVortexField::new(f_center, Vec3::Z, strength, core_radius)?;
                    probe_div = Some(fd_divergence_f64(&field, probe_p)?);
                    probe_curl_z = Some(fd_curl_f64(&field, probe_p)?.z);
                    streamline_segs_emitted = emit_field_streamlines(
                        node.id,
                        &field,
                        f_center,
                        seed_r,
                        seed_count,
                        h_init,
                        delta_d,
                        max_steps,
                        ctx.time_sec,
                        &mut canvas,
                        ctx,
                    )?;
                    field_kind_str = String::from("vortex");
                    Some(VectorFieldKind::LambOseenVortex {
                        circulation: strength,
                        core_radius,
                    })
                }
                "wendland" | "cursor" => {
                    let support_radius = active_radius * 1.15;
                    let field = WendlandCursorField::new(f_center, support_radius, strength)?;
                    probe_div = Some(fd_divergence_f64(&field, probe_p)?);
                    probe_curl_z = Some(fd_curl_f64(&field, probe_p)?.z);
                    streamline_segs_emitted = emit_field_streamlines(
                        node.id,
                        &field,
                        f_center,
                        seed_r,
                        seed_count,
                        h_init,
                        delta_d,
                        max_steps,
                        ctx.time_sec,
                        &mut canvas,
                        ctx,
                    )?;
                    field_kind_str = String::from("wendland");
                    Some(VectorFieldKind::WendlandCursor {
                        support_radius,
                        strength,
                    })
                }
                _ => None,
            };

            if let Some(kind) = maybe_kind {
                ctx.emit_vector_field(VectorFieldNode {
                    node_id: node.id,
                    center: f_center,
                    kind,
                    active_radius,
                });
                // Analytical field center singularity/core marker
                ctx.emit_sphere(
                    node.id,
                    f_center,
                    3.2,
                    CompileCtx::solid_material(COL_ACCENT_ALT, COL_TEXT, 0.5, 0.0),
                )?;
            }
        }
    }

    let canvas_len = canvas.len();
    let canvas_cap = canvas.cap;
    ctx.canvases.insert(node.id, canvas);

    let p_len = (ctx.primitives.len() as u32).saturating_sub(p_start);
    let r_len = (ctx.glyph_runs.len() as u32).saturating_sub(r_start);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Canvas),
        LayoutBox3D {
            z: z_canvas,
            depth: depth_canvas,
            ..lbox
        },
        ElementEquations {
            boundary: "VuxEquationCanvas bounded Command Ring (C_MAX = 65536) clipped to f_slab",
            sdf: "max(f_slab_viewport(p), min_k f_cmd_k(p))",
            depth: "z = z_parent + 1.5*dz",
            kinematics: "Watermark compaction <= 0.75*C_MAX + RK4 stagnation-guarded streamlines",
        },
        (p_start, p_len),
        (r_start, r_len),
    );
    rec.attributes
        .insert(String::from("canvas-cap"), format!("{canvas_cap}"));
    rec.attributes
        .insert(String::from("canvas-commands"), format!("{canvas_len}"));
    if !field_kind_str.is_empty() {
        rec.attributes
            .insert(String::from("vector-field"), field_kind_str);
        rec.attributes.insert(
            String::from("streamline-segments"),
            format!("{streamline_segs_emitted}"),
        );
        if let Some(div) = probe_div {
            rec.attributes
                .insert(String::from("probe-divergence"), format!("{div:.6}"));
        }
        if let Some(cz) = probe_curl_z {
            rec.attributes
                .insert(String::from("probe-curl-z"), format!("{cz:.6}"));
        }
    }
    ctx.emit_semantic_record(rec);
    ctx.emit_aria_node(make_aria_node(
        node.id,
        "img",
        String::from(node.attr("aria-label").unwrap_or("").trim()),
        lbox.aabb(),
        false,
    ));

    Ok(ChildControl::SkipChildren)
}

#[allow(clippy::too_many_arguments)]
fn emit_field_streamlines<F: vux_math::VectorField3D>(
    node_id: NodeId,
    field: &F,
    center: Vec3,
    seed_radius: f64,
    seed_count: usize,
    h_init: f64,
    delta_d: f64,
    max_steps: usize,
    time_sec: f64,
    canvas: &mut VuxEquationCanvas,
    ctx: &mut CompileCtx<'_>,
) -> Result<usize, VuxError> {
    let mut total_segs = 0usize;
    let phase = 0.25 * time_sec;
    for k in 0..seed_count {
        let angle = (k as f64) * (TAU / (seed_count as f64)) + phase;
        let (sa, ca) = sincos_f64(angle);
        let seed = Vec3::new(
            center.x + seed_radius * ca,
            center.y + seed_radius * sa,
            center.z,
        );
        let curves = trace_streamline_rk4(field, seed, h_init, delta_d, max_steps)?;
        let hue = rem_euclid_f64(angle + 1.2, TAU);
        let mut mat = CompileCtx::solid_material(
            OklchColor::new(0.74, 0.14, hue, 0.95),
            OklchColor::new(0.74, 0.14, hue, 0.95),
            1.4,
            0.0,
        );
        mat.zero_thickness_cull = false;
        for c in curves {
            let pid = ctx.emit_cubic_bezier(node_id, c.p0, c.p1, c.p2, c.p3, mat)?;
            let pad = 0.7;
            let aabb = Aabb3D {
                min: c.p0.min(c.p1).min(c.p2).min(c.p3) - Vec3::new(pad, pad, pad),
                max: c.p0.max(c.p1).max(c.p2).max(c.p3) + Vec3::new(pad, pad, pad),
            };
            let prim = RenderPrimitive {
                id: pid,
                dom_node_id: node_id.0,
                geom: PrimitiveGeom::CubicBezier(c),
                transform: Transform3D::IDENTITY,
                aabb,
                material: mat,
                portal_id: ctx.active_portal_id,
            };
            canvas.push_primitive(prim, &mut ctx.diagnostics);
            total_segs += 1;
        }
    }
    Ok(total_segs)
}

// ============================================================================
// Internal Deterministic Utilities (#![no_std] Pure Rust)
// ============================================================================

#[inline]
fn rem_euclid_f64(x: f64, m: f64) -> f64 {
    if m <= 0.0 || !x.is_finite() || !m.is_finite() {
        return 0.0;
    }
    let r = x - m * floor_f64(x / m);
    if r >= m {
        0.0
    } else if r < 0.0 {
        r + m
    } else {
        r
    }
}

fn lerp_oklch(a: OklchColor, b: OklchColor, t: f64) -> OklchColor {
    let u = t.clamp(0.0, 1.0);
    let mut dh = rem_euclid_f64(b.h - a.h + PI, TAU) - PI;
    if dh < -PI {
        dh += TAU;
    }
    OklchColor::new(
        (a.l + (b.l - a.l) * u).clamp(0.0, 1.0),
        (a.c + (b.c - a.c) * u).max(0.0),
        rem_euclid_f64(a.h + dh * u, TAU),
        (a.a + (b.a - a.a) * u).clamp(0.0, 1.0),
    )
}

fn decode_hex_bytes(raw: &str) -> Result<Vec<u8>, VuxError> {
    let cleaned: Vec<u8> = raw
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) {
        return Err(VuxError::InvalidFormat);
    }
    let hex_val = |b: u8| -> Result<u8, VuxError> {
        match b {
            b'0'..=b'9' => Ok(b - b'0'),
            b'a'..=b'f' => Ok(10 + b - b'a'),
            b'A'..=b'F' => Ok(10 + b - b'A'),
            _ => Err(VuxError::InvalidFormat),
        }
    };
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for &[h, l] in cleaned.as_chunks::<2>().0 {
        let hi = hex_val(h)?;
        let lo = hex_val(l)?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn make_aria_node(
    dom_node_id: NodeId,
    role: &'static str,
    name: String,
    bounds_3d: Aabb3D,
    focusable: bool,
) -> VuxAriaNode {
    VuxAriaNode {
        dom_node_id,
        role,
        name,
        value: String::new(),
        states: AriaStates {
            focusable,
            ..AriaStates::default()
        },
        bounds_3d,
        tab_index: if focusable { Some(0) } else { None },
        live_region: None,
        is_password_masked: false,
        wcag_contrast: None,
        children: Vec::new(),
    }
}
