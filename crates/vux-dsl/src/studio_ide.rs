//! 100% Pure-Vector Zero-HTML/CSS WebGL2 Live DSL IDE Renderer (`VUX-SPEC-08` FR-DSL-11, `DIR-05`).
//!
//! Renders the entire VSCode-grade VectorUX DSL IDE directly to WebGL2 barycentric triangles
//! using `vux_render::tessellator` and `vux_render::vector_foundry` closed-outline fonts:
//! - `0` DOM UI elements (`0` `<textarea>`, `0` `<div>`, `0` `<button>`, `0` external CSS frameworks).
//! - `0 B` hardware Z-buffer (`depth: false`, painter-ordered analytical geometry).
//! - Full interactive hit-zone table: presets, wireframe mode, clickable Navigation FSM
//!   breadcrumbs, code editor cursor click, clickable autocomplete items, clickable `[APPLY FIX]`
//!   QuickFix buttons, interactive live preview clicks, and right-click 5-tier scoped context menus!

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vux_math::{OklchColor, PaintStyle, PrimitiveGeom, Sha256Hasher, oklch_to_linear_srgb_clamped};
use vux_render::studio_app::UiHitZone;
use vux_render::tessellator::{
    LAYER_BSP_ACCENT, LAYER_SCENE_SOLID, LAYER_UI_PANEL, LAYER_UI_WIDGET, TriBuffer,
    emit_circle_2d, emit_line_2d, emit_rounded_rect_bordered_2d, emit_web_shadow_2d,
    mat4_ortho_2d_col_major, oklch_deg_to_lin_f32,
};
use vux_render::vector_foundry::GlyphMeshCache;

use crate::ast::ScopeLevel;
use crate::diagnostics::DslSeverity;
use crate::editor::{DSL_PRESET_COUNT, DslEditorSession, dsl_preset_name};
use crate::intellisense::CompletionKind;
use crate::lexer::HighlightKind;

// Deterministic IDE widget hit-zone IDs (`1000..` cleanly disjoint from Studio Scene 01..06 IDs).
pub const IDE_HIT_PRESET_BASE: u32 = 1000; // 1000..1003
pub const IDE_HIT_MODE_SOLID: u32 = 1010;
pub const IDE_HIT_MODE_WIRE: u32 = 1011;
pub const IDE_HIT_MODE_XRAY: u32 = 1012;
pub const IDE_HIT_RUN_VM: u32 = 1015;
pub const IDE_HIT_OPEN_AC: u32 = 1016;
pub const IDE_HIT_BREADCRUMB_BASE: u32 = 1020; // 1020..1027
pub const IDE_HIT_EDITOR_AREA: u32 = 1040;
pub const IDE_HIT_PREVIEW_AREA: u32 = 1041;
pub const IDE_HIT_POPUP_BACKDROP: u32 = 1099;
pub const IDE_HIT_AC_ITEM_BASE: u32 = 1100; // 1100..1115
pub const IDE_HIT_QUICKFIX_BASE: u32 = 1200; // 1200..1215
pub const IDE_HIT_CTX_ITEM_BASE: u32 = 1300; // 1300..1315

/// Layout geometry computed deterministically for a given `(width, height)` viewport.
#[derive(Debug, Clone, Copy)]
pub struct IdeLayout {
    pub w: f64,
    pub h: f64,
    pub top_h: f64,
    pub crumb_h: f64,
    pub editor_x: f64,
    pub editor_y: f64,
    pub editor_w: f64,
    pub editor_h: f64,
    pub problems_y: f64,
    pub problems_h: f64,
    pub preview_x: f64,
    pub preview_y: f64,
    pub preview_w: f64,
    pub preview_h: f64,
    pub line_h: f64,
    pub font_px: f64,
    pub gutter_w: f64,
}

impl IdeLayout {
    pub fn compute(w: f64, h: f64) -> Self {
        let w = if w.is_finite() { w } else { 1280.0 }.clamp(640.0, 4096.0);
        let h = if h.is_finite() { h } else { 800.0 }.clamp(420.0, 2160.0);
        let top_h = 44.0;
        let crumb_h = 30.0;
        let body_y = top_h + crumb_h + 8.0;
        let body_h = (h - body_y - 10.0).max(260.0);
        let problems_h = 132.0_f64.min(body_h * 0.32);
        let editor_h = (body_h - problems_h - 8.0).max(160.0);
        let editor_x = 10.0;
        let editor_w = (w * 0.51).max(320.0);
        let preview_x = editor_x + editor_w + 10.0;
        let preview_w = (w - preview_x - 10.0).max(260.0);
        Self {
            w,
            h,
            top_h,
            crumb_h,
            editor_x,
            editor_y: body_y,
            editor_w,
            editor_h,
            problems_y: body_y + editor_h + 8.0,
            problems_h,
            preview_x,
            preview_y: body_y,
            preview_w,
            preview_h: body_h,
            line_h: 17.0,
            font_px: 10.5,
            gutter_w: 36.0,
        }
    }
}

/// Complete output of one pure-vector Live DSL IDE WebGL2 frame.
#[derive(Debug, Clone)]
pub struct DslIdeFrame {
    pub ui: TriBuffer,
    pub mvp_ui: [f32; 16],
    pub hit_zones: Vec<(UiHitZone, String)>,
    pub frame_sha256: [u8; 32],
    pub preview_entity_count: u32,
    pub diag_error_count: u32,
    pub diag_warning_count: u32,
}

fn oklch_to_lin_rgba(c: OklchColor) -> [f32; 4] {
    match oklch_to_linear_srgb_clamped(c) {
        Ok(lin) => [lin.r as f32, lin.g as f32, lin.b as f32, lin.a as f32],
        Err(_) => [0.4, 0.4, 0.4, c.a as f32],
    }
}

fn highlight_color(kind: HighlightKind) -> [f32; 4] {
    match kind {
        HighlightKind::Keyword => oklch_deg_to_lin_f32(0.76, 0.16, 300.0, 1.0),
        HighlightKind::Construct => oklch_deg_to_lin_f32(0.80, 0.14, 210.0, 1.0),
        HighlightKind::Property => oklch_deg_to_lin_f32(0.84, 0.11, 240.0, 1.0),
        HighlightKind::StringLit => oklch_deg_to_lin_f32(0.82, 0.14, 140.0, 1.0),
        HighlightKind::NumberLit => oklch_deg_to_lin_f32(0.82, 0.15, 72.0, 1.0),
        HighlightKind::ColorLit => oklch_deg_to_lin_f32(0.78, 0.17, 35.0, 1.0),
        HighlightKind::TokenRef => oklch_deg_to_lin_f32(0.84, 0.16, 175.0, 1.0),
        HighlightKind::Selector => oklch_deg_to_lin_f32(0.80, 0.15, 52.0, 1.0),
        HighlightKind::Comment => oklch_deg_to_lin_f32(0.55, 0.03, 250.0, 1.0),
        HighlightKind::Operator => oklch_deg_to_lin_f32(0.70, 0.03, 250.0, 1.0),
        HighlightKind::EventName => oklch_deg_to_lin_f32(0.80, 0.16, 345.0, 1.0),
        HighlightKind::Assertion => oklch_deg_to_lin_f32(0.84, 0.16, 155.0, 1.0),
        HighlightKind::Plain => oklch_deg_to_lin_f32(0.92, 0.015, 250.0, 1.0),
    }
}

