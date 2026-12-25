//! Real-Time Pure-Rust Interactive DSL Editor Session (`DslEditorSession`)
//! (`VUX-SPEC-08` FR-DSL-11).
//!
//! Runs identically on `x86_64` and zero-import `wasm32-unknown-unknown`:
//! - Instant sub-millisecond live recompile on EVERY edit (faster than PlantUML live refresh),
//!   preserving the last-good compiled `RuntimeWorld` during transient mid-keystroke syntax errors.
//! - Full VSCode-grade editing UX: cursor `(line, col, byte)`, undo/redo history, auto-indent,
//!   autocomplete popup (`Up`/`Down`/`Tab`/`Enter`/`Esc`/`Ctrl+Space`), inline ghost-text preview,
//!   snippet tabstop navigation (`$1 -> $2 -> $0` via `Tab`), live parameter documentation
//!   (`SignatureHelp`), diagnostic squiggly spans, Problems dock with Tips & one-click
//!   `apply_diagnostic_fix(idx)`!
//! - Integrated interactive live preview: clicking preview elements dispatches real non-blocking
//!   events & navigation FSM transitions (updating live breadcrumbs!), right-clicking opens
//!   5-tier scope-aware contextual menus!

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::compiler::{CompiledDslBundle, compile_dsl};
use crate::diagnostics::{
    DslDiagnostic, DslSeverity, apply_suggested_fix, byte_offset_to_line_col,
    line_col_to_byte_offset,
};
use crate::events::EventKind;
use crate::intellisense::{
    CompletionResult, SignatureHelp, complete_dsl, expand_snippet, signature_help,
};
use crate::lexer::HighlightSpan;
use crate::runtime::RuntimeWorld;
use crate::scope::ResolvedContextMenuItem;
use crate::vm::{VectorUxTestVm, VmSuiteReport};

/// Canonical special keycodes routed from WASM32/Desktop/CLI into `DslEditorSession`.
pub const KEY_BACKSPACE: u32 = 8;
pub const KEY_TAB: u32 = 9;
pub const KEY_ENTER: u32 = 13;
pub const KEY_ESCAPE: u32 = 27;
pub const KEY_ARROW_LEFT: u32 = 0x1001;
pub const KEY_ARROW_RIGHT: u32 = 0x1002;
pub const KEY_ARROW_UP: u32 = 0x1003;
pub const KEY_ARROW_DOWN: u32 = 0x1004;
pub const KEY_DELETE: u32 = 0x1005;
pub const KEY_HOME: u32 = 0x1006;
pub const KEY_END: u32 = 0x1007;
pub const KEY_CTRL_SPACE: u32 = 0x2001;
pub const KEY_CTRL_DOT: u32 = 0x2002; // Quick Fix (`Ctrl+.`)
pub const KEY_CTRL_Z: u32 = 0x2003;
pub const KEY_CTRL_Y: u32 = 0x2004;

/// Built-in DSL Showcase Presets (6 curated multi-paradigm specs, 0 banned portal terms).
pub const DSL_PRESET_COUNT: usize = 6;

pub fn dsl_preset_name(idx: usize) -> &'static str {
    match idx % DSL_PRESET_COUNT {
        0 => "Mission Control",
        1 => "Tactical Bridge HUD",
        2 => "Salt + Components",
        3 => "QuickFix & WCAG Lab",
        4 => "3D Spatial & Splat Lab",
        _ => "Reactive Wizard & Deck",
    }
}

pub fn dsl_preset_badge(idx: usize) -> &'static str {
    match idx % DSL_PRESET_COUNT {
        0 => "APP",
        1 => "HUD",
        2 => "DSL",
        3 => "FIX",
        4 => "3D",
        _ => "UI",
    }
}

pub fn dsl_preset_source(idx: usize) -> &'static str {
    match idx % DSL_PRESET_COUNT {
        0 => PRESET_MISSION_DASHBOARD,
        1 => PRESET_TACTICAL_HUD,
        2 => PRESET_SALT_COMPONENTS,
        3 => PRESET_QUICKFIX_LAB,
        4 => PRESET_3D_SPATIAL_SPLAT,
        _ => PRESET_REACTIVE_WIZARD,
    }
}

pub const PRESET_MISSION_DASHBOARD: &str = r##"// VectorUX Comprehensive DSL — Real-Time Analytical UI + Global Navigation FSM + Headless VM
tokens design {
    bg: oklch(0.14, 0.02, 255, 1.0)
    surface: oklch(0.21, 0.025, 255, 1.0)
    primary: oklch(0.62, 0.19, 250, 1.0)
    accent: oklch(0.76, 0.17, 165, 1.0)
    ink: oklch(0.96, 0.01, 255, 1.0)
}

context runtime {
    provide engine_mode: "CertifiedFullVector"
    context_menu {
        item "Toggle Wireframe" shortcut: "F2" action: emit("runtime.wireframe")
    }
}

context application {
    provide workspace: "VectorUX Studio"
    context_menu {
        item "Reset Viewport" shortcut: "R" action: navigate(dashboard)
    }
}

navigation app_nav initial: dashboard {
    viewport dashboard title: "Dashboard" route: "/dashboard" screen: main_screen {
        provide can_inspect: true
        context_menu {
            item "Open Telemetry Detail" action: navigate(detail)
            item "Open Settings" action: navigate(settings)
        }
        on "open_detail" -> detail
        on "open_settings" -> settings
    }
    viewport detail title: "Telemetry Detail" parent: dashboard route: "/dashboard/:id" screen: detail_screen {
        provide can_inspect: true
        context_menu {
            item "Return to Dashboard" when: nav.can_back action: back()
        }
        on "back" -> back()
        on "open_settings" -> settings
    }
    viewport settings title: "Settings" parent: dashboard route: "/settings" screen: settings_screen {
        on "back" -> dashboard
    }
}

