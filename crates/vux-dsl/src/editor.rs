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

/// Built-in DSL Showcase Presets (4 rich multi-paradigm specs).
pub const DSL_PRESET_COUNT: usize = 4;

pub fn dsl_preset_name(idx: usize) -> &'static str {
    match idx % DSL_PRESET_COUNT {
        0 => "Mission Dashboard",
        1 => "LCARS Starship",
        2 => "Salt + Components",
        _ => "QuickFix Lab",
    }
}

pub fn dsl_preset_source(idx: usize) -> &'static str {
    match idx % DSL_PRESET_COUNT {
        0 => PRESET_MISSION_DASHBOARD,
        1 => PRESET_LCARS_BRIDGE,
        2 => PRESET_SALT_COMPONENTS,
        _ => PRESET_QUICKFIX_LAB,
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
            sphere #orb x: 24 y: 120 w: 64 h: 64 fill: $accent
            context_menu {
                item "Inspect SDF Equation" when: editable action: emit("inspect.sdf")
                item "Open Detail View" action: navigate(detail)
            }
        }
        panel #card_nav radius: 10 fill: $surface {
            provide card_kind: "nav"
            text #lbl_nav "GLOBAL NAVIGATION FSM" font_size: 13 text_color: $ink
            torus #ring x: 340 y: 120 major_r: 26 minor_r: 7 fill: $primary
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
        let compiled = compile_dsl(&src);
        let world = RuntimeWorld::from_bundle(compiled.clone());
        let last_ok = !compiled.has_errors();
        let vm_rep = if !compiled.journeys.is_empty() && last_ok {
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
    pub fn refresh_intellisense(&mut self, force_open: bool) {
        let comp = complete_dsl(&self.source, self.cursor);
        let should_open = force_open || (!comp.prefix.is_empty() && !comp.items.is_empty());
        self.completion_open = should_open && !comp.items.is_empty();
        self.completion_selected = 0;
        self.completion = Some(comp);
        self.signature = signature_help(&self.source, self.cursor);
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
                    let mut s = String::new();
                    s.push(ch);
                    self.insert_str(&s);
                    let trigger_open = matches!(ch, ':' | '$' | '(' | '.' | ' ');
                    self.refresh_intellisense(trigger_open && ch == ':');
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
    pub fn preview_click(&mut self, vx: f64, vy: f64) {
        self.context_menu_open = false;
        if let Some(eid) = self.world.hit_test_2d(vx, vy) {
            let dom = self.world.entities[&eid].dom_id.clone();
            let mut payload = BTreeMap::new();
            payload.insert(String::from("x"), crate::ast::DslValue::Number(vx));
            payload.insert(String::from("y"), crate::ast::DslValue::Number(vy));
            self.world.dispatch_event(EventKind::Click, Some(eid), payload);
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