fn completion_badge_color(kind: CompletionKind) -> [f32; 4] {
    match kind {
        CompletionKind::Keyword => oklch_deg_to_lin_f32(0.58, 0.15, 300.0, 1.0),
        CompletionKind::Construct => oklch_deg_to_lin_f32(0.58, 0.15, 215.0, 1.0),
        CompletionKind::Primitive => oklch_deg_to_lin_f32(0.62, 0.16, 45.0, 1.0),
        CompletionKind::Widget => oklch_deg_to_lin_f32(0.58, 0.15, 190.0, 1.0),
        CompletionKind::Property => oklch_deg_to_lin_f32(0.56, 0.14, 245.0, 1.0),
        CompletionKind::Value => oklch_deg_to_lin_f32(0.62, 0.15, 85.0, 1.0),
        CompletionKind::Token => oklch_deg_to_lin_f32(0.60, 0.15, 165.0, 1.0),
        CompletionKind::Event => oklch_deg_to_lin_f32(0.60, 0.16, 345.0, 1.0),
        CompletionKind::Snippet => oklch_deg_to_lin_f32(0.58, 0.15, 130.0, 1.0),
        CompletionKind::Component => oklch_deg_to_lin_f32(0.60, 0.15, 275.0, 1.0),
        CompletionKind::Viewport => oklch_deg_to_lin_f32(0.62, 0.15, 200.0, 1.0),
        CompletionKind::Assertion => oklch_deg_to_lin_f32(0.60, 0.16, 150.0, 1.0),
    }
}

fn scope_badge(level: ScopeLevel) -> &'static str {
    match level {
        ScopeLevel::Element => "EL",
        ScopeLevel::Group => "GR",
        ScopeLevel::Viewport => "VP",
        ScopeLevel::Application => "AP",
        ScopeLevel::Runtime => "RT",
    }
}