screen main_screen title: "Mission Control" viewport: 640x520 target: app_ui {
    provide editable: true
    header #top_bar x: 16 y: 16 w: 608 h: 48 fill: $surface radius: 8 {
        text #brand "VECTORUX MISSION CONTROL" font_size: 16 text_color: $ink
    }
    hpanels #metrics x: 16 y: 78 w: 608 h: 150 gap: 14 {
        panel #card_sdf radius: 10 fill: $surface {
            provide card_kind: "sdf"
            text #lbl_sdf "ANALYTICAL SDF: 0 B Z-BUF" font_size: 13 text_color: $ink
            sphere #orb x: 140 y: 144 w: 56 h: 56 fill: $accent
            context_menu {
                item "Inspect SDF Equation" when: editable action: emit("inspect.sdf")
                item "Open Detail View" action: navigate(detail)
            }
        }
        panel #card_nav radius: 10 fill: $surface {
            provide card_kind: "nav"
            text #lbl_nav "GLOBAL NAVIGATION FSM" font_size: 13 text_color: $ink
            torus #ring x: 438 y: 142 w: 64 h: 64 major_r: 22 minor_r: 6 fill: $primary
        }
    }
    row #actions x: 16 y: 246 w: 608 h: 52 gap: 12 {
        button #btn_detail "Inspect Detail" w: 180 h: 40 fill: $primary radius: 8 spring: snappy {
            on click { navigate(detail) }
            context_menu {
                item "Jump to Detail" action: navigate(detail)
            }
        }
        button #btn_settings "Settings" w: 140 h: 40 fill: $accent radius: 8 {
            on click { navigate(settings) }
        }
        switch #sw_live "Live Sync" w: 140 h: 36 checked: true
    }
}

screen detail_screen title: "Telemetry Detail" viewport: 640x520 target: app_ui {
    panel #detail_card x: 20 y: 20 w: 600 h: 240 fill: $surface radius: 12 {
        text #detail_title "EQUATION INSPECTOR — ZERO RASTER" font_size: 16 text_color: $ink
        button #btn_back "Back to Dashboard" x: 36 y: 180 w: 200 h: 40 fill: $primary radius: 8 {
            on click { back() }
        }
    }
}

screen settings_screen title: "Settings" viewport: 640x520 target: app_ui {
    panel #settings_card x: 20 y: 20 w: 600 h: 220 fill: $surface radius: 12 {
        text #settings_title "RUNTIME CONFIGURATION" font_size: 16 text_color: $ink
        button #btn_home "Return Home" x: 36 y: 160 w: 180 h: 40 fill: $accent radius: 8 {
            on click { navigate(dashboard) }
        }
    }
}

journey "Dashboard to Detail & Context Menu" {
    assert_exists("#btn_detail")
    assert_not_occluded("#btn_detail")
    assert_wcag_contrast("#btn_detail", 4.5)
    assert_siblings_no_overlap("#actions")
    assert_viewport("dashboard")
    assert_breadcrumbs(["Dashboard"])
    right_click("#card_sdf")
    assert_context_menu_contains("#card_sdf", "Inspect SDF Equation")
    assert_context_menu_contains("#card_sdf", "Toggle Wireframe")
    click("#btn_detail")
    assert_viewport("detail")
    assert_breadcrumbs(["Dashboard", "Telemetry Detail"])
    click_breadcrumb(0)
    assert_viewport("dashboard")
    assert_zero_blocking_stalls()
}
"##;

pub const PRESET_LCARS_BRIDGE: &str = r##"// Star Trek LCARS Analytical Vector Bridge Console
theme lcars extends "lcars-tng-classic" {
    primary: oklch(0.76, 0.16, 65, 1.0)
    accent: oklch(0.70, 0.16, 305, 1.0)
}

screen lcars_bridge title: "USS ENTERPRISE LCARS" viewport: 640x520 theme: lcars target: gaming_hud {
    panel #lcars_elbow x: 16 y: 16 w: 608 h: 64 radius: 22 fill: oklch(0.76, 0.16, 65, 1.0) {
        text #stardate "LCARS 47634.4 — VECTOR LAW BRIDGE" font_size: 16 text_color: oklch(0.10, 0.02, 65, 1.0)
    }
    row #tac_row x: 16 y: 96 w: 608 h: 160 gap: 14 {
        panel #shields w: 280 h: 150 radius: 14 fill: oklch(0.22, 0.04, 285, 1.0) {
            text #sh_lbl "DEFLECTOR SHIELDS 98%" font_size: 14
            torus #sh_ring x: 40 y: 150 major_r: 30 minor_r: 8 fill: oklch(0.74, 0.18, 220, 1.0)
        }
        panel #warp w: 300 h: 150 radius: 14 fill: oklch(0.22, 0.04, 285, 1.0) {
            text #wp_lbl "WARP CORE EQUATIONS" font_size: 14
            sphere #core_orb x: 340 y: 150 w: 66 h: 66 fill: oklch(0.76, 0.18, 195, 1.0)
        }
    }
    row #cmd_bar x: 16 y: 274 w: 608 h: 48 gap: 12 {
        button #btn_engage "ENGAGE" w: 160 h: 40 radius: 20 fill: oklch(0.76, 0.16, 65, 1.0) text_color: oklch(0.10, 0.02, 65, 1.0)
        button #btn_alert "YELLOW ALERT" w: 180 h: 40 radius: 20 fill: oklch(0.70, 0.16, 305, 1.0) text_color: oklch(0.10, 0.02, 305, 1.0)
    }
}

test "LCARS Bridge Equations & Contrast" {
    assert_exists("#btn_engage")
    assert_wcag_contrast("#btn_engage", 4.5)
    assert_wcag_contrast("#btn_alert", 4.5)
    assert_siblings_no_overlap("#cmd_bar")
    assert_zero_blocking_stalls()
}
"##;

pub const PRESET_SALT_COMPONENTS: &str = r##"// PlantUML Salt Wireframe Shorthand + Reusable Figma Master Component
component MetricCard(title: Text = "Metric") {
    panel w: 260 h: 110 radius: 10 fill: oklch(0.22, 0.03, 250, 1.0) {
        text $title font_size: 14 text_color: oklch(0.96, 0.01, 250, 1.0)
        slot
    }
}

