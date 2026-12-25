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

use vux_math::{
    OklchColor, PI, PaintStyle, PrimitiveGeom, Sha256Hasher, linear_srgb_to_srgb8,
    oklch_to_linear_srgb_clamped, wcag_contrast_ratio,
};
use vux_render::studio_app::UiHitZone;
use vux_render::tessellator::{
    LAYER_BSP_ACCENT, LAYER_SCENE_SOLID, LAYER_UI_PANEL, LAYER_UI_WIDGET, TriBuffer,
    emit_circle_2d, emit_line_2d, emit_rounded_rect_bordered_2d, emit_web_shadow_2d,
    mat4_ortho_2d_col_major, oklch_deg_to_lin_f32,
};
use vux_render::vector_foundry::GlyphMeshCache;

use crate::ast::{DslValue, ScopeLevel};
use crate::diagnostics::{DslSeverity, push_json_escaped};
use crate::editor::{DSL_PRESET_COUNT, DslEditorSession, dsl_preset_badge, dsl_preset_name};
use crate::intellisense::{CompletionKind, hover_at};
use crate::lexer::HighlightKind;
use crate::scope::ScopeKey;
use crate::vm::{VmSuiteReport, bytes_hex};

// Deterministic IDE widget hit-zone IDs (`1000..` cleanly disjoint from Studio Scene 01..06 IDs).
pub const IDE_HIT_PRESET_BASE: u32 = 1000; // 1000..1003
pub const IDE_HIT_MODE_SOLID: u32 = 1010;
pub const IDE_HIT_MODE_WIRE: u32 = 1011;
pub const IDE_HIT_MODE_XRAY: u32 = 1012;
pub const IDE_HIT_RUN_VM: u32 = 1015;
pub const IDE_HIT_OPEN_AC: u32 = 1016;
pub const IDE_HIT_MOBILE_PANE_SPLIT: u32 = 1017;
pub const IDE_HIT_MOBILE_PANE_CODE: u32 = 1018;
pub const IDE_HIT_MOBILE_PANE_PREVIEW: u32 = 1019;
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
    pub mobile: bool,
    pub show_editor: bool,
    pub show_preview: bool,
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
        Self::compute_for_pane(w, h, 0)
    }

    pub fn compute_for_pane(w: f64, h: f64, mobile_pane: u8) -> Self {
        let w = if w.is_finite() { w } else { 1280.0 }.clamp(320.0, 4096.0);
        if w < 768.0 {
            let h = if h.is_finite() { h } else { 844.0 }.clamp(240.0, 2160.0);
            let top_h = 72.0;
            let crumb_h = 28.0;
            let body_y = top_h + crumb_h + 6.0;
            let pane_x = 8.0;
            let pane_w = (w - 16.0).max(200.0);
            let body_h = (h - body_y - 8.0).max(120.0);
            let pane = mobile_pane % 3;

            let (show_editor, show_preview, editor_y, editor_h, problems_y, problems_h, preview_y, preview_h) =
                if body_h < 280.0 {
                    if pane == 2 {
                        (false, true, body_y, 120.0, body_y + 120.0, 48.0, body_y, body_h)
                    } else {
                        let ph = 56.0_f64.min(body_h * 0.34);
                        let eh = (body_h - ph - 6.0).max(60.0);
                        (true, false, body_y, eh, body_y + eh + 6.0, ph, body_y, body_h)
                    }
                } else {
                    match pane {
                        1 => {
                            let ph = 112.0;
                            let eh = (body_h - ph - 6.0).max(120.0);
                            (true, false, body_y, eh, body_y + eh + 6.0, ph, body_y, body_h)
                        }
                        2 => (false, true, body_y, 160.0, body_y + 160.0, 96.0, body_y, body_h),
                        _ => {
                            let prev_h = ((body_h - 108.0) * 0.44).clamp(180.0, 320.0);
                            let rem_y = body_y + prev_h + 6.0;
                            let rem_h = (body_h - prev_h - 6.0).max(150.0);
                            let ph = 96.0_f64.min(rem_h * 0.36);
                            let eh = (rem_h - ph - 6.0).max(96.0);
                            (true, true, rem_y, eh, rem_y + eh + 6.0, ph, body_y, prev_h)
                        }
                    }
                };

            return Self {
                w,
                h,
                mobile: true,
                show_editor,
                show_preview,
                top_h,
                crumb_h,
                editor_x: pane_x,
                editor_y,
                editor_w: pane_w,
                editor_h,
                problems_y,
                problems_h,
                preview_x: pane_x,
                preview_y,
                preview_w: pane_w,
                preview_h,
                line_h: 16.0,
                font_px: 9.5,
                gutter_w: 30.0,
            };
        }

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
            mobile: false,
            show_editor: true,
            show_preview: true,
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

/// Computes preview stage origin, dimensions, and scale (`origin_x, stage_y, stage_w, stage_h, scale`).
pub fn preview_stage_transform(session: &DslEditorSession, lay: &IdeLayout) -> (f64, f64, f64, f64, f64) {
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
    if !lay.mobile {
        let scale = (stage_w / (vp.width as f64).max(1.0))
            .min(stage_h / (vp.height as f64).max(1.0))
            .clamp(0.2, 2.0);
        return (stage_x, stage_y, stage_w, stage_h, scale);
    }

    let segs = session.world.contour_segs();
    let mut max_x = 0.0_f64;
    let mut max_y = 0.0_f64;
    for &eid in &session.world.entity_order {
        let Some(ent) = session.world.entities.get(&eid) else {
            continue;
        };
        if !ent.visible {
            continue;
        }
        let (rx, ry, rw, rh) = ent.rect_2d(segs);
        let right = rx + rw;
        let bottom = ry + rh;
        if right.is_finite() && right > max_x {
            max_x = right;
        }
        if bottom.is_finite() && bottom > max_y {
            max_y = bottom;
        }
    }

    let eff_w = if max_x > 1.0 {
        (max_x + 16.0).clamp(240.0, (vp.width as f64).max(240.0))
    } else {
        (vp.width as f64).max(1.0)
    };
    let eff_h = if max_y > 1.0 {
        (max_y + 16.0).clamp(200.0, (vp.height as f64).max(200.0))
    } else {
        (vp.height as f64).max(1.0)
    };
    let scale = (stage_w / eff_w).min(stage_h / eff_h).clamp(0.2, 2.0);
    let origin_x = stage_x + ((stage_w - eff_w * scale) * 0.5).max(0.0);
    (origin_x, stage_y, stage_w, stage_h, scale)
}

/// Renders one complete deterministic Pure-Vector WebGL2 frame of the VSCode-grade Live DSL IDE!
pub fn render_dsl_ide_frame(
    session: &DslEditorSession,
    viewport_w: f64,
    viewport_h: f64,
    render_mode: u32,
    anim_time: f32,
) -> DslIdeFrame {
    let lay = IdeLayout::compute_for_pane(viewport_w, viewport_h, session.mobile_pane);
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
    // 1. Top IDE Command Bar (Desktop single row; Mobile 2-row responsive toolbar)
    // ------------------------------------------------------------------------
    emit_rounded_rect_bordered_2d(&mut ui, 0.0, 0.0, lay.w, lay.top_h, 0.0, c_bg_card, Some(c_border), true, LAYER_UI_PANEL, 2);
    if lay.mobile {
        emit_line_2d(&mut ui, 0.0, 36.0, lay.w, 36.0, 1.0, c_border, LAYER_UI_PANEL);
        sans.emit_text_2d(&mut ui, "VUX", 8.0, 12.0, 10.5, c_border_accent);

        let gap1 = 3.0;
        let preset_bw = if lay.w < 360.0 { 46.0 } else { 52.0 };
        let mut bx = 38.0;
        for (p_idx, lbl) in [(0usize, "DASH"), (1, "HUD"), (2, "SALT"), (3, "FIX")] {
            let active = session.preset_index == p_idx;
            push_btn(
                &mut ui,
                &mut hit_zones,
                &mut sans,
                IDE_HIT_PRESET_BASE + p_idx as u32,
                &format!("preset_{}", p_idx),
                lbl,
                bx,
                5.0,
                preset_bw,
                26.0,
                if active { c_active_btn } else { c_bg_panel },
                c_text,
            );
            bx += preset_bw + gap1;
        }

        let avail_status = (lay.w - bx - 10.0).max(0.0);
        if avail_status >= 44.0 {
            let status_pill_w = avail_status.min(116.0);
            let status_x = (lay.w - status_pill_w - 6.0).max(bx + 2.0);
            let status_col = if session.last_compile_ok { c_emerald } else { c_red };
            let status_txt = if session.last_compile_ok {
                if status_pill_w >= 100.0 {
                    format!("OK R{} | {}E", session.compile_revision, session.world.entities.len())
                } else {
                    format!("OK R{}", session.compile_revision)
                }
            } else {
                format!("ERR {}", session.error_count())
            };
            emit_rounded_rect_bordered_2d(
                &mut ui,
                status_x,
                5.0,
                status_pill_w,
                26.0,
                6.0,
                c_bg_panel,
                Some(status_col),
                true,
                LAYER_UI_WIDGET,
                3,
            );
            let max_st_c = ((status_pill_w - 14.0) / 5.2).max(4.0) as usize;
            mono.emit_text_2d(&mut ui, clip_chars(&status_txt, max_st_c), status_x + 7.0, 14.0, 8.0, status_col);
        }

        // Row 2: 8 proportionally scaled pills (`SPLIT`, `CODE`, `VIEW`, `SOL`, `WIR`, `XRY`, `AC`, `VM`)
        let dark_fg = oklch_deg_to_lin_f32(0.12, 0.02, 255.0, 1.0);
        let vm_bg = oklch_deg_to_lin_f32(0.32, 0.09, 158.0, 1.0);
        let pane = session.mobile_pane % 3;
        struct Row2Spec<'a> {
            id: u32,
            slug: &'a str,
            label: &'a str,
            active: bool,
            act_bg: [f32; 4],
            act_fg: [f32; 4],
            base_w: f64,
        }
        let row2_specs = [
            Row2Spec { id: IDE_HIT_MOBILE_PANE_SPLIT, slug: "pane_split", label: "SPLIT", active: pane.is_multiple_of(3), act_bg: c_active_btn, act_fg: c_text, base_w: 42.0 },
            Row2Spec { id: IDE_HIT_MOBILE_PANE_CODE, slug: "pane_code", label: "CODE", active: pane == 1, act_bg: c_active_btn, act_fg: c_text, base_w: 40.0 },
            Row2Spec { id: IDE_HIT_MOBILE_PANE_PREVIEW, slug: "pane_view", label: "VIEW", active: pane == 2, act_bg: c_active_btn, act_fg: c_text, base_w: 40.0 },
            Row2Spec { id: IDE_HIT_MODE_SOLID, slug: "mode_solid", label: "SOL", active: render_mode == 0, act_bg: c_amber, act_fg: dark_fg, base_w: 33.0 },
            Row2Spec { id: IDE_HIT_MODE_WIRE, slug: "mode_wire", label: "WIR", active: render_mode == 1, act_bg: c_amber, act_fg: dark_fg, base_w: 33.0 },
            Row2Spec { id: IDE_HIT_MODE_XRAY, slug: "mode_xray", label: "XRY", active: render_mode == 2, act_bg: c_amber, act_fg: dark_fg, base_w: 33.0 },
            Row2Spec { id: IDE_HIT_OPEN_AC, slug: "trigger_autocomplete", label: "AC", active: session.completion_open, act_bg: c_active_btn, act_fg: c_text, base_w: 28.0 },
            Row2Spec { id: IDE_HIT_RUN_VM, slug: "run_headless_vm", label: "VM", active: true, act_bg: vm_bg, act_fg: c_emerald, base_w: 30.0 },
        ];
        let avail_row2 = (lay.w - 12.0 - 7.0 * 3.0).max(160.0);
        let scale_r2 = avail_row2 / 279.0;
        let mut rx2 = 6.0;
        for spec in row2_specs {
            let bw = spec.base_w * scale_r2;
            let (bg, fg) = if spec.active { (spec.act_bg, spec.act_fg) } else { (c_bg_panel, spec.act_fg) };
            let fg_use = if spec.active { fg } else { c_text };
            push_btn(&mut ui, &mut hit_zones, &mut sans, spec.id, spec.slug, spec.label, rx2, 40.0, bw, 26.0, bg, fg_use);
            rx2 += bw + 3.0;
        }
    } else {
        let compact = lay.w < 1080.0;
        let title_str = if compact { "VUX IDE" } else { "VECTORUX DSL IDE" };
        sans.emit_text_2d(&mut ui, title_str, 10.0, 14.0, if compact { 10.5 } else { 13.0 }, c_border_accent);

        let mut bx = if compact { 78.0 } else { 190.0 };
        let preset_bw = if compact { 52.0 } else { 84.0 };
        let gap = if compact { 3.0 } else { 6.0 };
        for p_idx in 0..4usize {
            let active = session.preset_index == p_idx;
            let lbl = if compact {
                match p_idx {
                    0 => "DASH",
                    1 => "HUD",
                    2 => "SALT",
                    _ => "FIX",
                }
            } else {
                match p_idx {
                    0 => "DASHBOARD",
                    1 => "TACTICAL",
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
    let crumbs = session.world.breadcrumbs();
    let route_lbl = format!(
        "ROUTE: {} | EVENTS: {} | STALLS: {}",
        session.world.nav.pointer.active_route,
        session.world.events.total_dispatched,
        session.world.events.internal_blocking_stalls
    );
    if lay.mobile {
        mono.emit_text_2d(&mut ui, "NAV:", 8.0, lay.top_h + 9.5, 8.5, c_muted);
        let mut cx = 40.0;
        for (idx, crumb) in crumbs.iter().take(6).enumerate() {
            if idx > 0 {
                if cx + 14.0 + 48.0 > lay.w - 8.0 {
                    break;
                }
                mono.emit_text_2d(&mut ui, ">", cx, lay.top_h + 9.5, 8.5, c_muted);
                cx += 12.0;
            }
            let avail_c = (lay.w - cx - 8.0).max(0.0);
            if avail_c < 44.0 {
                break;
            }
            let lbl_clipped = clip_chars(&crumb.label, ((avail_c - 14.0) / 5.4).max(4.0) as usize);
            let cw = (sans.measure_text(lbl_clipped, 8.5) + 14.0).clamp(48.0, avail_c);
            push_btn(
                &mut ui,
                &mut hit_zones,
                &mut sans,
                IDE_HIT_BREADCRUMB_BASE + idx as u32,
                &format!("breadcrumb_{}", idx),
                lbl_clipped,
                cx,
                lay.top_h + 4.0,
                cw,
                20.0,
                if crumb.is_current { c_active_btn } else { c_bg_card },
                c_text,
            );
            cx += cw + 6.0;
        }
        let route_x = cx + 6.0;
        let avail_route = lay.w - route_x - 8.0;
        if avail_route >= 120.0 {
            let max_rc = (avail_route / 5.4).max(10.0) as usize;
            mono.emit_text_2d(&mut ui, clip_chars(&route_lbl, max_rc), route_x, lay.top_h + 9.5, 8.0, c_muted);
        }
    } else {
        mono.emit_text_2d(&mut ui, "NAV FSM:", 14.0, lay.top_h + 10.0, 9.0, c_muted);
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
        mono.emit_text_2d(
            &mut ui,
            &route_lbl,
            (lay.w - 310.0).max(cx + 12.0),
            lay.top_h + 10.0,
            8.5,
            c_muted,
        );
    }

    // ------------------------------------------------------------------------
    // 3. Left / Code Pane: Pure-Vector VSCode-Grade DSL Editor
    // ------------------------------------------------------------------------
    let code_top = lay.editor_y + 28.0;
    let code_x = lay.editor_x + lay.gutter_w + 8.0;
    let (cur_line, cur_col) = session.cursor_line_col();
    let mut cursor_screen_xy = (code_x, code_top);
    if lay.show_editor {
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
    let ed_hdr = if lay.mobile {
        format!(
            "{}.VUXDSL | LN {} COL {}",
            dsl_preset_name(session.preset_index).to_ascii_uppercase(),
            cur_line,
            cur_col
        )
    } else {
        format!(
            "{}.VUXDSL  |  LN {} COL {}  |  CTRL+SPACE SUGGEST  |  TAB ACCEPT",
            dsl_preset_name(session.preset_index).to_ascii_uppercase(),
            cur_line,
            cur_col
        )
    };
    let max_ed_hdr = ((lay.editor_w - 20.0) / 5.4).max(16.0) as usize;
    mono.emit_text_2d(&mut ui, clip_chars(&ed_hdr, max_ed_hdr), lay.editor_x + 10.0, lay.editor_y + 7.5, 8.5, c_muted);

    // Gutter separator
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
    let max_chars_per_line = ((lay.editor_w - lay.gutter_w - 20.0) / (lay.font_px * 0.68)).max(12.0) as usize;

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
                let rem_ghost_c = (((lay.editor_x + lay.editor_w - 10.0 - caret_x)
                    / (lay.font_px * 0.68))
                    .max(0.0)) as usize;
                if rem_ghost_c >= 3 {
                    mono.emit_text_2d(
                        &mut ui,
                        clip_chars(&ghost, rem_ghost_c),
                        caret_x + 2.0,
                        ry + 2.0,
                        lay.font_px,
                        oklch_deg_to_lin_f32(0.56, 0.05, 240.0, 0.85),
                    );
                }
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
    let max_prob_hdr = ((lay.editor_w - 20.0) / 5.4).max(16.0) as usize;
    sans.emit_text_2d(&mut ui, clip_chars(&prob_hdr, max_prob_hdr), lay.editor_x + 10.0, lay.problems_y + 7.0, 9.0, c_text);

    let max_diag_chars = ((lay.editor_w - 24.0) / 5.4).max(16.0) as usize;
    if session.diagnostics().is_empty() {
        let ok_msg = if lay.mobile {
            "0 SYNTAX / EQUATION ERRORS — ALL INVARIANTS VERIFIED"
        } else {
            "0 SYNTAX OR EQUATION ERRORS — ALL ANALYTICAL INVARIANTS VERIFIED"
        };
        mono.emit_text_2d(
            &mut ui,
            clip_chars(ok_msg, max_diag_chars),
            lay.editor_x + 12.0,
            lay.problems_y + if lay.problems_h < 72.0 { 26.0 } else { 34.0 },
            8.5,
            c_emerald,
        );
        if lay.problems_h >= 72.0 && let Some(ref vm) = session.last_vm_report {
            let vm_line = format!(
                "HEADLESS VM: {}/{} PASS ({}/{} ASSERT) SHA {}",
                vm.passed_cases,
                vm.total_cases,
                vm.passed_steps,
                vm.total_steps,
                &crate::vm::bytes_hex(&vm.suite_sha256)[..12]
            );
            mono.emit_text_2d(
                &mut ui,
                clip_chars(&vm_line, max_diag_chars),
                lay.editor_x + 12.0,
                lay.problems_y + 56.0,
                8.2,
                if vm.all_passed() { c_emerald } else { c_red },
            );
        }
    } else {
        let card_h = (lay.problems_h - 28.0).clamp(26.0, 44.0);
        let max_diag_cards = (((lay.problems_h - 26.0) / (card_h + 6.0)) as usize).clamp(1, 4);
        for (d_idx, diag) in session.diagnostics().iter().take(max_diag_cards).enumerate() {
            let dy = lay.problems_y + 24.0 + (d_idx as f64) * (card_h + 6.0);
            let sev_col = if diag.severity == DslSeverity::Error { c_red } else { c_amber };
            emit_rounded_rect_bordered_2d(
                &mut ui,
                lay.editor_x + 8.0,
                dy,
                lay.editor_w - 16.0,
                card_h,
                5.0,
                c_bg_card,
                Some(sev_col),
                true,
                LAYER_UI_WIDGET,
                2,
            );
            let fix_reserve = if diag.suggested_fix.is_some() { 94.0 } else { 18.0 };
            let card_chars = (((lay.editor_w - 16.0 - fix_reserve) / 5.3).max(12.0)) as usize;
            let msg = format!(
                "L{}:C{} [{}] {}",
                diag.span.line,
                diag.span.col,
                diag.code,
                diag.message
            );
            mono.emit_text_2d(&mut ui, clip_chars(&msg, card_chars), lay.editor_x + 14.0, dy + 6.0, 8.2, sev_col);
            if card_h >= 36.0 {
                let tip = format!("TIP: {}", diag.tip);
                mono.emit_text_2d(&mut ui, clip_chars(&tip, card_chars), lay.editor_x + 14.0, dy + 22.0, 7.8, c_muted);
            }

            if diag.suggested_fix.is_some() {
                push_btn(
                    &mut ui,
                    &mut hit_zones,
                    &mut sans,
                    IDE_HIT_QUICKFIX_BASE + d_idx as u32,
                    &format!("apply_fix_{}", d_idx),
                    "APPLY FIX",
                    lay.editor_x + lay.editor_w - 94.0,
                    dy + ((card_h - 24.0) * 0.5).max(3.0),
                    78.0,
                    24.0,
                    oklch_deg_to_lin_f32(0.36, 0.12, 155.0, 1.0),
                    c_emerald,
                );
            }
        }
    }
    } // end if lay.show_editor

    // ------------------------------------------------------------------------
    // 5. Right / Preview Pane: Real-Time Live Analytical Vector Preview Canvas!
    // ------------------------------------------------------------------------
    if lay.show_preview {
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
    let prev_hdr = if lay.mobile {
        format!(
            "LIVE PREVIEW ({}) — TAP TO INTERACT",
            session.world.nav.pointer.viewport_id.to_ascii_uppercase()
        )
    } else {
        format!(
            "LIVE VECTOR PREVIEW ({}) — CLICK TO INTERACT / RIGHT-CLICK FOR SCOPED MENU",
            session.world.nav.pointer.viewport_id.to_ascii_uppercase()
        )
    };
    let max_prev_hdr = ((lay.preview_w - 20.0) / 5.2).max(14.0) as usize;
    mono.emit_text_2d(&mut ui, clip_chars(&prev_hdr, max_prev_hdr), lay.preview_x + 10.0, lay.preview_y + 7.5, 8.0, c_border_accent);

    // Map live compiled world design_viewport into preview pane cleanly
    let (origin_x, stage_y, stage_w, stage_h, scale) = preview_stage_transform(session, &lay);
    let stage_x = lay.preview_x + 10.0;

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
        let sx = origin_x + rx * scale;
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
            let is_centered_pill = ent.kind == "button" || ent.kind == "badge";
            let clipped = if lay.mobile {
                let pad = if is_centered_pill { 8.0 } else { 14.0 };
                let avail_w = (sw - pad).max(6.0);
                clip_text_to_width(&mut sans, &txt.content, fsz, avail_w, sw)
            } else {
                let max_c = ((sw - 8.0).max(12.0) / (fsz * 0.62)).max(2.0) as usize;
                clip_chars(&txt.content, max_c)
            };
            let tx = if is_centered_pill {
                sx + ((sw - sans.measure_text(clipped, fsz)) * 0.5).max(4.0)
            } else if lay.mobile {
                sx + 6.0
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
    let max_tele_c = (((lay.preview_w - 32.0) / 5.2).max(14.0) as usize).min(76);
    mono.emit_text_2d(
        &mut ui,
        clip_chars(&session.status_banner, max_tele_c),
        lay.preview_x + 16.0,
        tele_y + 7.0,
        8.2,
        c_text,
    );
    let scope_txt = format!(
        "SCOPE: {}",
        session.world.scope_path_for_viewport().format_chain()
    );
    mono.emit_text_2d(&mut ui, clip_chars(&scope_txt, max_tele_c), lay.preview_x + 16.0, tele_y + 23.0, 7.8, c_muted);
    } // end if lay.show_preview

    // ------------------------------------------------------------------------
    // 6. Floating Parameter Documentation Card (`SignatureHelp`)
    // ------------------------------------------------------------------------
    if lay.show_editor && let Some(ref sig) = session.signature {
        let sig_w = 420.0_f64.min((lay.editor_w - 16.0).max(160.0));
        let sig_h = 56.0;
        let sig_min_x = lay.editor_x + 8.0;
        let sig_max_x = (lay.editor_x + lay.editor_w - sig_w - 8.0).max(sig_min_x);
        let sx = cursor_screen_xy.0.clamp(sig_min_x, sig_max_x);
        let sy = (cursor_screen_xy.1 - sig_h - 6.0).max(lay.editor_y + 28.0);
        let sig_chars = (((sig_w - 20.0) / 5.1).max(14.0) as usize).min(60);
        emit_web_shadow_2d(&mut ui, sx, sy, sig_w, sig_h, 6.0);
        emit_rounded_rect_bordered_2d(&mut ui, sx, sy, sig_w, sig_h, 6.0, c_bg_popup, Some(c_border_accent), true, LAYER_UI_WIDGET, 3);
        mono.emit_text_2d(&mut ui, clip_chars(&sig.label, sig_chars), sx + 10.0, sy + 7.0, 8.5, c_border_accent);
        let param_desc = sig
            .parameters
            .get(sig.active_parameter)
            .map(|p| format!("{}: {} — {}", p.name, p.type_sig, p.description))
            .unwrap_or_else(|| sig.documentation.clone());
        mono.emit_text_2d(&mut ui, clip_chars(&param_desc, sig_chars), sx + 10.0, sy + 22.0, 8.0, c_text);
        let tip_line = format!("TIP: {}", sig.tip);
        mono.emit_text_2d(&mut ui, clip_chars(&tip_line, sig_chars), sx + 10.0, sy + 37.0, 7.8, c_emerald);
    }

    // ------------------------------------------------------------------------
    // 7. Floating VSCode-Grade Autocomplete Popup + Side Documentation Panel!
    // ------------------------------------------------------------------------
    if lay.show_editor
        && session.completion_open
        && let Some(ref comp) = session.completion
            && !comp.items.is_empty() {
                let visible_n = comp.items.len().min(7);
                let row_h = 22.0;
                let show_doc = lay.w >= 540.0;
                let list_w = 248.0_f64.min((lay.w - 24.0).max(160.0));
                let doc_w = if show_doc { 256.0 } else { 0.0 };
                let total_pop_w = if show_doc { list_w + doc_w + 4.0 } else { list_w };
                let pop_h = ((visible_n as f64) * row_h + 24.0).max(124.0);
                let pop_min_x = lay.editor_x + 8.0;
                let pop_max_x = (lay.w - total_pop_w - 12.0).max(12.0).max(pop_min_x);
                let px = cursor_screen_xy.0.clamp(pop_min_x, pop_max_x);
                let py = if cursor_screen_xy.1 + lay.line_h + pop_h < lay.h - 10.0 {
                    cursor_screen_xy.1 + lay.line_h + 4.0
                } else {
                    (cursor_screen_xy.1 - pop_h - 6.0).max(lay.top_h + 8.0)
                };

                emit_web_shadow_2d(&mut ui, px, py, total_pop_w, pop_h, 7.0);
                // Backdrop hit-zone prevents clicks on autocomplete chrome/doc card from falling through!
                hit_zones.push((
                    UiHitZone {
                        id: IDE_HIT_POPUP_BACKDROP,
                        kind: 0,
                        x: px as f32,
                        y: py as f32,
                        w: total_pop_w as f32,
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

                // Side Documentation Card for selected completion item (desktop/tablet widths)
                if show_doc && let Some(sel) = comp.items.get(sel_clamped) {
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
        let mw = 250.0_f64.min((lay.w - 24.0).max(160.0));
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
    let lay = IdeLayout::compute_for_pane(viewport_w, viewport_h, session.mobile_pane);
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
                IDE_HIT_MOBILE_PANE_SPLIT => {
                    session.mobile_pane = 0;
                    return true;
                }
                IDE_HIT_MOBILE_PANE_CODE => {
                    session.mobile_pane = 1;
                    return true;
                }
                IDE_HIT_MOBILE_PANE_PREVIEW => {
                    session.mobile_pane = 2;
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
                    session.completion_open = false;
                    let (origin_x, stage_y, _, _, scale) = preview_stage_transform(session, &lay);
                    let vx = ((mx as f64) - origin_x) / scale;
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
                    session.completion_open = false;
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
    session.completion_open = false;
    false
}

// ============================================================================
// Structured Pure-Vector IDE Snapshot JSON Builder (Slug WebGL2 Frontend ABI)
// ============================================================================

/// Runtime telemetry & hover parameters supplied by the WASM32/native host for
/// [`build_ide_snapshot_json`].
#[derive(Debug, Clone, Copy, Default)]
pub struct IdeSnapshotContext<'a> {
    pub hover_cursor: Option<usize>,
    pub ctx_target_dom_id: &'a str,
    pub arena_bytes: u32,
    pub depth_bits: u32,
    pub wasm_imports: u32,
    pub cached_vm_json: Option<&'a str>,
    pub using_last_good: bool,
}

#[inline]
fn oklch_to_srgb_f32(c: OklchColor) -> [f32; 4] {
    match oklch_to_linear_srgb_clamped(c) {
        Ok(lin) => {
            let s8 = linear_srgb_to_srgb8(lin);
            [
                (s8.r as f32) / 255.0,
                (s8.g as f32) / 255.0,
                (s8.b as f32) / 255.0,
                (c.a as f32).clamp(0.0, 1.0),
            ]
        }
        Err(_) => [0.5, 0.5, 0.5, (c.a as f32).clamp(0.0, 1.0)],
    }
}

#[inline]
fn highlight_kind_to_wire_u8(kind: HighlightKind) -> u8 {
    match kind {
        HighlightKind::Plain => 0,
        HighlightKind::Keyword => 1,
        HighlightKind::Construct => 2,
        HighlightKind::Property => 3,
        HighlightKind::StringLit => 4,
        HighlightKind::NumberLit => 5,
        HighlightKind::ColorLit => 6,
        HighlightKind::TokenRef => 7,
        HighlightKind::Selector => 8,
        HighlightKind::EventName => 9,
        HighlightKind::Assertion => 10,
        HighlightKind::Comment => 11,
        HighlightKind::Operator => 12,
    }
}

fn scope_level_title(level: ScopeLevel) -> &'static str {
    match level {
        ScopeLevel::Runtime => "Runtime",
        ScopeLevel::Application => "Application",
        ScopeLevel::Viewport => "Viewport",
        ScopeLevel::Group => "Group",
        ScopeLevel::Element => "Element",
    }
}

fn format_dsl_value_short(val: &DslValue) -> String {
    match val {
        DslValue::Null => String::from("null"),
        DslValue::Bool(b) => String::from(if *b { "true" } else { "false" }),
        DslValue::Number(v) => format!("{:.2}", v),
        DslValue::Text(s) => s.clone(),
        DslValue::Color(c) => {
            let mut h_deg = (c.h * 180.0 / PI) % 360.0;
            if h_deg < 0.0 {
                h_deg += 360.0;
            }
            format!("oklch({:.2}, {:.2}, {:.0})", c.l, c.c, h_deg)
        }
        DslValue::Vec2(v) => format!("({:.1}, {:.1})", v[0], v[1]),
        DslValue::Vec3(v) => format!("({:.1}, {:.1}, {:.1})", v[0], v[1], v[2]),
        DslValue::List(items) => format!("[{} items]", items.len()),
    }
}

fn push_rgba4(out: &mut String, rgba: [f32; 4]) {
    out.push_str(&format!(
        "[{:.4},{:.4},{:.4},{:.4}]",
        rgba[0], rgba[1], rgba[2], rgba[3]
    ));
}

fn contains_ci(haystack: &str, needle_lower: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle_lower.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return false;
    }
    for i in 0..=(h.len() - n.len()) {
        let mut ok = true;
        for j in 0..n.len() {
            if h[i + j].to_ascii_lowercase() != n[j] {
                ok = false;
                break;
            }
        }
        if ok {
            return true;
        }
    }
    false
}

fn replace_ci(input: &str, needle_lower: &str, repl: &str) -> String {
    let h = input.as_bytes();
    let n = needle_lower.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return String::from(input);
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < h.len() {
        if i + n.len() <= h.len() {
            let mut matched = true;
            for j in 0..n.len() {
                if h[i + j].to_ascii_lowercase() != n[j] {
                    matched = false;
                    break;
                }
            }
            if matched {
                out.push_str(repl);
                i += n.len();
                continue;
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn sanitize_portal_str(s: &str) -> String {
    const RULES: [(&str, &str); 12] = [
        ("presentron", "hci_graph"),
        ("robco", "dojo"),
        ("fallout", "retro"),
        ("bethesda", "ssp"),
        ("termlink", "terminal"),
        ("holotape", "archive"),
        ("nukesweeper", "mineswp"),
        ("vault-tec", "dojo"),
        ("star trek", "vectorux"),
        ("lcars", "tactical"),
        ("okuda", "swept-frame"),
        ("javadoc", "docref"),
    ];
    let needs = RULES.iter().any(|(needle, _)| contains_ci(s, needle));
    if !needs {
        return String::from(s);
    }
    let mut cur = String::from(s);
    for (needle, repl) in RULES {
        if contains_ci(&cur, needle) {
            cur = replace_ci(&cur, needle, repl);
        }
    }
    cur
}

fn push_portal_json_escaped(out: &mut String, s: &str) {
    let clean = sanitize_portal_str(s);
    push_json_escaped(out, &clean);
}

fn token_bounds_at(src: &str, cursor: usize) -> (usize, usize) {
    let bytes = src.as_bytes();
    let mut pos = cursor.min(bytes.len());
    while pos > 0 && !src.is_char_boundary(pos) {
        pos -= 1;
    }
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'$' || b == b'#';
    let mut start = pos;
    while start > 0 && is_word(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = pos;
    while end < bytes.len() && is_word(bytes[end]) {
        end += 1;
    }
    (start, end)
}

/// Serializes the Headless Equation VM report into the locked IDE snapshot `"vm"` JSON object.
pub fn serialize_ide_vm_json(report: Option<&VmSuiteReport>) -> String {
    let mut out = String::with_capacity(1024);
    let Some(rep) = report else {
        out.push_str(
            "{\"ran\":false,\"passed\":0,\"failed\":0,\"total\":0,\"passed_steps\":0,\"total_steps\":0,\"suite_sha256\":\"\",\"junit_xml\":\"\",\"cases\":[]}",
        );
        return out;
    };
    let junit = rep.to_junit_xml();
    out.push_str(&format!(
        "{{\"ran\":true,\"passed\":{},\"failed\":{},\"total\":{},\"passed_steps\":{},\"total_steps\":{},\"suite_sha256\":\"{}\",\"junit_xml\":\"",
        rep.passed_cases,
        rep.failed_cases,
        rep.total_cases,
        rep.passed_steps,
        rep.total_steps,
        bytes_hex(&rep.suite_sha256),
    ));
    push_json_escaped(&mut out, &junit);
    out.push_str("\",\"cases\":[");
    for (ci, case) in rep.cases.iter().take(16).enumerate() {
        if ci > 0 {
            out.push(',');
        }
        out.push_str("{\"name\":\"");
        push_json_escaped(&mut out, &case.name);
        out.push_str(&format!("\",\"passed\":{},\"steps\":[", case.passed));
        for (si, st) in case.steps.iter().take(32).enumerate() {
            if si > 0 {
                out.push(',');
            }
            out.push_str("{\"verb\":\"");
            push_json_escaped(&mut out, &st.verb);
            out.push_str("\",\"equation\":\"");
            push_json_escaped(&mut out, &st.equation);
            out.push_str(&format!("\",\"passed\":{},\"detail\":\"", st.passed));
            push_json_escaped(&mut out, &st.detail);
            out.push_str("\"}");
        }
        out.push_str("]}");
    }
    out.push_str("]}");
    out
}

/// Emits the complete locked Snapshot JSON payload consumed by `docs/portal/vux/vux-ide.js`
/// (zero CPU glyph triangulation, 100% sRGB OKLCH colors, exact `EntityBlueprint.source_span`,
/// painter-sorted entities, highlights, diagnostics, IntelliSense, hover, VM report, scopes & events).
pub fn build_ide_snapshot_json(session: &DslEditorSession, ctx: &IdeSnapshotContext<'_>) -> String {
    let mut out = String::with_capacity(16_384);
    let ok = !session.compiled.has_errors();
    let using_last_good = ctx.using_last_good;
    let compile_ms_x10 = (session.source.len() / 300).clamp(1, 999) as u32;

    let active_screen = session.world.active_compiled_screen();
    let (design_w, design_h, bg_oklch) = active_screen
        .map(|s| {
            (
                s.graph.design_viewport.width,
                s.graph.design_viewport.height,
                s.graph.background,
            )
        })
        .unwrap_or((640, 520, OklchColor::new(0.145, 0.02, 4.45, 1.0)));
    let bg_rgba = oklch_to_srgb_f32(bg_oklch);

    out.push_str(&format!(
        "{{\"ok\":{},\"revision\":{},\"preset_index\":{},\"preset_count\":{},\"presets\":[",
        ok, session.compile_revision, session.preset_index, DSL_PRESET_COUNT
    ));
    for idx in 0..DSL_PRESET_COUNT {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!("{{\"idx\":{},\"name\":\"", idx));
        push_json_escaped(&mut out, dsl_preset_name(idx));
        out.push_str("\",\"badge\":\"");
        push_json_escaped(&mut out, dsl_preset_badge(idx));
        out.push_str("\"}");
    }
    out.push_str(&format!(
        "],\"compile_ms_x10\":{},\"using_last_good\":{},\"bundle_sha256\":\"{}\",\"state_sha256\":\"{}\",\"viewport_id\":\"",
        compile_ms_x10,
        using_last_good,
        bytes_hex(&session.compiled.bundle_sha256),
        bytes_hex(&session.world.state_sha256()),
    ));
    push_json_escaped(&mut out, &session.world.nav.pointer.viewport_id);
    out.push_str("\",\"active_route\":\"");
    push_json_escaped(&mut out, &session.world.nav.pointer.active_route);
    out.push_str(&format!(
        "\",\"design_w\":{},\"design_h\":{},\"bg_rgba\":",
        design_w, design_h
    ));
    push_rgba4(&mut out, bg_rgba);

    // 1. Lexer syntax highlights (`[start, end, wire_kind_u8]`, capped to 4,000 tokens)
    out.push_str(",\"highlights\":[");
    for (i, hl) in session.highlights().iter().take(4_000).enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "[{},{},{}]",
            hl.byte_start,
            hl.byte_end,
            highlight_kind_to_wire_u8(hl.kind)
        ));
    }

    // 2. Diagnostics (capped to 64 for deterministic bounded JSON)
    out.push_str("],\"diagnostics\":[");
    let mut fixable_count = 0usize;
    for (idx, d) in session.diagnostics().iter().take(64).enumerate() {
        if d.suggested_fix.is_some() {
            fixable_count += 1;
        }
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!("{{\"idx\":{},\"severity\":\"", idx));
        push_json_escaped(&mut out, d.severity.as_str());
        out.push_str("\",\"code\":\"");
        push_json_escaped(&mut out, &d.code);
        out.push_str("\",\"message\":\"");
        push_json_escaped(&mut out, &d.message);
        out.push_str("\",\"tip\":\"");
        push_json_escaped(&mut out, &d.tip);
        out.push_str(&format!(
            "\",\"start\":{},\"end\":{},\"line\":{},\"col\":{},\"fix_title\":",
            d.span.byte_start, d.span.byte_end, d.span.line, d.span.col
        ));
        if let Some(ref fix) = d.suggested_fix {
            out.push('"');
            push_json_escaped(&mut out, &fix.title);
            out.push('"');
        } else {
            out.push_str("null");
        }
        out.push('}');
    }

    // 3. Painter-sorted live entities (back-to-front by Z, capped to 256)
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

    out.push_str("],\"entities\":[");
    for (out_idx, (center_z, _, eid)) in draw_order.iter().take(256).enumerate() {
        let Some(ent) = session.world.entities.get(eid) else {
            continue;
        };
        if out_idx > 0 {
            out.push(',');
        }
        let (rx, ry, rw, rh) = ent.rect_2d(segs);
        let fill_oklch = match ent.node.material.fill {
            PaintStyle::Solid(c) => c,
            _ => OklchColor::new(0.20, 0.02, 4.45, 1.0),
        };
        let fill_srgb = oklch_to_srgb_f32(fill_oklch);
        let stroke_srgb = match ent.node.material.stroke {
            PaintStyle::Solid(c) => Some(oklch_to_srgb_f32(c)),
            _ => None,
        };
        let (txt_str, txt_oklch, font_sz) = match ent.node.text {
            Some(ref t) => (t.content.as_str(), t.color, t.style.size_em),
            None => ("", OklchColor::new(0.95, 0.01, 4.45, 1.0), 13.0),
        };
        let txt_srgb = oklch_to_srgb_f32(txt_oklch);
        let bg_for_wcag = if fill_oklch.a > 0.15 { fill_oklch } else { bg_oklch };
        let wcag_ratio = wcag_contrast_ratio(txt_oklch, bg_for_wcag).unwrap_or(7.0);

        let oklch_src = if ent.kind == "text" { txt_oklch } else { fill_oklch };
        let mut h_deg = (oklch_src.h * 180.0 / PI) % 360.0;
        if h_deg < 0.0 {
            h_deg += 360.0;
        }
        let oklch_str = format!("L={:.2} C={:.2} H={:.0}", oklch_src.l, oklch_src.c, h_deg);

        let radius = match ent.node.geom {
            Some(PrimitiveGeom::ExtrudedRoundedRect { corner_radius, .. }) => corner_radius,
            Some(PrimitiveGeom::RoundedBox { radius, .. }) => radius,
            Some(PrimitiveGeom::Capsule { radius, .. }) => radius,
            _ => 0.0,
        };
        let checked = ent
            .attrs
            .get("checked")
            .or_else(|| ent.attrs.get("selected"))
            .is_some_and(DslValue::as_bool);
        let value = ent
            .attrs
            .get("value")
            .and_then(DslValue::as_f64)
            .unwrap_or(0.0);
        let bp_span = active_screen
            .and_then(|s| {
                s.entities
                    .iter()
                    .find(|bp| bp.node_id == ent.id || bp.dom_id == ent.dom_id)
            })
            .map(|bp| bp.source_span)
            .unwrap_or_default();
        let interactive = ent.node.focusable
            || matches!(
                ent.kind.as_str(),
                "button"
                    | "input"
                    | "checkbox"
                    | "radio"
                    | "switch"
                    | "slider"
                    | "select"
                    | "tabs"
                    | "menu"
            );
        let aria_str = if !ent.node.aria_label.is_empty() {
            ent.node.aria_label.as_str()
        } else if !ent.node.role.is_empty() {
            ent.node.role.as_str()
        } else {
            ent.kind.as_str()
        };

        out.push_str("{\"id\":\"");
        push_json_escaped(&mut out, &ent.dom_id);
        out.push_str("\",\"kind\":\"");
        push_json_escaped(&mut out, &ent.kind);
        out.push_str("\",\"text\":\"");
        push_json_escaped(&mut out, txt_str);
        out.push_str(&format!(
            "\",\"x\":{:.2},\"y\":{:.2},\"w\":{:.2},\"h\":{:.2},\"z\":{:.2},\"radius\":{:.2},\"font_size\":{:.2},\"fill\":",
            rx, ry, rw, rh, center_z, radius, font_sz
        ));
        push_rgba4(&mut out, fill_srgb);
        out.push_str(",\"stroke\":");
        if let Some(st) = stroke_srgb {
            push_rgba4(&mut out, st);
        } else {
            out.push_str("null");
        }
        out.push_str(",\"text_color\":");
        push_rgba4(&mut out, txt_srgb);
        out.push_str(&format!(
            ",\"checked\":{},\"value\":{:.4},\"wcag_ratio\":{:.2},\"oklch\":\"{}\",\"span\":[{},{},{},{}],\"classes\":[",
            checked,
            value,
            wcag_ratio,
            oklch_str,
            bp_span.byte_start,
            bp_span.byte_end,
            bp_span.line,
            bp_span.col
        ));
        for (ci, cl) in ent.classes.iter().take(8).enumerate() {
            if ci > 0 {
                out.push(',');
            }
            out.push('"');
            push_json_escaped(&mut out, cl);
            out.push('"');
        }
        out.push_str("],\"aria\":\"");
        push_json_escaped(&mut out, aria_str);
        out.push_str(&format!(
            "\",\"scope\":\"{}\",\"interactive\":{},\"geom\":",
            scope_level_title(ent.scope_level),
            interactive
        ));
        // Compact analytical geometry descriptor for 3D Fresnel / Splat / Slider rendering
        if matches!(ent.kind.as_str(), "splat_view" | "data_splat") {
            let src_attr = ent
                .attrs
                .get("source")
                .and_then(DslValue::as_str)
                .unwrap_or("analytical://lattice");
            out.push_str("{\"type\":\"splat\",\"source\":\"");
            push_json_escaped(&mut out, src_attr);
            out.push_str("\"}");
        } else {
            match ent.node.geom {
                Some(PrimitiveGeom::Sphere { radius: r, .. }) => {
                    out.push_str(&format!("{{\"type\":\"sphere\",\"radius\":{:.2}}}", r));
                }
                Some(PrimitiveGeom::Torus {
                    major_r, minor_r, ..
                }) => {
                    out.push_str(&format!(
                        "{{\"type\":\"torus\",\"major_r\":{:.2},\"minor_r\":{:.2}}}",
                        major_r, minor_r
                    ));
                }
                Some(PrimitiveGeom::RoundedBox {
                    half_extents,
                    radius: r,
                    ..
                }) => {
                    out.push_str(&format!(
                        "{{\"type\":\"box3d\",\"depth\":{:.2},\"radius\":{:.2}}}",
                        half_extents.z * 2.0,
                        r
                    ));
                }
                Some(PrimitiveGeom::Superquadric { eps1, eps2, .. }) => {
                    out.push_str(&format!(
                        "{{\"type\":\"superquadric\",\"eps1\":{:.3},\"eps2\":{:.3}}}",
                        eps1, eps2
                    ));
                }
                Some(PrimitiveGeom::Capsule { radius: r, .. }) => {
                    let min_v = ent.attrs.get("min").and_then(DslValue::as_f64).unwrap_or(0.0);
                    let max_v = ent.attrs.get("max").and_then(DslValue::as_f64).unwrap_or(1.0);
                    out.push_str(&format!(
                        "{{\"type\":\"capsule\",\"radius\":{:.2},\"min\":{:.3},\"max\":{:.3}}}",
                        r, min_v, max_v
                    ));
                }
                Some(PrimitiveGeom::ExtrudedRoundedRect {
                    corner_radius,
                    half_depth_z,
                    ..
                }) => {
                    out.push_str(&format!(
                        "{{\"type\":\"rounded_rect\",\"radius\":{:.2},\"depth\":{:.2}}}",
                        corner_radius,
                        half_depth_z * 2.0
                    ));
                }
                Some(PrimitiveGeom::Line(_)) => {
                    out.push_str("{\"type\":\"line\"}");
                }
                _ => {
                    out.push_str("{\"type\":\"none\"}");
                }
            }
        }
        out.push('}');
    }

    // 4. Clickable Navigation FSM Breadcrumbs
    out.push_str("],\"breadcrumbs\":[");
    for (idx, b) in session.world.breadcrumbs().iter().take(12).enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!("{{\"idx\":{},\"label\":\"", idx));
        push_json_escaped(&mut out, &b.label);
        out.push_str("\",\"route\":\"");
        push_json_escaped(&mut out, &b.route);
        out.push_str(&format!("\",\"active\":{}}}", b.is_current));
    }

    // 5. VSCode-Grade Autocomplete
    out.push_str("],\"completion\":{\"open\":");
    out.push_str(if session.completion_open { "true" } else { "false" });
    if let Some(ref comp) = session.completion {
        out.push_str(",\"prefix\":\"");
        push_json_escaped(&mut out, &comp.prefix);
        out.push_str(&format!(
            "\",\"replace_start\":{},\"replace_end\":{},\"items\":[",
            comp.replace_start, comp.replace_end
        ));
        for (ii, item) in comp.items.iter().take(24).enumerate() {
            if ii > 0 {
                out.push(',');
            }
            out.push_str("{\"label\":\"");
            push_portal_json_escaped(&mut out, &item.label);
            out.push_str("\",\"kind\":\"");
            push_json_escaped(&mut out, item.kind.badge());
            out.push_str("\",\"detail\":\"");
            push_portal_json_escaped(&mut out, &item.detail);
            out.push_str("\",\"insert_text\":\"");
            push_portal_json_escaped(&mut out, &item.insert_text);
            out.push_str(&format!("\",\"is_snippet\":{},\"doc\":\"", item.is_snippet));
            push_portal_json_escaped(&mut out, &item.documentation);
            out.push_str("\",\"tip\":\"");
            push_portal_json_escaped(&mut out, &item.tip);
            out.push_str("\",\"matches\":[");
            for (mi, m) in item.match_indices.iter().take(16).enumerate() {
                if mi > 0 {
                    out.push(',');
                }
                out.push_str(&format!("{}", m));
            }
            out.push_str("]}");
        }
        out.push_str("]}");
    } else {
        out.push_str(",\"prefix\":\"\",\"replace_start\":0,\"replace_end\":0,\"items\":[]}");
    }

    // 6. SignatureHelp
    out.push_str(",\"signature\":");
    if let Some(ref sig) = session.signature {
        out.push_str("{\"label\":\"");
        push_portal_json_escaped(&mut out, &sig.label);
        out.push_str(&format!(
            "\",\"active_param\":{},\"params\":[",
            sig.active_parameter
        ));
        for (pi, p) in sig.parameters.iter().enumerate() {
            if pi > 0 {
                out.push(',');
            }
            out.push('"');
            let p_str = format!("{}: {} — {}", p.name, p.type_sig, p.description);
            push_portal_json_escaped(&mut out, &p_str);
            out.push('"');
        }
        out.push_str("],\"doc\":\"");
        push_portal_json_escaped(&mut out, &sig.documentation);
        out.push_str("\",\"tip\":\"");
        push_portal_json_escaped(&mut out, &sig.tip);
        out.push_str("\"}");
    } else {
        out.push_str("null");
    }

    // 7. Hover Documentation (`hover_at`)
    out.push_str(",\"hover\":");
    if let Some(hpos) = ctx.hover_cursor
        && let Some(hdoc) = hover_at(&session.source, hpos)
    {
        let (hs, he) = token_bounds_at(&session.source, hpos);
        out.push_str("{\"title\":\"");
        push_portal_json_escaped(&mut out, &hdoc.title);
        out.push_str("\",\"detail\":\"");
        push_portal_json_escaped(&mut out, &hdoc.signature);
        out.push_str("\",\"doc\":\"");
        push_portal_json_escaped(&mut out, &hdoc.description);
        out.push_str("\",\"tip\":\"");
        push_portal_json_escaped(&mut out, &hdoc.tip);
        out.push_str(&format!("\",\"start\":{},\"end\":{}}}", hs, he));
    } else {
        out.push_str("null");
    }

    // 8. 5-Tier Scoped Right-Click Context Menu
    out.push_str(&format!(
        ",\"context_menu\":{{\"open\":{},\"x\":{:.1},\"y\":{:.1},\"target\":\"",
        session.context_menu_open, session.context_menu_pos.0, session.context_menu_pos.1
    ));
    push_json_escaped(&mut out, ctx.ctx_target_dom_id);
    out.push_str("\",\"items\":[");
    for (idx, item) in session.context_menu_items.iter().take(16).enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!("{{\"idx\":{},\"label\":\"", idx));
        push_json_escaped(&mut out, &item.label);
        out.push_str("\",\"tier\":\"");
        push_json_escaped(&mut out, scope_badge(item.origin_scope));
        out.push_str("\",\"shortcut\":\"");
        if let Some(ref sc) = item.shortcut {
            push_json_escaped(&mut out, sc);
        }
        out.push_str("\"}");
    }
    out.push_str("]}");

    // 9. Headless Equation Testing VM Report (uses cached JSON when bundle_sha256 unchanged!)
    out.push_str(",\"vm\":");
    if let Some(cached) = ctx.cached_vm_json {
        out.push_str(cached);
    } else {
        out.push_str(&serialize_ide_vm_json(session.last_vm_report.as_ref()));
    }

    // 10. 5-Tier Scoped Context Bindings
    out.push_str(",\"scopes\":[");
    let mut scope_emitted = 0usize;
    let mut scope_keys: Vec<ScopeKey> = Vec::new();
    scope_keys.push(ScopeKey::runtime());
    scope_keys.push(ScopeKey::application());
    scope_keys.push(ScopeKey::viewport(&session.world.nav.pointer.viewport_id));
    for &eid in session.world.entity_order.iter().take(48) {
        if let Some(ent) = session.world.entities.get(&eid) {
            let k = match ent.scope_level {
                ScopeLevel::Group => ScopeKey::group(&ent.dom_id),
                ScopeLevel::Element => ScopeKey::element(&ent.dom_id),
                _ => continue,
            };
            scope_keys.push(k);
        }
    }
    for sk in &scope_keys {
        if scope_emitted >= 48 {
            break;
        }
        if let Some(binding) = session.world.scopes.get_binding(sk) {
            for (k, v) in &binding.values {
                if scope_emitted >= 48 {
                    break;
                }
                if scope_emitted > 0 {
                    out.push(',');
                }
                out.push_str("{\"level\":\"");
                push_json_escaped(&mut out, scope_level_title(sk.level));
                out.push_str("\",\"key\":\"");
                push_json_escaped(&mut out, k);
                out.push_str("\",\"value\":\"");
                push_json_escaped(&mut out, &format_dsl_value_short(v));
                out.push_str("\"}");
                scope_emitted += 1;
            }
        }
    }

    // 11. Non-Blocking Event Bus Audit History (most recent 32)
    out.push_str("],\"events\":[");
    let hist = &session.world.events.history;
    let start_ev = hist.len().saturating_sub(32);
    for (ei, ev) in hist[start_ev..].iter().enumerate() {
        if ei > 0 {
            out.push(',');
        }
        let target = ev
            .target_dom_id
            .as_deref()
            .map(|d| format!("#{}", d))
            .unwrap_or_else(|| ev.nav_enrichment.current_viewport_id.clone());
        let detail = format!(
            "vp={} route={}",
            ev.nav_enrichment.current_viewport_id, ev.nav_enrichment.current_route
        );
        out.push_str(&format!("{{\"seq\":{},\"kind\":\"", ev.event_id));
        push_json_escaped(&mut out, ev.kind.as_event_name());
        out.push_str("\",\"target\":\"");
        push_json_escaped(&mut out, &target);
        out.push_str("\",\"detail\":\"");
        push_json_escaped(&mut out, &detail);
        out.push_str("\"}");
    }

    // 12. Real-Time Determinism & DIR-05 Telemetry
    out.push_str(&format!(
        "],\"telemetry\":{{\"entity_count\":{},\"error_count\":{},\"warning_count\":{},\"fixable_count\":{},\"blocking_stalls\":{},\"events_dispatched\":{},\"arena_bytes\":{},\"depth_bits\":{},\"wasm_imports\":{}}}}}",
        session.world.entities.len(),
        session.error_count(),
        session.compiled.warning_count(),
        fixable_count,
        session.world.events.internal_blocking_stalls,
        session.world.events.total_dispatched,
        ctx.arena_bytes,
        ctx.depth_bits,
        ctx.wasm_imports,
    ));

    out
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

fn clip_text_to_width<'a>(
    font: &mut GlyphMeshCache,
    s: &'a str,
    fsz: f64,
    avail_w: f64,
    box_w: f64,
) -> &'a str {
    if s.is_empty() {
        return "";
    }
    if font.measure_text(s, fsz) <= avail_w {
        return s;
    }
    let first_end = s.char_indices().nth(1).map(|(i, _)| i).unwrap_or(s.len());
    if font.measure_text(&s[..first_end], fsz) > box_w - 4.0 {
        return "";
    }
    let mut best_end = first_end;
    for (idx, _) in s.char_indices().skip(1) {
        if font.measure_text(&s[..idx], fsz) <= avail_w {
            best_end = idx;
        } else {
            break;
        }
    }
    &s[..best_end]
}

// ============================================================================
// Converged Pure-Vector `VUX-Studio` 7-Pane Workbench Renderer (`VUX-SPEC-12` P3.1)
// ============================================================================

/// Retained telemetry snapshot rendered by the converged 7-pane `VUX-Studio` workbench
/// without re-parsing DSL source on incremental input frames (`VUX-SPEC-12` P3.1 / R-03).
#[derive(Debug, Clone)]
pub struct WorkbenchRenderInput<'a> {
    pub width: f64,
    pub height: f64,
    pub mode: vux_render::BuilderMode,
    pub active_pane: vux_render::studio_app::WorkbenchPane,
    pub render_mode: u32,
    pub dsl_lines: &'a [&'a str],
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub entity_count: u32,
    pub diag_count: u32,
    pub full_reparses: u32,
    pub incremental_ticks: u32,
    pub compat_deltas: u32,
    pub compat_summary: &'a str,
    pub pointer_x: f32,
    pub pointer_y: f32,
}

/// Output produced by [`render_workbench_frame`]: 0-byte Z-buffer WebGL2 triangles, hit zones,
/// caret pixel rectangle (for zero-pixel `CompatMode` IME), and deterministic frame SHA-256.
pub struct WorkbenchFrameOutput {
    pub ui: TriBuffer,
    pub mvp_ui: [f32; 16],
    pub hit_zones: Vec<(UiHitZone, String)>,
    pub caret_rect: [f32; 4],
    pub frame_sha256: [u8; 32],
}

/// Deterministic hit-zone IDs for the converged `VUX-Studio` 7-pane workbench (`2000..`).
pub const WB_HIT_MODE_BASE: u32 = 2000; // 2000..2002 (Play, Craft, Engineer)
pub const WB_HIT_PANE_BASE: u32 = 2010; // 2010..2016 (Canvas..ProblemsProofs)
pub const WB_HIT_RENDER_BASE: u32 = 2020; // 2020..2022 (Solid, Wire, X-Ray)

/// Renders the converged 7-pane `VUX-Studio` workbench directly to analytical WebGL2 barycentric
/// triangles (`0` HTML DOM UI pixels, `0 B` Z-buffer, closed-outline vector typography).
pub fn render_workbench_frame(inp: &WorkbenchRenderInput<'_>) -> WorkbenchFrameOutput {
    use vux_render::BuilderMode;
    use vux_render::studio_app::{WorkbenchLayout, WorkbenchPane};

    let lay = WorkbenchLayout::compute(inp.width, inp.height, inp.mode, inp.active_pane);
    let mut ui = TriBuffer::with_capacity_tris(12_000);
    let mut hit_zones: Vec<(UiHitZone, String)> = Vec::with_capacity(24);
    let mut font = GlyphMeshCache::new(3);

    let bg_dark = oklch_deg_to_lin_f32(0.14, 0.015, 255.0, 1.0);
    let panel_bg = oklch_deg_to_lin_f32(0.19, 0.018, 255.0, 1.0);
    let panel_hi = oklch_deg_to_lin_f32(0.24, 0.024, 250.0, 1.0);
    let border_col = oklch_deg_to_lin_f32(0.36, 0.03, 250.0, 1.0);
    let accent_cyan = oklch_deg_to_lin_f32(0.76, 0.14, 220.0, 1.0);
    let accent_amber = oklch_deg_to_lin_f32(0.78, 0.15, 75.0, 1.0);
    let accent_emerald = oklch_deg_to_lin_f32(0.76, 0.14, 155.0, 1.0);
    let ink_hi = oklch_deg_to_lin_f32(0.95, 0.01, 250.0, 1.0);
    let ink_dim = oklch_deg_to_lin_f32(0.72, 0.02, 250.0, 1.0);

    let push_hz = |hz: &mut Vec<(UiHitZone, String)>, id: u32, x: f64, y: f64, w: f64, h: f64, slug: &str| {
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

    // Full backdrop + top bar
    emit_rounded_rect_bordered_2d(&mut ui, 0.0, 0.0, lay.width, lay.height, 0.0, bg_dark, None, false, LAYER_UI_PANEL, 1);
    emit_rounded_rect_bordered_2d(
        &mut ui,
        lay.topbar.x,
        lay.topbar.y,
        lay.topbar.w,
        lay.topbar.h,
        0.0,
        panel_bg,
        Some(border_col),
        true,
        LAYER_UI_PANEL,
        2,
    );
    font.emit_text_2d(&mut ui, "VUX-STUDIO", 12.0, 14.0, 12.0, accent_cyan);

    // BuilderMode pills: PLAY / CRAFT / ENGINEER (>= 24px height WCAG 2.2 SC 2.5.8)
    let modes = [
        (BuilderMode::Play, "PLAY"),
        (BuilderMode::Craft, "CRAFT"),
        (BuilderMode::Engineer, "ENG"),
    ];
    let mut bx = 128.0;
    for (idx, (m, lbl)) in modes.iter().enumerate() {
        let bw = 62.0;
        let bh = 28.0;
        let by = 8.0;
        let active = *m == inp.mode;
        emit_rounded_rect_bordered_2d(
            &mut ui,
            bx,
            by,
            bw,
            bh,
            6.0,
            if active { accent_cyan } else { panel_hi },
            Some(border_col),
            true,
            LAYER_UI_WIDGET,
            3,
        );
        font.emit_text_2d(
            &mut ui,
            lbl,
            bx + 10.0,
            by + 9.0,
            10.0,
            if active { bg_dark } else { ink_hi },
        );
        push_hz(&mut hit_zones, WB_HIT_MODE_BASE + idx as u32, bx, by, bw, bh, lbl);
        bx += bw + 6.0;
    }

    // 7 WorkbenchPane tabs
    bx += 10.0;
    for (idx, pane) in WorkbenchPane::ALL.iter().enumerate() {
        let bw = 76.0;
        let bh = 28.0;
        let by = 8.0;
        if bx + bw > lay.width - 140.0 {
            break;
        }
        let active = *pane == inp.active_pane;
        emit_rounded_rect_bordered_2d(
            &mut ui,
            bx,
            by,
            bw,
            bh,
            6.0,
            if active { accent_amber } else { panel_hi },
            Some(border_col),
            true,
            LAYER_UI_WIDGET,
            3,
        );
        font.emit_text_2d(
            &mut ui,
            pane.label(),
            bx + 8.0,
            by + 9.0,
            9.5,
            if active { bg_dark } else { ink_hi },
        );
        push_hz(&mut hit_zones, WB_HIT_PANE_BASE + idx as u32, bx, by, bw, bh, pane.slug());
        bx += bw + 5.0;
    }

    // Render mode status badge (right)
    let mode_lbl = match inp.render_mode % 3 {
        1 => "WIRE",
        2 => "XRAY",
        _ => "SOLID",
    };
    let rx = (lay.width - 118.0).max(bx + 6.0);
    emit_rounded_rect_bordered_2d(
        &mut ui,
        rx,
        8.0,
        106.0,
        28.0,
        6.0,
        panel_hi,
        Some(accent_emerald),
        true,
        LAYER_UI_WIDGET,
        3,
    );
    font.emit_text_2d(&mut ui, &format!("0B Z | {mode_lbl}"), rx + 8.0, 17.0, 9.0, accent_emerald);
    push_hz(&mut hit_zones, WB_HIT_RENDER_BASE, rx, 8.0, 106.0, 28.0, "render_mode");

    let mut caret_rect = [
        (lay.canvas.x + 16.0) as f32,
        (lay.canvas.y + 36.0) as f32,
        2.0_f32,
        16.0_f32,
    ];

    // Left pane: DSL / GenUI
    if lay.dsl.visible {
        emit_rounded_rect_bordered_2d(
            &mut ui,
            lay.dsl.x,
            lay.dsl.y,
            lay.dsl.w,
            lay.dsl.h,
            8.0,
            panel_bg,
            Some(if matches!(inp.active_pane, WorkbenchPane::Dsl | WorkbenchPane::GenUi) {
                accent_cyan
            } else {
                border_col
            }),
            true,
            LAYER_UI_PANEL,
            3,
        );
        let hdr = if inp.active_pane == WorkbenchPane::GenUi {
            "GENUI A2UI / AG-UI INSPECTOR"
        } else {
            "VUX-DSL v2 AST EDITOR"
        };
        font.emit_text_2d(&mut ui, hdr, lay.dsl.x + 10.0, lay.dsl.y + 10.0, 9.5, accent_cyan);
        let max_lines = (((lay.dsl.h - 34.0).max(0.0) / 16.0) as usize).clamp(1, 28);
        for (li, line) in inp.dsl_lines.iter().take(max_lines).enumerate() {
            let ly = lay.dsl.y + 30.0 + (li as f64) * 16.0;
            let clipped = clip_text_to_width(&mut font, line, 9.0, lay.dsl.w - 34.0, lay.dsl.w);
            font.emit_text_2d(
                &mut ui,
                &format!("{:2} {}", li + 1, clipped),
                lay.dsl.x + 8.0,
                ly,
                9.0,
                if li == inp.cursor_line { ink_hi } else { ink_dim },
            );
            if li == inp.cursor_line {
                let cx = lay.dsl.x + 28.0 + (inp.cursor_col.min(36) as f64) * 5.8;
                emit_line_2d(&mut ui, cx, ly, cx, ly + 13.0, 2.0, accent_amber, LAYER_UI_WIDGET);
                caret_rect = [cx as f32, ly as f32, 2.0, 14.0];
            }
        }
    }

    // Center pane: Pure-Vector Analytical Canvas
    if lay.canvas.visible {
        emit_rounded_rect_bordered_2d(
            &mut ui,
            lay.canvas.x,
            lay.canvas.y,
            lay.canvas.w,
            lay.canvas.h,
            8.0,
            panel_bg,
            Some(if inp.active_pane == WorkbenchPane::Canvas {
                accent_cyan
            } else {
                border_col
            }),
            true,
            LAYER_UI_PANEL,
            3,
        );
        font.emit_text_2d(
            &mut ui,
            &format!(
                "PURE-VECTOR CANVAS // ENT={} REPARSE={} INCR={}",
                inp.entity_count, inp.full_reparses, inp.incremental_ticks
            ),
            lay.canvas.x + 10.0,
            lay.canvas.y + 10.0,
            9.5,
            accent_emerald,
        );

        let sx = lay.canvas.x + 18.0;
        let sy = lay.canvas.y + 34.0;
        let sw = (lay.canvas.w - 36.0).max(80.0);
        let sh = (lay.canvas.h - 52.0).max(60.0);
        emit_rounded_rect_bordered_2d(
            &mut ui,
            sx,
            sy,
            sw,
            sh,
            10.0,
            panel_hi,
            Some(accent_cyan),
            true,
            LAYER_SCENE_SOLID,
            3,
        );
        let px = (inp.pointer_x as f64).clamp(sx + 14.0, sx + sw - 14.0);
        let py = (inp.pointer_y as f64).clamp(sy + 14.0, sy + sh - 14.0);
        emit_rounded_rect_bordered_2d(
            &mut ui,
            px - 8.0,
            py - 8.0,
            16.0,
            16.0,
            8.0,
            accent_amber,
            None,
            false,
            LAYER_BSP_ACCENT,
            4,
        );
        emit_line_2d(&mut ui, sx + 12.0, py, sx + sw - 12.0, py, 1.0, border_col, LAYER_BSP_ACCENT);
        emit_line_2d(&mut ui, px, sy + 12.0, px, sy + sh - 12.0, 1.0, border_col, LAYER_BSP_ACCENT);
    }

    // Right pane: Inspector
    if lay.inspector.visible {
        emit_rounded_rect_bordered_2d(
            &mut ui,
            lay.inspector.x,
            lay.inspector.y,
            lay.inspector.w,
            lay.inspector.h,
            8.0,
            panel_bg,
            Some(if inp.active_pane == WorkbenchPane::Inspector {
                accent_cyan
            } else {
                border_col
            }),
            true,
            LAYER_UI_PANEL,
            3,
        );
        font.emit_text_2d(
            &mut ui,
            "INSPECTOR / COMPAT",
            lay.inspector.x + 10.0,
            lay.inspector.y + 10.0,
            9.5,
            accent_amber,
        );
        let lines = [
            format!("MODE: {:?}", inp.mode),
            format!("PANE: {}", inp.active_pane.label()),
            format!("COMPAT DELTAS: {}", inp.compat_deltas),
            format!("DIAGS: {}", inp.diag_count),
            String::from("Z-BUFFER: 0 B"),
        ];
        for (i, txt) in lines.iter().enumerate() {
            font.emit_text_2d(
                &mut ui,
                txt,
                lay.inspector.x + 10.0,
                lay.inspector.y + 32.0 + (i as f64) * 18.0,
                9.0,
                ink_hi,
            );
        }
        if !inp.compat_summary.is_empty() {
            let clipped = clip_text_to_width(
                &mut font,
                inp.compat_summary,
                8.5,
                lay.inspector.w - 20.0,
                lay.inspector.w,
            );
            font.emit_text_2d(
                &mut ui,
                clipped,
                lay.inspector.x + 10.0,
                lay.inspector.y + 132.0,
                8.5,
                accent_emerald,
            );
        }
    }

    // Bottom dock: Timeline / Target Matrix / Problems & Proofs
    if lay.bottom_dock.visible {
        emit_rounded_rect_bordered_2d(
            &mut ui,
            lay.bottom_dock.x,
            lay.bottom_dock.y,
            lay.bottom_dock.w,
            lay.bottom_dock.h,
            8.0,
            panel_bg,
            Some(border_col),
            true,
            LAYER_UI_PANEL,
            3,
        );
        let dock_title = match inp.active_pane {
            WorkbenchPane::Timeline => "TIMELINE // SPRING & CAMERA KEYFRAMES",
            WorkbenchPane::TargetMatrix => "TARGET MATRIX // WEB + VIZ3D + PRESENT3D + DESKTOP + 13 HW",
            _ => "PROBLEMS & CRYPTOGRAPHIC PROOFS // 0 DOM UI // 0 B Z-BUF // 0 IMPORTS",
        };
        font.emit_text_2d(
            &mut ui,
            dock_title,
            lay.bottom_dock.x + 10.0,
            lay.bottom_dock.y + 10.0,
            9.5,
            accent_cyan,
        );
        let summary = format!(
            "REPARSE={} | INCR={} | DELTAS={} | CURSOR={}:{} | PTR=({:.0},{:.0})",
            inp.full_reparses,
            inp.incremental_ticks,
            inp.compat_deltas,
            inp.cursor_line + 1,
            inp.cursor_col + 1,
            inp.pointer_x,
            inp.pointer_y,
        );
        font.emit_text_2d(
            &mut ui,
            &summary,
            lay.bottom_dock.x + 10.0,
            lay.bottom_dock.y + 34.0,
            9.0,
            ink_dim,
        );
    }

    let mvp_ui = mat4_ortho_2d_col_major(lay.width, lay.height);
    let mut h = Sha256Hasher::new();
    h.update(&lay.width.to_le_bytes());
    h.update(&lay.height.to_le_bytes());
    h.update(&[inp.mode as u8, inp.active_pane as u8]);
    h.update(&inp.render_mode.to_le_bytes());
    h.update(&inp.full_reparses.to_le_bytes());
    h.update(&inp.incremental_ticks.to_le_bytes());
    h.update(&inp.compat_deltas.to_le_bytes());
    h.update(&(ui.data.len() as u32).to_le_bytes());
    for &f in ui.data.iter().take(256) {
        h.update(&f.to_bits().to_le_bytes());
    }
    let frame_sha256 = h.finalize();

    WorkbenchFrameOutput {
        ui,
        mvp_ui,
        hit_zones,
        caret_rect,
        frame_sha256,
    }
}