/// Renders one complete deterministic Pure-Vector WebGL2 frame of the VSCode-grade Live DSL IDE!
pub fn render_dsl_ide_frame(
    session: &DslEditorSession,
    viewport_w: f64,
    viewport_h: f64,
    render_mode: u32,
    anim_time: f32,
) -> DslIdeFrame {
    let lay = IdeLayout::compute(viewport_w, viewport_h);
    // Pre-size TriBuffer up front to prevent 14 MiB -> 28 MiB Vec doubling OOM inside the
    // 64 MiB WASM32 arena on 1,000-widget visible grids!
    let est_tris = (20_000usize + session.world.entities.len().saturating_mul(220)).min(80_000);
    let mut ui = TriBuffer::with_capacity_tris(est_tris);
    let mut hit_zones: Vec<(UiHitZone, String)> = Vec::new();
    let mut mono = GlyphMeshCache::new(3); // 04 TECHNICAL MONO
    let mut sans = GlyphMeshCache::new(0); // 01 NEO GEOMETRIC

    let c_bg_panel = oklch_deg_to_lin_f32(0.145, 0.020, 255.0, 1.0);
    let c_bg_card = oklch_deg_to_lin_f32(0.185, 0.025, 255.0, 1.0);
    let c_bg_popup = oklch_deg_to_lin_f32(0.205, 0.032, 252.0, 0.98);
    let c_border = oklch_deg_to_lin_f32(0.32, 0.045, 250.0, 1.0);
    let c_border_accent = oklch_deg_to_lin_f32(0.64, 0.16, 225.0, 1.0);
    let c_text = oklch_deg_to_lin_f32(0.95, 0.012, 240.0, 1.0);
    let c_muted = oklch_deg_to_lin_f32(0.66, 0.025, 245.0, 1.0);
    let c_active_btn = oklch_deg_to_lin_f32(0.56, 0.16, 235.0, 1.0);
    let c_emerald = oklch_deg_to_lin_f32(0.72, 0.16, 158.0, 1.0);
    let c_amber = oklch_deg_to_lin_f32(0.78, 0.15, 78.0, 1.0);
    let c_red = oklch_deg_to_lin_f32(0.66, 0.19, 25.0, 1.0);

    let push_btn = |out: &mut TriBuffer,
                        hz: &mut Vec<(UiHitZone, String)>,
                        fnt: &mut GlyphMeshCache,
                        id: u32,
                        slug: &str,
                        label: &str,
                        x: f64,
                        y: f64,
                        w: f64,
                        h: f64,
                        bg: [f32; 4],
                        fg: [f32; 4]| {
        emit_rounded_rect_bordered_2d(out, x, y, w, h, 5.0, bg, Some(c_border), true, LAYER_UI_WIDGET, 3);
        let tw = fnt.measure_text(label, 9.0);
        let tx = x + ((w - tw) * 0.5).max(5.0);
        fnt.emit_text_2d(out, label, tx, y + (h - 9.0) * 0.5, 9.0, fg);
        hz.push((
            UiHitZone {
                id,
                kind: 1,
                x: x as f32,
                y: y as f32,
                w: w as f32,
                h: h as f32,
                track_x: 0.0,
                track_w: 0.0,
                min_v: 0.0,
                max_v: 1.0,
            },
            String::from(slug),
        ));
    };

    // ------------------------------------------------------------------------
    // 1. Top IDE Command Bar (Responsive across 640px..4096px — zero overflow!)
    // ------------------------------------------------------------------------
    emit_rounded_rect_bordered_2d(&mut ui, 0.0, 0.0, lay.w, lay.top_h, 0.0, c_bg_card, Some(c_border), true, LAYER_UI_PANEL, 2);
    let compact = lay.w < 1080.0;
    let title_str = if compact { "VUX IDE" } else { "VECTORUX DSL IDE" };
    sans.emit_text_2d(&mut ui, title_str, 10.0, 14.0, if compact { 10.5 } else { 13.0 }, c_border_accent);

    let mut bx = if compact { 78.0 } else { 190.0 };
    let preset_bw = if compact { 52.0 } else { 84.0 };
    let gap = if compact { 3.0 } else { 6.0 };
    for p_idx in 0..DSL_PRESET_COUNT {
        let active = session.preset_index == p_idx;
        let lbl = if compact {
            match p_idx {
                0 => "DASH",
                1 => "LCARS",
                2 => "SALT",
                _ => "FIX",
            }
        } else {
            match p_idx {
                0 => "DASHBOARD",
                1 => "LCARS",
                2 => "SALT+COMP",
                _ => "FIX LAB",
            }
        };
        push_btn(
            &mut ui,
            &mut hit_zones,
            &mut sans,
            IDE_HIT_PRESET_BASE + p_idx as u32,
            &format!("preset_{}", p_idx),
            lbl,
            bx,
            8.0,
            preset_bw,
            28.0,
            if active { c_active_btn } else { c_bg_panel },
            c_text,
        );
        bx += preset_bw + gap;
    }

    bx += if compact { 4.0 } else { 10.0 };
    let mode_bw = if compact { 40.0 } else { 58.0 };
    for (mid, slug, lbl, hit_id) in [
        (0u32, "mode_solid", if compact { "SOL" } else { "SOLID" }, IDE_HIT_MODE_SOLID),
        (1u32, "mode_wire", if compact { "WIR" } else { "WIRE" }, IDE_HIT_MODE_WIRE),
        (2u32, "mode_xray", if compact { "XRY" } else { "X-RAY" }, IDE_HIT_MODE_XRAY),
    ] {
        let active = render_mode == mid;
        push_btn(
            &mut ui,
            &mut hit_zones,
            &mut sans,
            hit_id,
            slug,
            lbl,
            bx,
            8.0,
            mode_bw,
            28.0,
            if active { c_amber } else { c_bg_panel },
            if active { oklch_deg_to_lin_f32(0.12, 0.02, 255.0, 1.0) } else { c_text },
        );
        bx += mode_bw + if compact { 3.0 } else { 4.0 };
    }

    let sug_bw = if compact { 50.0 } else { 74.0 };
    let vm_bw = if compact { 46.0 } else { 68.0 };
    push_btn(
        &mut ui,
        &mut hit_zones,
        &mut sans,
        IDE_HIT_OPEN_AC,
        "trigger_autocomplete",
        if compact { "AC" } else { "SUGGEST" },
        bx + gap,
        8.0,
        sug_bw,
        28.0,
        c_bg_panel,
        c_border_accent,
    );
    bx += gap + sug_bw + gap;
    push_btn(
        &mut ui,
        &mut hit_zones,
        &mut sans,
        IDE_HIT_RUN_VM,
        "run_headless_vm",
        if compact { "VM" } else { "RUN VM" },
        bx,
        8.0,
        vm_bw,
        28.0,
        oklch_deg_to_lin_f32(0.32, 0.09, 158.0, 1.0),
        c_emerald,
    );
    bx += vm_bw + gap;

    // Live compile status badge on right side of top bar (clamped strictly inside lay.w)
    let avail_status = (lay.w - bx - 8.0).max(0.0);
    if avail_status >= 80.0 {
        let status_pill_w = 210.0_f64.min(avail_status);
        let status_x = (lay.w - status_pill_w - 8.0).max(bx);
        let status_col = if session.last_compile_ok { c_emerald } else { c_red };
        let status_txt = if session.last_compile_ok {
            if status_pill_w < 140.0 {
                format!("OK R{}", session.compile_revision)
            } else {
                format!(
                    "LIVE OK R{} | {} ENT",
                    session.compile_revision,
                    session.world.entities.len()
                )
            }
        } else {
            format!("ERR: {}", session.error_count())
        };
        emit_rounded_rect_bordered_2d(
            &mut ui,
            status_x,
            8.0,
            status_pill_w,
            28.0,
            6.0,
            c_bg_panel,
            Some(status_col),
            true,
            LAYER_UI_WIDGET,
            3,
        );
        mono.emit_text_2d(&mut ui, &status_txt, status_x + 8.0, 17.0, 8.5, status_col);
    }

    // ------------------------------------------------------------------------
    // 2. Global Navigation FSM Breadcrumb Bar (Clickable!)
    // ------------------------------------------------------------------------
    emit_rounded_rect_bordered_2d(
        &mut ui,
        0.0,
        lay.top_h,
        lay.w,
        lay.crumb_h,
        0.0,
        c_bg_panel,
        Some(c_border),
        true,
        LAYER_UI_PANEL,
        2,
    );
    mono.emit_text_2d(&mut ui, "NAV FSM:", 14.0, lay.top_h + 10.0, 9.0, c_muted);
    let crumbs = session.world.breadcrumbs();
    let mut cx = 86.0;
    for (idx, crumb) in crumbs.iter().take(8).enumerate() {
        if idx > 0 {
            mono.emit_text_2d(&mut ui, ">", cx, lay.top_h + 10.0, 9.5, c_muted);
            cx += 16.0;
        }
        let cw = (sans.measure_text(&crumb.label, 9.0) + 18.0).max(66.0);
        push_btn(
            &mut ui,
            &mut hit_zones,
            &mut sans,
            IDE_HIT_BREADCRUMB_BASE + idx as u32,
            &format!("breadcrumb_{}", idx),
            &crumb.label,
            cx,
            lay.top_h + 4.0,
            cw,
            22.0,
            if crumb.is_current { c_active_btn } else { c_bg_card },
            c_text,
        );
        cx += cw + 8.0;
    }
    let route_lbl = format!(
        "ROUTE: {} | EVENTS: {} | STALLS: {}",
        session.world.nav.pointer.active_route,
        session.world.events.total_dispatched,
        session.world.events.internal_blocking_stalls
    );
    mono.emit_text_2d(
        &mut ui,
        &route_lbl,
        (lay.w - 310.0).max(cx + 12.0),
        lay.top_h + 10.0,
        8.5,
        c_muted,
    );

    // ------------------------------------------------------------------------
    // 3. Left Pane: Pure-Vector VSCode-Grade DSL Editor
    // ------------------------------------------------------------------------
    emit_rounded_rect_bordered_2d(
        &mut ui,
        lay.editor_x,
        lay.editor_y,
        lay.editor_w,
        lay.editor_h,
        8.0,
        c_bg_panel,
        Some(c_border),
        true,
        LAYER_UI_PANEL,
        3,
    );
    hit_zones.push((
        UiHitZone {
            id: IDE_HIT_EDITOR_AREA,
            kind: 0,
            x: lay.editor_x as f32,
            y: lay.editor_y as f32,
            w: lay.editor_w as f32,
            h: lay.editor_h as f32,
            track_x: 0.0,
            track_w: 0.0,
            min_v: 0.0,
            max_v: 1.0,
        },
        String::from("dsl_editor_area"),
    ));

    // Editor pane header
    emit_rounded_rect_bordered_2d(
        &mut ui,
        lay.editor_x,
        lay.editor_y,
        lay.editor_w,
        24.0,
        6.0,
        c_bg_card,
        Some(c_border),
        true,
        LAYER_UI_PANEL,
        2,
    );
    let (cur_line, cur_col) = session.cursor_line_col();
    let ed_hdr = format!(
        "{}.VUXDSL  |  LN {} COL {}  |  CTRL+SPACE SUGGEST  |  TAB ACCEPT",
        dsl_preset_name(session.preset_index).to_ascii_uppercase(),
        cur_line,
        cur_col
    );
    mono.emit_text_2d(&mut ui, &ed_hdr, lay.editor_x + 10.0, lay.editor_y + 7.5, 8.5, c_muted);

    // Gutter separator
    let code_top = lay.editor_y + 28.0;
    let code_x = lay.editor_x + lay.gutter_w + 8.0;
    emit_line_2d(
        &mut ui,
        lay.editor_x + lay.gutter_w,
        code_top - 4.0,
        lay.editor_x + lay.gutter_w,
        lay.editor_y + lay.editor_h - 4.0,
        1.0,
        c_border,
        LAYER_UI_PANEL,
    );

    // Pre-split lines with exact byte offsets
    let mut lines: Vec<(usize, usize, &str)> = Vec::new();
    let mut off = 0usize;
    for raw_line in session.source.split('\n') {
        let len = raw_line.len();
        lines.push((off, off + len, raw_line.trim_end_matches('\r')));
        off += len + 1;
    }

    let max_rows = ((lay.editor_h - 34.0) / lay.line_h).max(1.0) as usize;
    let max_chars_per_line = ((lay.editor_w - lay.gutter_w - 20.0) / (lay.font_px * 0.68)).max(24.0) as usize;
    let mut cursor_screen_xy = (code_x, code_top);

    for row in 0..max_rows {
        // Reserve triangle budget so dense code files never starve diagnostics, preview, or popups!
        if ui.tri_count >= 32_000 {
            break;
        }
        let line_idx = session.scroll_line + row;
        let Some(&(line_start, line_end, line_txt)) = lines.get(line_idx) else {
            break;
        };
        let line_num = (line_idx + 1) as u32;
        let ry = code_top + (row as f64) * lay.line_h;

        // Active line highlight
        if line_num == cur_line {
            emit_rounded_rect_bordered_2d(
                &mut ui,
                lay.editor_x + lay.gutter_w + 2.0,
                ry - 2.0,
                lay.editor_w - lay.gutter_w - 6.0,
                lay.line_h,
                2.0,
                oklch_deg_to_lin_f32(0.22, 0.035, 250.0, 0.65),
                None,
                false,
                LAYER_UI_PANEL,
                2,
            );
        }

        // Line number
        let ln_str = format!("{:>3}", line_num);
        mono.emit_text_2d(
            &mut ui,
            &ln_str,
            lay.editor_x + 6.0,
            ry + 2.5,
            8.5,
            if line_num == cur_line { c_text } else { c_muted },
        );

        // Gutter diagnostic dot
        if let Some(d) = session.diagnostics().iter().find(|d| d.span.line == line_num) {
            let dot_c = if d.severity == DslSeverity::Error { c_red } else { c_amber };
            emit_circle_2d(&mut ui, lay.editor_x + lay.gutter_w - 6.0, ry + 7.5, 3.2, 8, dot_c, true, LAYER_UI_WIDGET);
        }

        // Render syntax-highlighted spans for this line
        let mut drawn_to = line_start;
        let mut draw_x = code_x;
        let mut char_budget = max_chars_per_line;
        for hl in session.highlights() {
            if hl.byte_end <= line_start || hl.byte_start >= line_end {
                continue;
            }
            let s = hl.byte_start.max(line_start);
            let e = hl.byte_end.min(line_end);
            if s > drawn_to && drawn_to < line_end {
                let gap_slice = safe_slice(&session.source, drawn_to, s);
                let clipped = clip_chars(gap_slice, char_budget);
                char_budget = char_budget.saturating_sub(clipped.chars().count());
                draw_x += mono.emit_text_2d(&mut ui, clipped, draw_x, ry + 2.0, lay.font_px, c_text);
            }
            let tok_slice = safe_slice(&session.source, s, e);
            let clipped = clip_chars(tok_slice, char_budget);
            char_budget = char_budget.saturating_sub(clipped.chars().count());
            draw_x += mono.emit_text_2d(
                &mut ui,
                clipped,
                draw_x,
                ry + 2.0,
                lay.font_px,
                highlight_color(hl.kind),
            );
            drawn_to = e;
            if char_budget == 0 {
                break;
            }
        }
        if drawn_to < line_end && char_budget > 0 {
            let tail = safe_slice(&session.source, drawn_to, line_end);
            let clipped = clip_chars(tail, char_budget);
            let _ = mono.emit_text_2d(&mut ui, clipped, draw_x, ry + 2.0, lay.font_px, c_text);
        }

        // Exact analytical red/amber squiggly underline for diagnostics on this line!
        for d in session.diagnostics() {
            if d.span.line == line_num {
                let col_start = (d.span.col.saturating_sub(1)) as usize;
                let col_end = if d.span.end_line == line_num && d.span.end_col > d.span.col {
                    (d.span.end_col.saturating_sub(1)) as usize
                } else {
                    col_start + 4
                };
                let pre = clip_chars(line_txt, col_start);
                let span_txt = clip_chars(line_txt, col_end);
                let ed_right = lay.editor_x + lay.editor_w - 8.0;
                let sx = (code_x + mono.measure_text(pre, lay.font_px)).min(ed_right - 16.0);
                let ex = (code_x + mono.measure_text(span_txt, lay.font_px))
                    .max(sx + 16.0)
                    .min(ed_right);
                let sq_col = if d.severity == DslSeverity::Error { c_red } else { c_amber };
                let sy = ry + lay.line_h - 3.0;
                let mut zx = sx;
                let mut up = true;
                while zx < ex {
                    let nx = (zx + 4.0).min(ex);
                    let y0 = if up { sy } else { sy - 2.4 };
                    let y1 = if up { sy - 2.4 } else { sy };
                    emit_line_2d(&mut ui, zx, y0, nx, y1, 1.3, sq_col, LAYER_BSP_ACCENT);
                    zx = nx;
                    up = !up;
                }
            }
        }

        // Caret + inline ghost-text on active cursor line
        if line_num == cur_line {
            let col0 = (cur_col.saturating_sub(1)) as usize;
            let before_caret = clip_chars(line_txt, col0);
            let caret_x = code_x + mono.measure_text(before_caret, lay.font_px);
            cursor_screen_xy = (caret_x, ry);
            let blink_on = ((anim_time * 2.0) as i32) % 2 == 0;
            if blink_on {
                emit_line_2d(
                    &mut ui,
                    caret_x,
                    ry,
                    caret_x,
                    ry + lay.line_h - 2.0,
                    1.8,
                    c_border_accent,
                    LAYER_UI_WIDGET,
                );
            }
            if let Some(ghost) = session.ghost_text_hint() {
                mono.emit_text_2d(
                    &mut ui,
                    &ghost,
                    caret_x + 2.0,
                    ry + 2.0,
                    lay.font_px,
                    oklch_deg_to_lin_f32(0.56, 0.05, 240.0, 0.85),
                );
            }
        }
    }

    // ------------------------------------------------------------------------
    // 4. Bottom-Left Problems, Tips & One-Click [APPLY FIX] Dock
    // ------------------------------------------------------------------------
    emit_rounded_rect_bordered_2d(
        &mut ui,
        lay.editor_x,
        lay.problems_y,
        lay.editor_w,
        lay.problems_h,
        8.0,
        c_bg_panel,
        Some(c_border),
        true,
        LAYER_UI_PANEL,
        3,
    );
    let prob_hdr = format!(
        "DIAGNOSTICS & QUICK FIXES ({} ERR, {} WARN)",
        session.error_count(),
        session.compiled.warning_count()
    );
    sans.emit_text_2d(&mut ui, &prob_hdr, lay.editor_x + 10.0, lay.problems_y + 7.0, 9.0, c_text);

    if session.diagnostics().is_empty() {
        mono.emit_text_2d(
            &mut ui,
            "0 SYNTAX OR EQUATION ERRORS — ALL ANALYTICAL INVARIANTS VERIFIED",
            lay.editor_x + 12.0,
            lay.problems_y + 34.0,
            9.0,
            c_emerald,
        );
        if let Some(ref vm) = session.last_vm_report {
            let vm_line = format!(
                "HEADLESS EQUATION VM: {}/{} CASES PASS ({}/{} ASSERTIONS) SHA {}",
                vm.passed_cases,
                vm.total_cases,
                vm.passed_steps,
                vm.total_steps,
                &crate::vm::bytes_hex(&vm.suite_sha256)[..12]
            );
            mono.emit_text_2d(
                &mut ui,
                &vm_line,
                lay.editor_x + 12.0,
                lay.problems_y + 56.0,
                8.5,
                if vm.all_passed() { c_emerald } else { c_red },
            );
        }
    } else {
        let max_diag_cards = (((lay.problems_h - 26.0) / 50.0) as usize).clamp(1, 4);
        for (d_idx, diag) in session.diagnostics().iter().take(max_diag_cards).enumerate() {
            let dy = lay.problems_y + 26.0 + (d_idx as f64) * 50.0;
            let sev_col = if diag.severity == DslSeverity::Error { c_red } else { c_amber };
            emit_rounded_rect_bordered_2d(
                &mut ui,
                lay.editor_x + 8.0,
                dy,
                lay.editor_w - 16.0,
                44.0,
                5.0,
                c_bg_card,
                Some(sev_col),
                true,
                LAYER_UI_WIDGET,
                2,
            );
            let msg = format!(
                "L{}:C{} [{}] {}",
                diag.span.line,
                diag.span.col,
                diag.code,
                clip_chars(&diag.message, 54)
            );
            mono.emit_text_2d(&mut ui, &msg, lay.editor_x + 14.0, dy + 6.0, 8.5, sev_col);
            let tip = format!("TIP: {}", clip_chars(&diag.tip, 56));
            mono.emit_text_2d(&mut ui, &tip, lay.editor_x + 14.0, dy + 23.0, 8.0, c_muted);

            if diag.suggested_fix.is_some() {
                push_btn(
                    &mut ui,
                    &mut hit_zones,
                    &mut sans,
                    IDE_HIT_QUICKFIX_BASE + d_idx as u32,
                    &format!("apply_fix_{}", d_idx),
                    "APPLY FIX",
                    lay.editor_x + lay.editor_w - 94.0,
                    dy + 8.0,
                    78.0,
                    26.0,
                    oklch_deg_to_lin_f32(0.36, 0.12, 155.0, 1.0),
                    c_emerald,
                );
            }
        }
    }

    // ------------------------------------------------------------------------
    // 5. Right Pane: Real-Time Live Analytical Vector Preview Canvas!
    // ------------------------------------------------------------------------
    let preview_bg = session
        .world
        .active_compiled_screen()
        .map(|s| oklch_to_lin_rgba(s.graph.background))
        .unwrap_or(c_bg_panel);
    emit_rounded_rect_bordered_2d(
        &mut ui,
        lay.preview_x,
        lay.preview_y,
        lay.preview_w,
        lay.preview_h,
        8.0,
        preview_bg,
        Some(c_border),
        true,
        LAYER_UI_PANEL,
        3,
    );
    hit_zones.push((
        UiHitZone {
            id: IDE_HIT_PREVIEW_AREA,
            kind: 0,
            x: lay.preview_x as f32,
            y: lay.preview_y as f32,
            w: lay.preview_w as f32,
            h: lay.preview_h as f32,
            track_x: 0.0,
            track_w: 0.0,
            min_v: 0.0,
            max_v: 1.0,
        },
        String::from("live_preview_canvas"),
    ));

    // Preview header strip
    emit_rounded_rect_bordered_2d(
        &mut ui,
        lay.preview_x,
        lay.preview_y,
        lay.preview_w,
        24.0,
        6.0,
        c_bg_card,
        Some(c_border),
        true,
        LAYER_UI_PANEL,
        2,
    );
    let prev_hdr = format!(
        "LIVE VECTOR PREVIEW ({}) — CLICK TO INTERACT / RIGHT-CLICK FOR SCOPED MENU",
        session.world.nav.pointer.viewport_id.to_ascii_uppercase()
    );
    mono.emit_text_2d(&mut ui, &prev_hdr, lay.preview_x + 10.0, lay.preview_y + 7.5, 8.0, c_border_accent);

    // Map live compiled world design_viewport into preview pane cleanly
    let vp = session
        .world
        .active_compiled_screen()
        .map(|s| s.graph.design_viewport)
        .unwrap_or(vux_math::Viewport {
            width: 640,
            height: 520,
            dpi_scale: 1.0,
            bit_depth: 8,
        });
    let stage_x = lay.preview_x + 10.0;
    let stage_y = lay.preview_y + 30.0;
    let stage_w = (lay.preview_w - 20.0).max(120.0);
    let stage_h = (lay.preview_h - 86.0).max(120.0);
    let scale = (stage_w / (vp.width as f64).max(1.0))
        .min(stage_h / (vp.height as f64).max(1.0))
        .clamp(0.2, 2.0);

    // Painter-sort entities by Z depth (0-byte hardware Z-buffer!)
    let segs = session.world.contour_segs();
    let mut draw_order: Vec<(f64, usize, u32)> = session
        .world
        .entity_order
        .iter()
        .enumerate()
        .filter_map(|(idx, &eid)| {
            let e = session.world.entities.get(&eid)?;
            if !e.visible {
                return None;
            }
            let aabb = e.aabb_3d(segs);
            let center_z = (aabb.min.z + aabb.max.z) * 0.5;
            Some((center_z, idx, eid))
        })
        .collect();
    draw_order.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| a.1.cmp(&b.1))
    });

    // Dynamic chrome reserve ensures telemetry bar, SignatureHelp, Autocomplete, and ContextMenu
    // NEVER get clipped out of the 80,000-triangle WASM buffer even under 300+ visible widgets!
    let chrome_reserve = 8_000u32
        + if session.signature.is_some() { 2_000 } else { 0 }
        + if session.completion_open { 4_500 } else { 0 }
        + if session.context_menu_open { 3_500 } else { 0 };
    let preview_tri_cap = 78_000u32.saturating_sub(chrome_reserve);

    for (_, _, eid) in &draw_order {
        // Guard WASM triangle budget & cull offscreen widgets (eliminates 300+ widget triangle blowup!)
        if ui.tri_count >= preview_tri_cap {
            break;
        }
        let Some(ent) = session.world.entities.get(eid) else {
            continue;
        };
        let (rx, ry, rw, rh) = ent.rect_2d(segs);
        let sx = stage_x + rx * scale;
        let sy = stage_y + ry * scale;
        let sw = (rw * scale).max(4.0);
        let sh = (rh * scale).max(4.0);
        if sx + sw < stage_x - 2.0
            || sx > stage_x + stage_w + 2.0
            || sy + sh < stage_y - 2.0
            || sy > stage_y + stage_h + 2.0
        {
            continue;
        }
        let fill_lin = match ent.node.material.fill {
            PaintStyle::Solid(c) => oklch_to_lin_rgba(c),
            _ => c_bg_card,
        };
        let stroke_lin = match ent.node.material.stroke {
            PaintStyle::Solid(c) => Some(oklch_to_lin_rgba(c)),
            _ => None,
        };
        let opaque = ent.node.material.opaque;
        match ent.node.geom {
            Some(PrimitiveGeom::Sphere { .. }) => {
                emit_circle_2d(
                    &mut ui,
                    sx + sw * 0.5,
                    sy + sh * 0.5,
                    (sw.min(sh) * 0.5).max(3.0),
                    20,
                    fill_lin,
                    opaque,
                    LAYER_SCENE_SOLID,
                );
            }
            Some(PrimitiveGeom::Torus { .. }) => {
                let r_out = (sw.min(sh) * 0.5).max(4.0);
                emit_circle_2d(&mut ui, sx + sw * 0.5, sy + sh * 0.5, r_out, 24, fill_lin, opaque, LAYER_SCENE_SOLID);
                emit_circle_2d(&mut ui, sx + sw * 0.5, sy + sh * 0.5, r_out * 0.52, 20, preview_bg, true, LAYER_SCENE_SOLID);
            }
            Some(PrimitiveGeom::Line(_)) => {
                emit_line_2d(&mut ui, sx, sy + sh * 0.5, sx + sw, sy + sh * 0.5, 2.0, fill_lin, LAYER_SCENE_SOLID);
            }
            Some(PrimitiveGeom::ExtrudedRoundedRect { corner_radius, .. }) => {
                if fill_lin[3] > 0.02 {
                    emit_rounded_rect_bordered_2d(
                        &mut ui,
                        sx,
                        sy,
                        sw,
                        sh,
                        corner_radius * scale,
                        fill_lin,
                        stroke_lin,
                        opaque,
                        LAYER_SCENE_SOLID,
                        4,
                    );
                }
            }
            Some(_) if fill_lin[3] > 0.02 => {
                emit_rounded_rect_bordered_2d(
                    &mut ui,
                    sx,
                    sy,
                    sw,
                    sh,
                    (sh * 0.45).min(sw * 0.45),
                    fill_lin,
                    stroke_lin,
                    opaque,
                    LAYER_SCENE_SOLID,
                    4,
                );
            }
            Some(_) | None => {}
        }

        if let Some(ref txt) = ent.node.text {
            let fsz = (txt.style.size_em * scale * 0.78).clamp(7.5, 18.0);
            let tc = oklch_to_lin_rgba(txt.color);
            let max_c = ((sw - 8.0) / (fsz * 0.62)).max(4.0) as usize;
            let clipped = clip_chars(&txt.content, max_c);
            let tx = if ent.kind == "button" || ent.kind == "badge" {
                sx + ((sw - sans.measure_text(clipped, fsz)) * 0.5).max(4.0)
            } else {
                sx + 8.0
            };
            let ty = if ent.kind == "button" || ent.kind == "input" || ent.kind == "badge" || ent.kind == "switch" {
                sy + ((sh - fsz) * 0.5).max(2.0)
            } else {
                sy + 8.0
            };
            sans.emit_text_2d(&mut ui, clipped, tx, ty, fsz, tc);
        }
    }

    // Preview bottom runtime telemetry bar
    let tele_y = lay.preview_y + lay.preview_h - 48.0;
    emit_rounded_rect_bordered_2d(
        &mut ui,
        lay.preview_x + 8.0,
        tele_y,
        lay.preview_w - 16.0,
        40.0,
        6.0,
        c_bg_card,
        Some(c_border),
        true,
        LAYER_UI_PANEL,
        2,
    );
    mono.emit_text_2d(
        &mut ui,
        clip_chars(&session.status_banner, 78),
        lay.preview_x + 16.0,
        tele_y + 7.0,
        8.5,
        c_text,
    );
    let scope_txt = format!(
        "SCOPE: {}",
        clip_chars(&session.world.scope_path_for_viewport().format_chain(), 74)
    );
    mono.emit_text_2d(&mut ui, &scope_txt, lay.preview_x + 16.0, tele_y + 23.0, 8.0, c_muted);

    // ------------------------------------------------------------------------
    // 6. Floating Parameter Documentation Card (`SignatureHelp`)
    // ------------------------------------------------------------------------
    if let Some(ref sig) = session.signature {
        let sig_w = 420.0_f64.min((lay.editor_w - 20.0).max(160.0));
        let sig_h = 56.0;
        let sig_min_x = lay.editor_x + 12.0;
        let sig_max_x = (lay.editor_x + lay.editor_w - sig_w - 8.0).max(sig_min_x);
        let sx = cursor_screen_xy.0.clamp(sig_min_x, sig_max_x);
        let sy = (cursor_screen_xy.1 - sig_h - 6.0).max(lay.editor_y + 28.0);
        emit_web_shadow_2d(&mut ui, sx, sy, sig_w, sig_h, 6.0);
        emit_rounded_rect_bordered_2d(&mut ui, sx, sy, sig_w, sig_h, 6.0, c_bg_popup, Some(c_border_accent), true, LAYER_UI_WIDGET, 3);
        mono.emit_text_2d(&mut ui, clip_chars(&sig.label, 58), sx + 10.0, sy + 7.0, 8.5, c_border_accent);
        let param_desc = sig
            .parameters
            .get(sig.active_parameter)
            .map(|p| format!("{}: {} — {}", p.name, p.type_sig, p.description))
            .unwrap_or_else(|| sig.documentation.clone());
        mono.emit_text_2d(&mut ui, clip_chars(&param_desc, 60), sx + 10.0, sy + 22.0, 8.0, c_text);
        mono.emit_text_2d(&mut ui, &format!("TIP: {}", clip_chars(&sig.tip, 56)), sx + 10.0, sy + 37.0, 7.8, c_emerald);
    }

    // ------------------------------------------------------------------------
    // 7. Floating VSCode-Grade Autocomplete Popup + Side Documentation Panel!
    // ------------------------------------------------------------------------
    if session.completion_open
        && let Some(ref comp) = session.completion
            && !comp.items.is_empty() {
                let visible_n = comp.items.len().min(7);
                let row_h = 22.0;
                let list_w = 248.0;
                let doc_w = 256.0;
                let pop_h = ((visible_n as f64) * row_h + 24.0).max(124.0);
                let pop_min_x = lay.editor_x + 12.0;
                let pop_max_x = (lay.w - (list_w + doc_w) - 16.0).max(pop_min_x);
                let px = cursor_screen_xy.0.clamp(pop_min_x, pop_max_x);
                let py = if cursor_screen_xy.1 + lay.line_h + pop_h < lay.h - 10.0 {
                    cursor_screen_xy.1 + lay.line_h + 4.0
                } else {
                    (cursor_screen_xy.1 - pop_h - 6.0).max(lay.top_h + 8.0)
                };

                emit_web_shadow_2d(&mut ui, px, py, list_w + doc_w + 4.0, pop_h, 7.0);
                // Backdrop hit-zone prevents clicks on autocomplete chrome/doc card from falling through!
                hit_zones.push((
                    UiHitZone {
                        id: IDE_HIT_POPUP_BACKDROP,
                        kind: 0,
                        x: px as f32,
                        y: py as f32,
                        w: (list_w + doc_w + 4.0) as f32,
                        h: pop_h as f32,
                        track_x: 0.0,
                        track_w: 0.0,
                        min_v: 0.0,
                        max_v: 1.0,
                    },
                    String::from("ac_popup_backdrop"),
                ));
                emit_rounded_rect_bordered_2d(&mut ui, px, py, list_w, pop_h, 7.0, c_bg_popup, Some(c_border_accent), true, LAYER_UI_WIDGET, 3);
                mono.emit_text_2d(
                    &mut ui,
                    &format!("{}  [TAB]", comp.context_label.to_ascii_uppercase()),
                    px + 8.0,
                    py + 6.0,
                    7.8,
                    c_muted,
                );

                // Sliding scroll window keeping `session.completion_selected` always visible!
                let sel_clamped = session.completion_selected.min(comp.items.len().saturating_sub(1));
                let win_start = if sel_clamped >= visible_n {
                    sel_clamped + 1 - visible_n
                } else {
                    0
                };
                for (vis_i, (abs_i, item)) in comp
                    .items
                    .iter()
                    .enumerate()
                    .skip(win_start)
                    .take(visible_n)
                    .enumerate()
                {
                    let ry = py + 20.0 + (vis_i as f64) * row_h;
                    let selected = abs_i == sel_clamped;
                    if selected {
                        emit_rounded_rect_bordered_2d(
                            &mut ui,
                            px + 4.0,
                            ry,
                            list_w - 8.0,
                            row_h - 2.0,
                            4.0,
                            c_active_btn,
                            None,
                            true,
                            LAYER_UI_WIDGET,
                            2,
                        );
                    }
                    // Kind icon badge
                    let b_col = completion_badge_color(item.kind);
                    emit_rounded_rect_bordered_2d(&mut ui, px + 8.0, ry + 3.0, 22.0, 14.0, 3.0, b_col, None, true, LAYER_UI_WIDGET, 2);
                    mono.emit_text_2d(&mut ui, item.kind.badge(), px + 11.0, ry + 6.0, 7.2, oklch_deg_to_lin_f32(0.12, 0.02, 255.0, 1.0));
                    mono.emit_text_2d(&mut ui, clip_chars(&item.label, 24), px + 36.0, ry + 5.5, 9.0, c_text);

                    hit_zones.push((
                        UiHitZone {
                            id: IDE_HIT_AC_ITEM_BASE + abs_i as u32,
                            kind: 1,
                            x: (px + 4.0) as f32,
                            y: ry as f32,
                            w: (list_w - 8.0) as f32,
                            h: row_h as f32,
                            track_x: 0.0,
                            track_w: 0.0,
                            min_v: 0.0,
                            max_v: 1.0,
                        },
                        format!("ac_{}", item.label),
                    ));
                }

                // Side Documentation Card for selected completion item (uses `sel_clamped` so card never blanks!)
                if let Some(sel) = comp.items.get(sel_clamped) {
                    let dx = px + list_w + 4.0;
                    emit_rounded_rect_bordered_2d(&mut ui, dx, py, doc_w, pop_h, 7.0, c_bg_popup, Some(c_border), true, LAYER_UI_WIDGET, 3);
                    sans.emit_text_2d(&mut ui, clip_chars(&sel.label, 24), dx + 10.0, py + 8.0, 10.0, c_border_accent);
                    mono.emit_text_2d(&mut ui, clip_chars(&sel.detail, 32), dx + 10.0, py + 24.0, 8.0, c_amber);
                    let doc_line1 = clip_chars(&sel.documentation, 34);
                    mono.emit_text_2d(&mut ui, doc_line1, dx + 10.0, py + 44.0, 8.0, c_text);
                    if sel.documentation.len() > doc_line1.len() {
                        let rest = sel.documentation[doc_line1.len()..].trim_start();
                        mono.emit_text_2d(&mut ui, clip_chars(rest, 34), dx + 10.0, py + 58.0, 8.0, c_text);
                    }
                    mono.emit_text_2d(&mut ui, &format!("TIP: {}", clip_chars(&sel.tip, 29)), dx + 10.0, py + 82.0, 7.8, c_emerald);
                    if sel.is_snippet {
                        mono.emit_text_2d(&mut ui, "SNIPPET TABSTOPS: PRESS TAB", dx + 10.0, py + pop_h - 18.0, 7.5, c_muted);
                    }
                }
            }

    // ------------------------------------------------------------------------
    // 8. Floating Right-Click 5-Tier Scope-Aware Contextual Menu!
    // ------------------------------------------------------------------------
    if session.context_menu_open && !session.context_menu_items.is_empty() {
        let count = session.context_menu_items.len().min(8);
        let mw = 250.0;
        let row_h = 24.0;
        let mh = (count as f64) * row_h + 24.0;
        let ctx_max_x = (lay.w - mw - 12.0).max(12.0);
        let ctx_min_y = lay.top_h + 12.0;
        let ctx_max_y = (lay.h - mh - 12.0).max(ctx_min_y);
        let mx_raw = session.context_menu_pos.0 as f64;
        let my_raw = session.context_menu_pos.1 as f64;
        let mx = if mx_raw.is_finite() { mx_raw } else { 12.0 }.clamp(12.0, ctx_max_x);
        let my = if my_raw.is_finite() { my_raw } else { ctx_min_y }.clamp(ctx_min_y, ctx_max_y);

        emit_web_shadow_2d(&mut ui, mx, my, mw, mh, 7.0);
        // Backdrop hit-zone prevents clicks on context menu header/borders from falling through!
        hit_zones.push((
            UiHitZone {
                id: IDE_HIT_POPUP_BACKDROP,
                kind: 0,
                x: mx as f32,
                y: my as f32,
                w: mw as f32,
                h: mh as f32,
                track_x: 0.0,
                track_w: 0.0,
                min_v: 0.0,
                max_v: 1.0,
            },
            String::from("ctx_popup_backdrop"),
        ));
        emit_rounded_rect_bordered_2d(&mut ui, mx, my, mw, mh, 7.0, c_bg_popup, Some(c_border_accent), true, LAYER_UI_WIDGET, 3);
        mono.emit_text_2d(&mut ui, "CONTEXTUAL ACTIONS (5 SCOPES)", mx + 10.0, my + 6.0, 7.8, c_muted);

        for (idx, item) in session.context_menu_items.iter().take(count).enumerate() {
            let ry = my + 20.0 + (idx as f64) * row_h;
            emit_rounded_rect_bordered_2d(&mut ui, mx + 4.0, ry, mw - 8.0, row_h - 2.0, 4.0, c_bg_card, None, true, LAYER_UI_WIDGET, 2);
            let badge = scope_badge(item.origin_scope);
            emit_rounded_rect_bordered_2d(&mut ui, mx + 8.0, ry + 4.0, 22.0, 14.0, 3.0, c_active_btn, None, true, LAYER_UI_WIDGET, 2);
            mono.emit_text_2d(&mut ui, badge, mx + 11.0, ry + 7.0, 7.2, c_text);
            sans.emit_text_2d(&mut ui, clip_chars(&item.label, 24), mx + 36.0, ry + 6.5, 8.8, c_text);
            if let Some(ref sc) = item.shortcut {
                mono.emit_text_2d(&mut ui, sc, mx + mw - 36.0, ry + 7.0, 7.8, c_muted);
            }
            hit_zones.push((
                UiHitZone {
                    id: IDE_HIT_CTX_ITEM_BASE + idx as u32,
                    kind: 1,
                    x: (mx + 4.0) as f32,
                    y: ry as f32,
                    w: (mw - 8.0) as f32,
                    h: row_h as f32,
                    track_x: 0.0,
                    track_w: 0.0,
                    min_v: 0.0,
                    max_v: 1.0,
                },
                format!("ctx_{}", item.id),
            ));
        }
    }

    let mut hasher = Sha256Hasher::new();
    hasher.update(b"vux-dsl-ide-frame/1.0");
    hasher.update(&ui.tri_count.to_le_bytes());
    hasher.update(&session.compile_revision.to_le_bytes());
    hasher.update(&session.world.state_sha256());
    let frame_sha256 = hasher.finalize();

    DslIdeFrame {
        ui,
        mvp_ui: mat4_ortho_2d_col_major(lay.w, lay.h),
        hit_zones,
        frame_sha256,
        preview_entity_count: session.world.entities.len() as u32,
        diag_error_count: session.error_count() as u32,
        diag_warning_count: session.compiled.warning_count() as u32,
    }
}