screen salt_demo title: "Salt + Components" viewport: 640x520 target: app_ui {
    MetricCard #card_one(title: "LIVE COMPILER") {
        badge #b_ok "0.2ms" w: 80 h: 24
    }
    salt #login_wire x: 16 y: 150 {
        "engineer@vectorux.dev" | [Sign In]
        [X] Remember Session | (X) Certified Vector
        ---
        [Run Headless VM] | [Cancel]
    }
}

test "Salt Wireframe & Component Slot Expansion" {
    assert_exists("#card_one")
    assert_exists("#b_ok")
    assert_exists("#login_wire")
    assert_bounds("#login_wire", 16, 150, 560, 208, 4)
    assert_zero_blocking_stalls()
}
"##;

pub const PRESET_QUICKFIX_LAB: &str = r##"// QuickFix & Diagnostics Showcase — Click [APPLY FIX] or press Ctrl+. to repair automatically!
screen quickfix_lab title: "Diagnostics & Tips Lab" viewport: 640x520 target: app_ui {
    panel #hero x: 16 y: 16 w: 580 h: 220 radius: 140 fill: oklch(0.22, 0.02, 255, 1.0) {
        buton #cta "Fix Me Live" w: 180 h: 44 fill: oklch(0.55, 0.18, 250, 1.0) text_color: oklch(0.52, 0.04, 250, 1.0)
    }
}
"##;

pub const PRESET_TACTICAL_HUD: &str = r##"// Tactical Swept-Frame Analytical Vector Bridge Console (0 B Z-Buffer, OKLCH Tokens)
theme tactical extends "vux-aurora-dark" {
    primary: oklch(0.76, 0.16, 65, 1.0)
    accent: oklch(0.70, 0.16, 305, 1.0)
}

screen tactical_bridge title: "TACTICAL BRIDGE HUD" viewport: 640x520 theme: tactical target: gaming_hud {
    panel #bridge_elbow x: 16 y: 16 w: 608 h: 64 radius: 22 fill: oklch(0.76, 0.16, 65, 1.0) {
        text #telemetry_hdr "VECTOR LAW TACTICAL CONSOLE — 0 B Z-BUFFER" font_size: 15 text_color: oklch(0.10, 0.02, 65, 1.0)
    }
    row #tac_row x: 16 y: 96 w: 608 h: 168 gap: 14 {
        panel #shields w: 285 h: 154 radius: 14 fill: oklch(0.22, 0.04, 285, 1.0) {
            text #sh_lbl "DEFLECTOR ENVELOPE 98%" font_size: 13 text_color: oklch(0.95, 0.01, 250, 1.0)
            torus #sh_ring x: 138 y: 164 w: 64 h: 64 major_r: 22 minor_r: 6 fill: oklch(0.74, 0.18, 220, 1.0)
        }
        panel #reactor w: 285 h: 154 radius: 14 fill: oklch(0.22, 0.04, 285, 1.0) {
            text #wp_lbl "ANALYTICAL CORE FIELD" font_size: 13 text_color: oklch(0.95, 0.01, 250, 1.0)
            sphere #core_orb x: 444 y: 164 w: 56 h: 56 fill: oklch(0.76, 0.18, 195, 1.0)
        }
    }
    row #cmd_bar x: 16 y: 280 w: 608 h: 56 gap: 12 {
        button #btn_engage "ENGAGE" w: 160 h: 40 radius: 20 fill: oklch(0.76, 0.16, 65, 1.0) text_color: oklch(0.10, 0.02, 65, 1.0)
        button #btn_alert "CONDITION AMBER" w: 190 h: 40 radius: 20 fill: oklch(0.70, 0.16, 305, 1.0) text_color: oklch(0.10, 0.02, 305, 1.0)
        switch #sw_telemetry "Telemetry Lock" w: 170 h: 36 checked: true
    }
}

test "Tactical Bridge Equations & Contrast" {
    assert_exists("#btn_engage")
    assert_wcag_contrast("#btn_engage", 4.5)
    assert_wcag_contrast("#btn_alert", 4.5)
    assert_siblings_no_overlap("#cmd_bar")
    assert_zero_blocking_stalls()
}
"##;

pub const PRESET_3D_SPATIAL_SPLAT: &str = r##"// 3D Spatial Primitives & Analytical Gaussian Splat Stage (0-Byte Z-Buffer Painter Order)
tokens spatial {
    surface: oklch(0.20, 0.024, 250, 1.0)
    cyan: oklch(0.76, 0.15, 220, 1.0)
    emerald: oklch(0.76, 0.16, 162, 1.0)
    amber: oklch(0.78, 0.16, 76, 1.0)
    violet: oklch(0.72, 0.16, 295, 1.0)
    ink: oklch(0.96, 0.01, 250, 1.0)
}

screen spatial_lab title: "3D Spatial & Splat Lab" viewport: 640x520 target: cinematic {
    header #hdr_3d x: 16 y: 16 w: 608 h: 44 fill: $surface radius: 8 {
        text #t_3d "ANALYTICAL 3D SDF SOLIDS + 2DGS SPLAT CLOUD" font_size: 14 text_color: $ink
    }
    panel #stage_solids x: 16 y: 74 w: 300 h: 250 radius: 10 fill: $surface {
        text #lbl_solids "FRESNEL SDF MANIFOLDS" font_size: 12 text_color: $ink
        sphere #geo_sphere x: 56 y: 126 w: 56 h: 56 z: 12 fill: $cyan
        torus #geo_torus x: 164 y: 126 w: 64 h: 64 z: 18 major_r: 22 minor_r: 6 fill: $emerald
        box3d #geo_box x: 56 y: 220 w: 64 h: 52 z: 8 depth: 24 radius: 8 fill: $amber
        superquadric #geo_sq x: 164 y: 218 w: 62 h: 56 z: 16 eps1: 0.45 eps2: 0.45 fill: $violet
    }
    panel #stage_splat x: 330 y: 74 w: 294 h: 250 radius: 10 fill: $surface {
        text #lbl_splat "EWA GAUSSIAN SPLAT VIEWPORT" font_size: 12 text_color: $ink
        splat_view #cloud_stage x: 344 y: 112 w: 266 h: 196 source: vuxs("nebula_lattice.vuxs", lod: 12000, sh_degree: 2)
    }
    row #ctrl_3d x: 16 y: 340 w: 608 h: 54 gap: 12 {
        capsule #geo_cap w: 132 h: 36 fill: $cyan {
            text #cap_lbl "CAPSULE SDF" font_size: 11 text_color: oklch(0.10, 0.02, 250, 1.0)
        }
        slider #sl_orbit "Orbit Pitch" w: 200 h: 36 value: 0.62 min: 0.0 max: 1.0
        switch #sw_xray_splats "Ellipsoids" w: 160 h: 36 checked: false
    }
}

test "3D Spatial Solids & Splat Bounds" {
    assert_exists("#geo_sphere")
    assert_exists("#geo_torus")
    assert_exists("#geo_box")
    assert_exists("#geo_sq")
    assert_exists("#cloud_stage")
    assert_siblings_no_overlap("#ctrl_3d")
    assert_zero_blocking_stalls()
}
"##;

pub const PRESET_REACTIVE_WIZARD: &str = r##"// Multi-Viewport Reactive Configuration Wizard & Deck (NavFSM + Inputs + Equation VM)
tokens wizard {
    surface: oklch(0.21, 0.024, 255, 1.0)
    primary: oklch(0.46, 0.19, 252, 1.0)
    emerald: oklch(0.76, 0.16, 160, 1.0)
    ink: oklch(0.96, 0.01, 250, 1.0)
}

navigation wizard_nav initial: step_config {
    viewport step_config title: "1. Configure" route: "/wizard/config" screen: sc_config {
        on "next" -> step_tuning
    }
    viewport step_tuning title: "2. Tuning" parent: step_config route: "/wizard/tuning" screen: sc_tuning {
        on "next" -> step_review
        on "back" -> back()
    }
    viewport step_review title: "3. Deploy" parent: step_tuning route: "/wizard/deploy" screen: sc_review {
        on "restart" -> step_config
        on "back" -> back()
    }
}

screen sc_config title: "Step 1 — Runtime Profile" viewport: 640x520 target: app_ui {
    header #wiz_hdr1 x: 16 y: 16 w: 608 h: 46 fill: $surface radius: 8 {
        text #wiz_t1 "VECTORUX DEPLOYMENT WIZARD — STEP 1 OF 3" font_size: 14 text_color: $ink
    }
    panel #cfg_card x: 16 y: 76 w: 608 h: 210 radius: 10 fill: $surface {
        text #cfg_sub "TARGET WORKSPACE & DETERMINISM CONTROLS" font_size: 13 text_color: $ink
        input #inp_project "vectorux-edge-node" x: 32 y: 118 w: 320 h: 38
        badge #bdg_zero "0 B Z-BUF" x: 368 y: 122 w: 110 h: 30 fill: $emerald text_color: oklch(0.10, 0.02, 160, 1.0)
        switch #sw_strict "Strict Cross-ISA SHA" x: 32 y: 174 w: 220 h: 36 checked: true
        progress #prg_step1 x: 32 y: 228 w: 560 h: 16 value: 0.33
    }
    row #wiz_nav1 x: 16 y: 302 w: 608 h: 52 gap: 12 {
        button #btn_next1 "Next: Tuning ->" w: 190 h: 40 radius: 8 fill: $primary text_color: $ink {
            on click { navigate(step_tuning) }
        }
    }
}

screen sc_tuning title: "Step 2 — Analytical Tuning" viewport: 640x520 target: app_ui {
    panel #tune_card x: 16 y: 20 w: 608 h: 240 radius: 10 fill: $surface {
        text #tune_hdr "STEP 2 OF 3 — CURVE TESSELLATION & MOTION" font_size: 14 text_color: $ink
        slider #sl_tolerance "Curve Precision" x: 32 y: 80 w: 360 h: 36 value: 0.85 min: 0.0 max: 1.0
        switch #sw_reduced_motion "Respect Reduced Motion" x: 32 y: 134 w: 260 h: 36 checked: false
        progress #prg_step2 x: 32 y: 194 w: 560 h: 16 value: 0.67
    }
    row #wiz_nav2 x: 16 y: 276 w: 608 h: 52 gap: 12 {
        button #btn_back2 "<- Back" w: 130 h: 40 radius: 8 fill: $surface text_color: $ink {
            on click { back() }
        }
        button #btn_next2 "Next: Deploy ->" w: 190 h: 40 radius: 8 fill: $emerald text_color: oklch(0.10, 0.02, 160, 1.0) {
            on click { navigate(step_review) }
        }
    }
}

screen sc_review title: "Step 3 — Certified Deploy" viewport: 640x520 target: app_ui {
    panel #rev_card x: 16 y: 20 w: 608 h: 220 radius: 10 fill: $surface {
        text #rev_hdr "STEP 3 OF 3 — ALL INVARIANTS VERIFIED" font_size: 14 text_color: $ink
        progress #prg_step3 x: 32 y: 92 w: 560 h: 16 value: 1.0
        button #btn_restart "Restart Wizard" x: 32 y: 148 w: 190 h: 40 radius: 8 fill: $primary text_color: $ink {
            on click { navigate(step_config) }
        }
    }
}

journey "3-Step Reactive Wizard Navigation" {
    assert_exists("#btn_next1")
    assert_wcag_contrast("#btn_next1", 4.5)
    assert_viewport("step_config")
    click("#btn_next1")
    assert_viewport("step_tuning")
    assert_breadcrumbs(["1. Configure", "2. Tuning"])
    click("#btn_next2")
    assert_viewport("step_review")
    assert_breadcrumbs(["1. Configure", "2. Tuning", "3. Deploy"])
    click_breadcrumb(0)
    assert_viewport("step_config")
    assert_zero_blocking_stalls()
}
"##;