/// Maps a screen pointer click `(mx, my)` into IDE widget actions, editor cursor placement,
/// or live preview interactive clicks! Returns `true` if state changed.
pub fn handle_ide_pointer_down(
    session: &mut DslEditorSession,
    viewport_w: f64,
    viewport_h: f64,
    mx: f32,
    my: f32,
    is_right_click: bool,
    render_mode: &mut u32,
) -> bool {
    if !mx.is_finite() || !my.is_finite() {
        return false;
    }
    let lay = IdeLayout::compute(viewport_w, viewport_h);
    let frame = render_dsl_ide_frame(session, lay.w, lay.h, *render_mode, 0.0);

    // Hit-test topmost floating widgets first (reverse order!)
    for (hz, _) in frame.hit_zones.iter().rev() {
        if mx >= hz.x && mx <= hz.x + hz.w && my >= hz.y && my <= hz.y + hz.h {
            if hz.id >= IDE_HIT_CTX_ITEM_BASE && hz.id < IDE_HIT_CTX_ITEM_BASE + 100 {
                let idx = (hz.id - IDE_HIT_CTX_ITEM_BASE) as usize;
                if let Some(item) = session.context_menu_items.get(idx).cloned() {
                    let _ = session.world.execute_context_menu_item(&item.id);
                    session.context_menu_open = false;
                    session.status_banner = format!("EXECUTED CONTEXT ACTION: {}", item.label);
                    return true;
                }
            }
            if hz.id == IDE_HIT_POPUP_BACKDROP {
                return true;
            }
            if hz.id >= IDE_HIT_AC_ITEM_BASE && hz.id < IDE_HIT_AC_ITEM_BASE + 100 {
                session.completion_selected = (hz.id - IDE_HIT_AC_ITEM_BASE) as usize;
                return session.accept_completion();
            }
            if hz.id >= IDE_HIT_QUICKFIX_BASE && hz.id < IDE_HIT_QUICKFIX_BASE + 100 {
                let idx = (hz.id - IDE_HIT_QUICKFIX_BASE) as usize;
                return session.apply_diagnostic_fix(idx);
            }
            if hz.id >= IDE_HIT_BREADCRUMB_BASE && hz.id < IDE_HIT_BREADCRUMB_BASE + 8 {
                let idx = (hz.id - IDE_HIT_BREADCRUMB_BASE) as usize;
                let _ = session.world.click_breadcrumb(idx);
                session.context_menu_open = false;
                session.status_banner = format!("BREADCRUMB -> {}", session.world.nav.pointer.viewport_id);
                return true;
            }
            if hz.id >= IDE_HIT_PRESET_BASE && hz.id < IDE_HIT_PRESET_BASE + DSL_PRESET_COUNT as u32 {
                session.load_preset((hz.id - IDE_HIT_PRESET_BASE) as usize);
                return true;
            }
            match hz.id {
                IDE_HIT_MODE_SOLID => {
                    *render_mode = 0;
                    return true;
                }
                IDE_HIT_MODE_WIRE => {
                    *render_mode = 1;
                    return true;
                }
                IDE_HIT_MODE_XRAY => {
                    *render_mode = 2;
                    return true;
                }
                IDE_HIT_OPEN_AC => {
                    session.refresh_intellisense(true);
                    return true;
                }
                IDE_HIT_RUN_VM => {
                    let rep = crate::vm::VectorUxTestVm::run_bundle_suites(&session.compiled);
                    session.status_banner = format!(
                        "VM: {}/{} PASS ({}/{} STEPS)",
                        rep.passed_cases, rep.total_cases, rep.passed_steps, rep.total_steps
                    );
                    session.last_vm_report = Some(rep);
                    return true;
                }
                IDE_HIT_PREVIEW_AREA => {
                    let vp = session
                        .world
                        .active_compiled_screen()
                        .map(|s| s.graph.design_viewport)
                        .unwrap_or(vux_math::Viewport {
                            width: 640,
                            height: 520,
                            dpi_scale: 1.0,
                            bit_depth: 8,
                        });
                    let stage_x = lay.preview_x + 10.0;
                    let stage_y = lay.preview_y + 30.0;
                    let stage_w = (lay.preview_w - 20.0).max(120.0);
                    let stage_h = (lay.preview_h - 86.0).max(120.0);
                    let scale = (stage_w / (vp.width as f64).max(1.0))
                        .min(stage_h / (vp.height as f64).max(1.0))
                        .clamp(0.2, 2.0);
                    let vx = ((mx as f64) - stage_x) / scale;
                    let vy = ((my as f64) - stage_y) / scale;
                    if is_right_click {
                        session.preview_right_click(vx, vy, mx, my);
                    } else {
                        session.preview_click(vx, vy);
                    }
                    return true;
                }
                IDE_HIT_EDITOR_AREA => {
                    session.context_menu_open = false;
                    let code_top = lay.editor_y + 28.0;
                    let code_x = lay.editor_x + lay.gutter_w + 8.0;
                    let row = (((my as f64) - code_top) / lay.line_h).max(0.0) as usize;
                    let col = ((((mx as f64) - code_x) / (lay.font_px * 0.68)) + 0.5).max(0.0) as u32 + 1;
                    let line = (session.scroll_line + row + 1) as u32;
                    session.set_cursor_line_col(line, col);
                    return true;
                }
                _ => {}
            }
        }
    }
    session.context_menu_open = false;
    false
}

fn safe_slice(s: &str, start: usize, end: usize) -> &str {
    let mut a = start.min(s.len());
    let mut b = end.min(s.len());
    if b < a {
        b = a;
    }
    while a > 0 && !s.is_char_boundary(a) {
        a -= 1;
    }
    while b > a && !s.is_char_boundary(b) {
        b -= 1;
    }
    &s[a..b]
}

fn clip_chars(s: &str, max_chars: usize) -> &str {
    if max_chars == 0 {
        return "";
    }
    for (count, (idx, _)) in s.char_indices().enumerate() {
        if count >= max_chars {
            return &s[..idx];
        }
    }
    s
}