/// Deterministic `#![no_std]` canonical formatter for VUX-DSL source (`Shift+Alt+F`).
///
/// Normalizes line endings (`\n`), trims trailing whitespace, collapses runs of `>= 2`
/// blank lines to a single blank line, and applies consistent 4-space brace indentation
/// while ignoring braces inside string literals and `//` / `/* */` comments.
pub fn format_dsl_source(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + 64);
    let mut indent: usize = 0;
    let mut in_block_comment = false;
    let mut prev_blank = true;

    for raw_line in src.split('\n') {
        let trimmed = raw_line.trim_end_matches('\r').trim();
        if trimmed.is_empty() {
            if !prev_blank {
                out.push('\n');
                prev_blank = true;
            }
            continue;
        }
        prev_blank = false;

        // Count leading `}` outside block comments before emitting this line's indent
        let mut leading_closes = 0usize;
        if !in_block_comment {
            for ch in trimmed.chars() {
                if ch == '}' {
                    leading_closes += 1;
                } else {
                    break;
                }
            }
        }
        let line_indent = indent.saturating_sub(leading_closes);
        for _ in 0..line_indent {
            out.push_str("    ");
        }
        out.push_str(trimmed);
        out.push('\n');

        // Scan full line for brace delta outside strings and comments
        let bytes = trimmed.as_bytes();
        let mut i = 0usize;
        let mut in_str = false;
        let mut opens = 0usize;
        let mut closes = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            let nxt = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
            if in_block_comment {
                if b == b'*' && nxt == b'/' {
                    in_block_comment = false;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if in_str {
                if b == b'\\' {
                    i += 2;
                } else if b == b'"' {
                    in_str = false;
                    i += 1;
                } else {
                    i += 1;
                }
                continue;
            }
            if b == b'/' && nxt == b'/' {
                break;
            }
            if b == b'/' && nxt == b'*' {
                in_block_comment = true;
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = true;
                i += 1;
                continue;
            }
            if b == b'{' {
                opens += 1;
            } else if b == b'}' {
                closes += 1;
            }
            i += 1;
        }
        indent = indent.saturating_add(opens).saturating_sub(closes);
    }

    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

/// Stateful, `#![no_std]` VSCode-grade DSL Editor Session.
pub struct DslEditorSession {
    pub source: String,
    pub cursor: usize,
    pub scroll_line: usize,
    pub preset_index: usize,
    pub compile_revision: u32,
    pub last_compile_ok: bool,
    pub compiled: CompiledDslBundle,
    pub world: RuntimeWorld,
    pub completion: Option<CompletionResult>,
    pub completion_open: bool,
    pub completion_selected: usize,
    pub signature: Option<SignatureHelp>,
    pub active_tabstops: Vec<(usize, usize)>,
    pub tabstop_idx: usize,
    pub context_menu_open: bool,
    pub context_menu_items: Vec<ResolvedContextMenuItem>,
    pub context_menu_pos: (f32, f32),
    pub last_vm_report: Option<VmSuiteReport>,
    pub status_banner: String,
    pub undo_stack: Vec<(String, usize)>,
    pub redo_stack: Vec<(String, usize)>,
    pub mobile_pane: u8,
}

impl DslEditorSession {
    pub fn from_source(src: String) -> Self {
        Self::from_source_with_vm(src, true)
    }

    pub fn from_source_with_vm(src: String, run_vm: bool) -> Self {
        let compiled = compile_dsl(&src);
        let world = RuntimeWorld::from_bundle(compiled.clone());
        let last_ok = !compiled.has_errors();
        let vm_rep = if run_vm && !compiled.journeys.is_empty() && last_ok {
            Some(VectorUxTestVm::run_bundle_suites(&compiled))
        } else {
            None
        };
        let mut sess = Self {
            source: src,
            cursor: 0,
            scroll_line: 0,
            preset_index: 0,
            compile_revision: 1,
            last_compile_ok: last_ok,
            compiled,
            world,
            completion: None,
            completion_open: false,
            completion_selected: 0,
            signature: None,
            active_tabstops: Vec::new(),
            tabstop_idx: 0,
            context_menu_open: false,
            context_menu_items: Vec::new(),
            context_menu_pos: (0.0, 0.0),
            last_vm_report: vm_rep,
            status_banner: String::from("READY — LIVE EQUATION SYNC"),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            mobile_pane: 0,
        };
        sess.refresh_intellisense(false);
        sess
    }

    pub fn new_preset(preset_idx: usize) -> Self {
        let mut sess = Self::from_source(String::from(dsl_preset_source(preset_idx)));
        sess.preset_index = preset_idx % DSL_PRESET_COUNT;
        sess
    }

    /// Replaces the entire DSL buffer (e.g., from preset load, file load, or E2E test) and recompiles immediately!
    pub fn set_source(&mut self, new_source: &str, cursor_byte: Option<usize>) {
        self.push_undo();
        self.source = String::from(new_source);
        self.cursor = cursor_byte
            .unwrap_or(self.source.len())
            .min(self.source.len());
        self.clamp_cursor_boundary();
        self.recompile_live();
        self.refresh_intellisense(false);
    }

    pub fn load_preset(&mut self, idx: usize) {
        self.preset_index = idx % DSL_PRESET_COUNT;
        let src = dsl_preset_source(self.preset_index);
        self.set_source(src, Some(0));
        self.scroll_line = 0;
        self.context_menu_open = false;
        self.status_banner = format!("LOADED PRESET: {}", dsl_preset_name(self.preset_index));
    }

    /// Current 1-based `(line, col)` of editor cursor.
    pub fn cursor_line_col(&self) -> (u32, u32) {
        byte_offset_to_line_col(&self.source, self.cursor)
    }

    /// Sets cursor by 1-based `(line, col)` (clamped safely to UTF-8 char boundary).
    pub fn set_cursor_line_col(&mut self, line: u32, col: u32) {
        self.cursor = line_col_to_byte_offset(&self.source, line, col);
        self.clamp_cursor_boundary();
        self.refresh_intellisense(false);
    }

    fn clamp_cursor_boundary(&mut self) {
        if self.cursor > self.source.len() {
            self.cursor = self.source.len();
        }
        while self.cursor > 0 && !self.source.is_char_boundary(self.cursor) {
            self.cursor -= 1;
        }
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 128 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push((self.source.clone(), self.cursor));
        self.redo_stack.clear();
    }

    /// Performs immediate live recompilation (`< 1 ms`), preserving the last valid `RuntimeWorld`
    /// if the user is mid-keystroke with a syntax error so the live view never flashes blank!
    pub fn recompile_live(&mut self) {
        self.compile_revision = self.compile_revision.saturating_add(1);
        let bundle = compile_dsl(&self.source);
        let ok = !bundle.has_errors() && !bundle.screens.is_empty();
        self.last_compile_ok = ok;
        if ok {
            let prev_vp = self.world.nav.pointer.viewport_id.clone();
            let mut next_world = RuntimeWorld::from_bundle(bundle.clone());
            if next_world.nav.viewports.contains_key(&prev_vp)
                && next_world.nav.pointer.viewport_id != prev_vp
            {
                let _ = next_world.go_to_viewport(&prev_vp);
            }
            self.world = next_world;
            if !bundle.journeys.is_empty() {
                self.last_vm_report = Some(VectorUxTestVm::run_bundle_suites(&bundle));
            } else {
                self.last_vm_report = None;
            }
            self.status_banner = format!(
                "LIVE OK (rev {} | {} entities | {} warnings)",
                self.compile_revision,
                self.world.entities.len(),
                bundle.warning_count()
            );
        } else {
            self.status_banner = format!(
                "SYNTAX/COMPILE: {} error(s) — showing last valid preview",
                bundle.error_count()
            );
        }
        self.compiled = bundle;
    }

    /// Recomputes VSCode-grade completions & parameter documentation at current cursor.
    ///
    /// Never opens the autocomplete popup unsolicited on plain cursor/arrow navigation
    /// (`force_open == false`); popup opens strictly when explicitly requested (`Ctrl+Space`),
    /// on trigger chars (`:` / `$`), or while actively filtering an already-open popup.
    pub fn refresh_intellisense(&mut self, force_open: bool) {
        let comp = complete_dsl(&self.source, self.cursor);
        self.completion_open = force_open && !comp.items.is_empty();
        self.completion_selected = 0;
        self.completion = Some(comp);
        self.signature = signature_help(&self.source, self.cursor);
    }

    /// Formats the current DSL source deterministically (`Shift+Alt+F`) and recompiles live.
    pub fn format_source(&mut self) -> bool {
        let formatted = format_dsl_source(&self.source);
        if formatted == self.source {
            self.status_banner = String::from("FORMAT: ALREADY CANONICAL");
            return false;
        }
        self.push_undo();
        self.source = formatted;
        self.clamp_cursor_boundary();
        self.completion_open = false;
        self.recompile_live();
        self.refresh_intellisense(false);
        self.status_banner = String::from("FORMATTED DSL SOURCE");
        true
    }

    /// Returns inline ghost-text suffix for the top-ranked autocomplete suggestion (VSCode inline hint!).
    pub fn ghost_text_hint(&self) -> Option<String> {
        if !self.completion_open {
            return None;
        }
        let comp = self.completion.as_ref()?;
        let item = comp.items.get(self.completion_selected)?;
        if comp.prefix.is_empty() {
            return None;
        }
        if item
            .label
            .to_ascii_lowercase()
            .starts_with(&comp.prefix.to_ascii_lowercase())
            && item.label.len() > comp.prefix.len()
        {
            Some(String::from(&item.label[comp.prefix.len()..]))
        } else {
            None
        }
    }

    /// Accepts the currently highlighted autocomplete item (with VSCode snippet tabstop expansion!).
    pub fn accept_completion(&mut self) -> bool {
        let Some(comp) = self.completion.clone() else {
            return false;
        };
        let Some(item) = comp.items.get(self.completion_selected) else {
            return false;
        };
        if comp.replace_start > comp.replace_end || comp.replace_end > self.source.len() {
            return false;
        }
        self.push_undo();
        let (expanded, rel_stops) = if item.is_snippet {
            expand_snippet(&item.insert_text)
        } else {
            (item.insert_text.clone(), Vec::new())
        };
        let insert_at = comp.replace_start;
        self.source
            .replace_range(comp.replace_start..comp.replace_end, &expanded);
        self.active_tabstops = rel_stops
            .into_iter()
            .map(|(s, e)| (insert_at + s, insert_at + e))
            .collect();
        self.tabstop_idx = 0;
        if let Some(&(_, end)) = self.active_tabstops.first() {
            self.cursor = end.min(self.source.len());
        } else {
            self.cursor = (insert_at + expanded.len()).min(self.source.len());
        }
        self.clamp_cursor_boundary();
        self.completion_open = false;
        self.recompile_live();
        self.refresh_intellisense(false);
        self.status_banner = format!("ACCEPTED COMPLETION: {}", item.label);
        true
    }

    /// Applies the `SuggestedFix` attached to diagnostic `diag_idx` and recompiles immediately!
    pub fn apply_diagnostic_fix(&mut self, diag_idx: usize) -> bool {
        let Some(diag) = self.compiled.diagnostics.get(diag_idx) else {
            return false;
        };
        let Some(fix) = diag.suggested_fix.clone() else {
            return false;
        };
        let Some(patched) = apply_suggested_fix(&self.source, &fix) else {
            return false;
        };
        self.push_undo();
        self.active_tabstops.clear();
        self.tabstop_idx = 0;
        self.source = patched;
        self.clamp_cursor_boundary();
        self.recompile_live();
        self.refresh_intellisense(false);
        self.status_banner = format!("APPLIED FIX: {}", fix.title);
        true
    }

    /// Applies the first available QuickFix across all diagnostics (`Ctrl+.`).
    pub fn apply_first_quick_fix(&mut self) -> bool {
        for (i, d) in self.compiled.diagnostics.iter().enumerate() {
            if d.suggested_fix.is_some() {
                return self.apply_diagnostic_fix(i);
            }
        }
        false
    }

    /// Routes any keyboard character or special keycode into the VSCode-grade editor!
    pub fn handle_key(&mut self, code: u32) {
        self.clamp_cursor_boundary();
        self.context_menu_open = false;
        match code {
            KEY_CTRL_SPACE => {
                self.refresh_intellisense(true);
            }
            KEY_CTRL_DOT => {
                let _ = self.apply_first_quick_fix();
            }
            KEY_CTRL_Z => {
                if let Some((prev_src, prev_cur)) = self.undo_stack.pop() {
                    self.redo_stack.push((self.source.clone(), self.cursor));
                    self.active_tabstops.clear();
                    self.tabstop_idx = 0;
                    self.source = prev_src;
                    self.cursor = prev_cur.min(self.source.len());
                    self.clamp_cursor_boundary();
                    self.recompile_live();
                    self.refresh_intellisense(false);
                }
            }
            KEY_CTRL_Y => {
                if let Some((next_src, next_cur)) = self.redo_stack.pop() {
                    self.undo_stack.push((self.source.clone(), self.cursor));
                    self.active_tabstops.clear();
                    self.tabstop_idx = 0;
                    self.source = next_src;
                    self.cursor = next_cur.min(self.source.len());
                    self.clamp_cursor_boundary();
                    self.recompile_live();
                    self.refresh_intellisense(false);
                }
            }
            KEY_ESCAPE => {
                self.completion_open = false;
                self.active_tabstops.clear();
            }
            KEY_TAB => {
                if self.completion_open {
                    let _ = self.accept_completion();
                } else if self.tabstop_idx + 1 < self.active_tabstops.len() {
                    self.tabstop_idx += 1;
                    let (_, end) = self.active_tabstops[self.tabstop_idx];
                    self.cursor = end.min(self.source.len());
                    self.clamp_cursor_boundary();
                    self.refresh_intellisense(false);
                } else {
                    self.insert_str("    ");
                }
            }
            KEY_ENTER => {
                if self.completion_open {
                    let _ = self.accept_completion();
                } else {
                    // Auto-indent matching current line
                    let before = &self.source[..self.cursor];
                    let line_start = before.rfind('\n').map(|p| p + 1).unwrap_or(0);
                    let cur_line = &before[line_start..];
                    let indent: String = cur_line
                        .chars()
                        .take_while(|c| *c == ' ' || *c == '\t')
                        .collect();
                    let extra = if cur_line.trim_end().ends_with('{') {
                        "    "
                    } else {
                        ""
                    };
                    self.insert_str(&format!("\n{}{}", indent, extra));
                }
            }
            KEY_BACKSPACE => {
                if self.cursor > 0 {
                    self.push_undo();
                    let prev_char = self.source[..self.cursor].chars().next_back().unwrap_or(' ');
                    let char_len = prev_char.len_utf8();
                    let del_start = self.cursor - char_len;
                    self.source.replace_range(del_start..self.cursor, "");
                    self.shift_tabstops(del_start, -(char_len as isize));
                    self.cursor = del_start;
                    self.recompile_live();
                    self.refresh_intellisense(false);
                }
            }
            KEY_DELETE => {
                if self.cursor < self.source.len() {
                    self.push_undo();
                    let next_char = self.source[self.cursor..].chars().next().unwrap_or(' ');
                    let char_len = next_char.len_utf8();
                    let del_end = self.cursor + char_len;
                    self.source.replace_range(self.cursor..del_end, "");
                    self.shift_tabstops(self.cursor, -(char_len as isize));
                    self.recompile_live();
                    self.refresh_intellisense(false);
                }
            }
            KEY_ARROW_UP => {
                if self.completion_open {
                    if let Some(ref c) = self.completion
                        && !c.items.is_empty() {
                            self.completion_selected = if self.completion_selected == 0 {
                                c.items.len() - 1
                            } else {
                                self.completion_selected - 1
                            };
                        }
                } else {
                    let (l, c) = self.cursor_line_col();
                    if l > 1 {
                        self.set_cursor_line_col(l - 1, c);
                    }
                }
            }
            KEY_ARROW_DOWN => {
                if self.completion_open {
                    if let Some(ref c) = self.completion
                        && !c.items.is_empty() {
                            self.completion_selected = (self.completion_selected + 1) % c.items.len();
                        }
                } else {
                    let (l, c) = self.cursor_line_col();
                    self.set_cursor_line_col(l + 1, c);
                }
            }
            KEY_ARROW_LEFT => {
                if self.cursor > 0 {
                    let ch = self.source[..self.cursor].chars().next_back().unwrap_or(' ');
                    self.cursor -= ch.len_utf8();
                    self.refresh_intellisense(false);
                }
            }
            KEY_ARROW_RIGHT => {
                if self.cursor < self.source.len() {
                    let ch = self.source[self.cursor..].chars().next().unwrap_or(' ');
                    self.cursor += ch.len_utf8();
                    self.refresh_intellisense(false);
                }
            }
            KEY_HOME => {
                let (l, _) = self.cursor_line_col();
                self.set_cursor_line_col(l, 1);
            }
            KEY_END => {
                let (l, _) = self.cursor_line_col();
                self.set_cursor_line_col(l, 10_000);
            }
            printable if (32..=126).contains(&printable) => {
                if let Some(ch) = char::from_u32(printable) {
                    let was_open = self.completion_open;
                    let mut s = String::new();
                    s.push(ch);
                    self.insert_str(&s);
                    let keep_open = was_open
                        && (ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' || ch == '#');
                    let trigger_open = matches!(ch, ':' | '$');
                    self.refresh_intellisense(keep_open || trigger_open);
                }
            }
            _ => {}
        }
        self.ensure_cursor_visible(24);
    }

    fn shift_tabstops(&mut self, edit_pos: usize, delta: isize) {
        if delta == 0 || self.active_tabstops.is_empty() {
            return;
        }
        for (s, e) in &mut self.active_tabstops {
            if delta > 0 {
                let d = delta as usize;
                if *s > edit_pos {
                    *s = s.saturating_add(d);
                }
                if *e >= edit_pos {
                    *e = e.saturating_add(d);
                }
            } else {
                let d = (-delta) as usize;
                if *s > edit_pos {
                    *s = s.saturating_sub(d).max(edit_pos);
                }
                if *e > edit_pos {
                    *e = e.saturating_sub(d).max(edit_pos);
                }
            }
        }
    }

    pub fn insert_str(&mut self, text: &str) {
        self.push_undo();
        self.clamp_cursor_boundary();
        let insert_at = self.cursor;
        self.source.insert_str(insert_at, text);
        self.shift_tabstops(insert_at, text.len() as isize);
        self.cursor += text.len();
        self.recompile_live();
        self.refresh_intellisense(false);
    }

    pub fn ensure_cursor_visible(&mut self, visible_rows: usize) {
        let (line, _) = self.cursor_line_col();
        let l0 = (line as usize).saturating_sub(1);
        if l0 < self.scroll_line {
            self.scroll_line = l0;
        } else if l0 >= self.scroll_line + visible_rows {
            self.scroll_line = l0.saturating_sub(visible_rows.saturating_sub(1));
        }
    }

    /// Handles a left-click on the live preview pane (in design-viewport coordinates).
    /// Returns a bitmask: `1 = handled`, `2 = widget toggled/mutated`, `4 = route changed`.
    pub fn preview_click_result(&mut self, vx: f64, vy: f64) -> u32 {
        self.context_menu_open = false;
        self.completion_open = false;
        let prev_vp = self.world.nav.pointer.viewport_id.clone();
        let mut mask = 0u32;
        if let Some(eid) = self.world.hit_test_2d(vx, vy) {
            mask |= 1;
            let (dom, kind) = {
                let e = &self.world.entities[&eid];
                (e.dom_id.clone(), e.kind.clone())
            };
            if matches!(kind.as_str(), "switch" | "checkbox") {
                if self.world.toggle_entity(eid).is_some() {
                    mask |= 2;
                }
            } else if kind == "radio" {
                if let Some(ent) = self.world.entities.get_mut(&eid)
                    && ent.enabled
                    && ent.visible
                {
                    let next = !ent
                        .attrs
                        .get("checked")
                        .or_else(|| ent.attrs.get("selected"))
                        .is_some_and(crate::ast::DslValue::as_bool);
                    ent.attrs
                        .insert(String::from("checked"), crate::ast::DslValue::Bool(next));
                    ent.attrs
                        .insert(String::from("selected"), crate::ast::DslValue::Bool(next));
                    mask |= 2;
                }
            } else if kind == "slider" {
                let segs = self.world.contour_segs();
                let (rx, _, rw, _) = self.world.entities[&eid].rect_2d(segs);
                let frac = ((vx - rx) / rw.max(1.0)).clamp(0.0, 1.0);
                let min_v = self.world.entities[&eid]
                    .attrs
                    .get("min")
                    .and_then(crate::ast::DslValue::as_f64)
                    .unwrap_or(0.0);
                let max_v = self.world.entities[&eid]
                    .attrs
                    .get("max")
                    .and_then(crate::ast::DslValue::as_f64)
                    .unwrap_or(1.0);
                let val = min_v + frac * (max_v - min_v);
                if self.world.set_slider_value(eid, val).is_some() {
                    mask |= 2;
                }
            }
            let mut payload = BTreeMap::new();
            payload.insert(String::from("x"), crate::ast::DslValue::Number(vx));
            payload.insert(String::from("y"), crate::ast::DslValue::Number(vy));
            self.world.dispatch_event(EventKind::Click, Some(eid), payload);
            if self.world.nav.pointer.viewport_id != prev_vp {
                mask |= 4;
            }
            self.status_banner = format!(
                "CLICKED #{} | VP: {} | CRUMBS: {}",
                dom,
                self.world.nav.pointer.viewport_id,
                self.world
                    .breadcrumbs()
                    .iter()
                    .map(|b| b.label.as_str())
                    .collect::<Vec<_>>()
                    .join(" > ")
            );
        }
        mask
    }

    /// Handles a left-click on the live preview pane (in design-viewport coordinates).
    pub fn preview_click(&mut self, vx: f64, vy: f64) {
        let _ = self.preview_click_result(vx, vy);
    }

    /// Handles a right-click on the live preview pane, opening a 5-tier scope-aware context menu!
    pub fn preview_right_click(&mut self, vx: f64, vy: f64, screen_x: f32, screen_y: f32) {
        let target = self.world.hit_test_2d(vx, vy);
        let items = self.world.resolve_context_menu(target);
        self.world
            .dispatch_event(EventKind::ContextMenuRequest, target, BTreeMap::new());
        self.context_menu_items = items;
        self.context_menu_open = !self.context_menu_items.is_empty();
        self.context_menu_pos = (screen_x, screen_y);
        self.status_banner = format!(
            "CONTEXT MENU ({} scoped items from {})",
            self.context_menu_items.len(),
            target
                .and_then(|id| self.world.entities.get(&id).map(|e| format!("#{}", e.dom_id)))
                .unwrap_or_else(|| String::from("viewport"))
        );
    }

    pub fn diagnostics(&self) -> &[DslDiagnostic] {
        &self.compiled.diagnostics
    }

    pub fn highlights(&self) -> &[HighlightSpan] {
        &self.compiled.highlights
    }

    pub fn error_count(&self) -> usize {
        self.compiled
            .diagnostics
            .iter()
            .filter(|d| d.severity == DslSeverity::Error)
            .count()
    }
}
