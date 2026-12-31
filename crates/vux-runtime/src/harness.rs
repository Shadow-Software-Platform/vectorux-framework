//! Deterministic Headless Application Test Harness (`VUX-SPEC-10`, `ADR-25`).
//!
//! Enables 100% deterministic, zero-window CI testing of any [`VuxApp`] with full layout,
//! pure-vector Solid & Wireframe rendering, AccessKit inspection, virtual clock/timers,
//! in-memory clipboard/filesystem, mocked HTTP/SSE, IME composition, drag-select, and
//! Tier-0 pure-vector SVG lowering.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use accesskit::TreeUpdate;

use crate::a11y::build_accesskit_tree_update;
use crate::app::{Command, CommandQueue, MountedApp, VuxApp};
use crate::bridge_tier0::{Tier0VectorScene, lower_ui_tree_to_tier0};
use crate::http_sse::{HttpPort, MockHttpClient};
use crate::io::{
    ClipboardPort, ClockPort, CloseDecision, MemoryClipboard, MemoryFileSystem, TimerScheduler,
    VirtualClock, WindowCommand,
};
use crate::keymap::{KeyChord, KeyCode, Modifiers};
use crate::layout::{
    ComputedLayout, LayoutRect, OverlayHitAction, StructuredHit, TaffyLayoutEngine, UxAuditReport,
};
use crate::motion::MotionController;
use crate::renderer::{RenderFrame, RenderMode, VelloVectorRenderer};
use crate::scene::{UiEvent, UiNodeKind, UiTree, effective_table_col_widths};

/// Deterministic headless runner for any [`VuxApp`].
pub struct AppTestHarness<A: VuxApp> {
    pub mounted: MountedApp<A>,
    pub layout_engine: TaffyLayoutEngine,
    pub renderer: VelloVectorRenderer,
    pub motion: MotionController,
    pub clipboard: MemoryClipboard,
    pub fs: Arc<MemoryFileSystem>,
    pub http: MockHttpClient,
    pub clock: VirtualClock,
    pub timers: TimerScheduler,
    pub last_layout: ComputedLayout,
    pub window_commands: Vec<WindowCommand>,
    pub dispatched_events: Vec<UiEvent>,
    pub title: String,
    timer_callbacks: BTreeMap<u64, Box<dyn FnOnce() -> A::Message + Send>>,
}

impl<A: VuxApp> AppTestHarness<A> {
    pub fn new(app: A, width: u32, height: u32) -> Self {
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let mounted = MountedApp::new(app, w, h);
        let mut layout_engine = TaffyLayoutEngine::new();
        let last_layout = layout_engine.compute(&mounted.tree, w, h);
        Self {
            mounted,
            layout_engine,
            renderer: VelloVectorRenderer::new(),
            motion: MotionController::new(),
            clipboard: MemoryClipboard::default(),
            fs: Arc::new(MemoryFileSystem::new()),
            http: MockHttpClient::new(),
            clock: VirtualClock::new(0),
            timers: TimerScheduler::new(),
            last_layout,
            window_commands: Vec::new(),
            dispatched_events: Vec::new(),
            title: String::from("VectorUX Headless Harness"),
            timer_callbacks: BTreeMap::new(),
        }
    }

    /// Attaches persisted tree spring specs and advances Tier-1 [`MotionController`] by `dt_s`.
    pub fn step_motion(&mut self, dt_s: f64) -> usize {
        self.renderer.motion_profile = self.motion.effective_profile();
        let _ = self.motion.attach_from_tree(&self.mounted.tree, dt_s);
        self.motion.step(&mut self.mounted.tree, dt_s)
    }

    pub fn app(&self) -> &A {
        &self.mounted.app
    }

    pub fn app_mut(&mut self) -> &mut A {
        &mut self.mounted.app
    }

    pub fn tree(&self) -> &UiTree {
        &self.mounted.tree
    }

    pub fn layout(&mut self) -> &ComputedLayout {
        self.recompute_layout();
        &self.last_layout
    }

    pub fn recompute_layout(&mut self) {
        self.last_layout = self.layout_engine.compute(
            &self.mounted.tree,
            self.mounted.viewport_w,
            self.mounted.viewport_h,
        );
    }

    /// Updates the harness viewport dimensions, rebuilds `view()`, and recomputes layout.
    pub fn set_viewport(&mut self, width: u32, height: u32) {
        self.mounted.viewport_w = width.max(1) as f32;
        self.mounted.viewport_h = height.max(1) as f32;
        self.mounted.refresh_view();
        self.recompute_layout();
    }

    pub fn rect_of_key(&self, key: &str) -> Option<LayoutRect> {
        let id = self.mounted.tree.find_by_key(key)?;
        self.last_layout.rects.get(&id).copied()
    }

    /// Sends a typed application message directly through `update()` and drains commands.
    pub fn send(&mut self, msg: A::Message) {
        let mut q = CommandQueue::new();
        self.mounted.dispatch_message(msg, &mut q);
        self.process_commands(q);
        self.recompute_layout();
    }

    /// Dispatches a raw [`UiEvent`] through `on_ui_event()` and drains resulting commands.
    pub fn dispatch_ui_event(&mut self, ev: UiEvent) {
        self.dispatched_events.push(ev.clone());
        let mut q = CommandQueue::new();
        self.mounted.dispatch_ui_event(ev, &mut q);
        self.process_commands(q);
        self.recompute_layout();
    }

    /// Clicks the center of the node identified by `key`.
    pub fn click_key(&mut self, key: &str) -> bool {
        let Some(r) = self.rect_of_key(key) else {
            return false;
        };
        self.click_at(r.x + r.w * 0.5, r.y + r.h * 0.5)
    }

    /// Clicks logical screen coordinate `(x, y)` using full Pass 4 overlay -> Pass 2 interactive hit-testing.
    pub fn click_at(&mut self, x: f32, y: f32) -> bool {
        self.click_at_with_mods(x, y, Modifiers::NONE)
    }

    /// Clicks logical screen coordinate `(x, y)` with explicit modifier keys (e.g. `Ctrl` / `Shift` Table multi-select).
    pub fn click_at_with_mods(&mut self, x: f32, y: f32, mods: Modifiers) -> bool {
        self.recompute_layout();
        if let Some(overlay_hit) = self
            .last_layout
            .hit_test_overlay_action(&self.mounted.tree, x, y)
        {
            match overlay_hit {
                OverlayHitAction::SelectOption { node_id, index } => {
                    if let Some(ev) = self.mounted.tree.select_option(node_id, index) {
                        self.dispatch_ui_event(ev);
                    } else {
                        self.recompute_layout();
                    }
                    return true;
                }
                OverlayHitAction::MenuItem { node_id, action_id } => {
                    self.mounted.tree.close_floating_overlays();
                    self.dispatch_ui_event(UiEvent::MenuAction { node_id, action_id });
                    return true;
                }
                OverlayHitAction::ToastDismiss { node_id, toast_id } => {
                    if let Some(ev) = self.mounted.tree.dismiss_toast(node_id, &toast_id) {
                        self.dispatch_ui_event(ev);
                    }
                    return true;
                }
                OverlayHitAction::CloseOverlays => {
                    self.mounted.tree.close_floating_overlays();
                    self.recompute_layout();
                    return true;
                }
            }
        }

        let Some((nid, rel_x, rel_y, caret_byte)) =
            self.last_layout
                .hit_test_interactive_2d(&self.mounted.tree, x, y)
        else {
            return false;
        };

        if let Some(sh) = self
            .last_layout
            .hit_test_structured_widget(&self.mounted.tree, nid, x, y)
        {
            self.mounted.tree.set_focus(nid);
            match sh {
                StructuredHit::TableHeader { col } => {
                    if let Some(e) = self.mounted.tree.sort_table_by_column(nid, col) {
                        self.dispatch_ui_event(e);
                    } else {
                        self.recompute_layout();
                    }
                }
                StructuredHit::TableColumnResize { col } => {
                    let orig_w = self
                        .last_layout
                        .rects
                        .get(&nid)
                        .and_then(|r| {
                            self.mounted.tree.get(nid).and_then(|n| match &n.kind {
                                UiNodeKind::Table {
                                    columns,
                                    col_width_overrides,
                                    ..
                                } => effective_table_col_widths(columns, col_width_overrides, r.w)
                                    .get(col)
                                    .copied(),
                                _ => None,
                            })
                        })
                        .unwrap_or(120.0);
                    self.mounted.tree.active_node = Some(nid);
                    self.mounted.tree.pending_table_col_resize = Some((nid, col, x, orig_w));
                }
                StructuredHit::TableRow { row } => {
                    let evs = self
                        .mounted
                        .tree
                        .select_table_row_with_modifiers(nid, row, mods);
                    if evs.is_empty() {
                        self.recompute_layout();
                    } else {
                        for e in evs {
                            self.dispatch_ui_event(e);
                        }
                    }
                }
                StructuredHit::TreeItem { index, on_chevron } => {
                    if let Some(e) = self.mounted.tree.click_tree_item(nid, index, on_chevron) {
                        self.dispatch_ui_event(e);
                    } else {
                        self.recompute_layout();
                    }
                }
                StructuredHit::FileEntry { index } => {
                    if let Some(e) = self.mounted.tree.click_file_entry(nid, index, false) {
                        self.dispatch_ui_event(e);
                    } else {
                        self.recompute_layout();
                    }
                }
            }
            return true;
        }

        if let Some(ev) = self
            .mounted
            .tree
            .handle_click_on_2d(nid, rel_x, rel_y, caret_byte)
        {
            self.dispatch_ui_event(ev);
        } else {
            self.recompute_layout();
        }
        true
    }

    /// Double-clicks at `(x, y)` (word-selects in text editors, starts inline cell edit in `Table`,
    /// opens dirs in `FileBrowser`, or emits `DoubleClick`).
    pub fn double_click_at(&mut self, x: f32, y: f32) -> bool {
        self.recompute_layout();
        let Some((nid, _, _, caret_byte)) =
            self.last_layout
                .hit_test_interactive_2d(&self.mounted.tree, x, y)
        else {
            return false;
        };
        if let Some((orig_row, col)) = self
            .last_layout
            .hit_test_table_cell(&self.mounted.tree, nid, x, y)
        {
            self.mounted.tree.set_focus(nid);
            if let Some(ev) = self.mounted.tree.start_table_cell_edit(nid, orig_row, col) {
                self.dispatch_ui_event(ev);
            } else {
                self.recompute_layout();
            }
            return true;
        }
        if let Some(StructuredHit::FileEntry { index }) = self
            .last_layout
            .hit_test_structured_widget(&self.mounted.tree, nid, x, y)
        {
            if let Some(ev) = self.mounted.tree.click_file_entry(nid, index, true) {
                self.dispatch_ui_event(ev);
            }
            return true;
        }
        if let Some(ev) = self.mounted.tree.handle_double_click_at(nid, caret_byte) {
            self.dispatch_ui_event(ev);
        } else {
            self.recompute_layout();
        }
        true
    }

    /// Triple-clicks at `(x, y)` (selects entire line in text editors).
    pub fn triple_click_at(&mut self, x: f32, y: f32) -> bool {
        self.recompute_layout();
        let Some((nid, _, _, caret_byte)) =
            self.last_layout
                .hit_test_interactive_2d(&self.mounted.tree, x, y)
        else {
            return false;
        };
        self.mounted.tree.handle_triple_click_at(nid, caret_byte);
        self.recompute_layout();
        true
    }

    /// Drags from `(x0, y0)` to `(x1, y1)` with active pointer capture (`Slider`, `SlideToConfirm`,
    /// `Table` column divider resize, `SplitPane`, `ColorPicker`, text selection).
    pub fn drag(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
        if !self.click_at(x0, y0) {
            return false;
        }
        if let Some((tid, col, start_x, orig_w)) = self.mounted.tree.pending_table_col_resize.take()
        {
            let new_w = orig_w + (x1 - start_x);
            if let Some(ev) = self.mounted.tree.resize_table_column(tid, col, new_w) {
                self.dispatch_ui_event(ev);
            }
            self.mounted.tree.active_node = None;
            return true;
        }
        let Some(active) = self.mounted.tree.active_node else {
            return false;
        };
        let Some(rect) = self.last_layout.rects.get(&active).copied() else {
            return false;
        };
        let is_slide_to_confirm = self
            .mounted
            .tree
            .get(active)
            .is_some_and(|n| matches!(n.kind, UiNodeKind::SlideToConfirm { .. }));
        let rel_x = if is_slide_to_confirm {
            let thumb_d = (rect.h - 8.0).clamp(36.0, rect.h.max(36.0));
            let tx0 = rect.x + 4.0 + thumb_d * 0.5;
            let tx1 = (rect.x + rect.w - 4.0 - thumb_d * 0.5).max(tx0 + 1.0);
            ((x1 - tx0) / (tx1 - tx0)).clamp(0.0, 1.0) as f64
        } else if rect.w > 1.0 {
            ((x1 - rect.x) / rect.w) as f64
        } else {
            0.5
        };
        let rel_y = if rect.h > 1.0 {
            ((y1 - rect.y) / rect.h) as f64
        } else {
            0.5
        };
        let caret = self
            .last_layout
            .resolve_caret_byte_at(&self.mounted.tree, active, x1, y1);
        let is_vector_canvas = self
            .mounted
            .tree
            .get(active)
            .is_some_and(|n| matches!(n.kind, UiNodeKind::VectorCanvas { .. }));
        if let Some(ev) = self
            .mounted
            .tree
            .handle_drag_on(active, rel_x, rel_y, caret)
        {
            self.dispatch_ui_event(ev);
        } else {
            self.recompute_layout();
        }
        if is_vector_canvas {
            self.dispatch_ui_event(UiEvent::CanvasPointerUp {
                node_id: active,
                rel_x,
                rel_y,
            });
        } else if let Some(ev) = self.mounted.tree.release_pointer_on_with_motion(
            active,
            &mut self.motion,
            1.0 / 60.0,
        ) {
            self.dispatch_ui_event(ev);
        } else {
            self.recompute_layout();
        }
        self.mounted.tree.active_node = None;
        true
    }

    /// Right-clicks at `(x, y)` emitting `UiEvent::SecondaryClick`.
    pub fn right_click_at(&mut self, x: f32, y: f32) {
        self.recompute_layout();
        let nid = self
            .last_layout
            .hit_test_node_any(&self.mounted.tree, x, y)
            .unwrap_or(self.mounted.tree.root);
        self.dispatch_ui_event(UiEvent::SecondaryClick { node_id: nid, x, y });
    }

    /// Moves pointer to `(x, y)` updating hover state and tooltip visibility.
    pub fn hover_at(&mut self, x: f32, y: f32) {
        self.recompute_layout();
        let target = self.last_layout.hit_test_node_any(&self.mounted.tree, x, y);
        if let Some(ev) = self.mounted.tree.set_hovered(target) {
            self.dispatch_ui_event(ev);
        }
    }

    /// Scrolls at `(x, y)` by `(dx, dy)` logical pixels (emits `CanvasWheel` over `VectorCanvas` before `ScrollView`).
    pub fn scroll_at(&mut self, x: f32, y: f32, dx: f32, dy: f32) -> bool {
        self.recompute_layout();
        if let Some((node_id, rel_x, rel_y)) = self
            .last_layout
            .hit_test_vector_canvas(&self.mounted.tree, x, y)
        {
            self.dispatch_ui_event(UiEvent::CanvasWheel {
                node_id,
                rel_x,
                rel_y,
                delta_x: dx,
                delta_y: dy,
            });
            return true;
        }
        let Some(sid) = self
            .last_layout
            .hit_test_scroll_container(&self.mounted.tree, x, y)
        else {
            return false;
        };
        let max_x = self.last_layout.scroll_max_x.get(&sid).copied().unwrap_or(0.0);
        let max_y = self.last_layout.scroll_max_y.get(&sid).copied().unwrap_or(0.0);
        if let Some(ev) = self.mounted.tree.apply_scroll_2d(sid, dx, dy, max_x, max_y) {
            self.dispatch_ui_event(ev);
        } else {
            self.recompute_layout();
        }
        true
    }

    /// Types plain Unicode text into the focused text widget.
    pub fn type_text(&mut self, text: &str) {
        if let Some(ev) = self.mounted.tree.handle_text_input(text) {
            self.dispatch_ui_event(ev);
        } else {
            self.recompute_layout();
        }
    }

    /// Presses a key chord, resolving KeyMap shortcuts, clipboard C/X/V, navigation, and text editing!
    pub fn press_key(&mut self, key: KeyCode, mods: Modifiers) {
        // 1. Check app KeyMap first (unless plain typing key inside focused text editor without command modifier)
        let scope = self.mounted.app.active_shortcut_scope();
        let chord = KeyChord::new(mods, key);
        if (!self.mounted.tree.has_text_focus() || mods.any_command() || matches!(key, KeyCode::Escape | KeyCode::F(_)))
            && let Some(cmd_id) = self.mounted.app.keymap().resolve(chord, scope)
        {
            self.dispatch_ui_event(UiEvent::KeyShortcut {
                command_id: cmd_id.to_string(),
            });
            return;
        }

        // 2. Built-in clipboard copy/cut/paste when a text widget is focused
        if self.mounted.tree.has_text_focus() && mods.any_command() {
            match key {
                KeyCode::Char('c') => {
                    if let Some(txt) = self.mounted.tree.copy_focused_selection() {
                        let _ = self.clipboard.set_text(&txt);
                    }
                    return;
                }
                KeyCode::Char('x') => {
                    if let Some((txt, ev)) = self.mounted.tree.cut_focused_selection() {
                        let _ = self.clipboard.set_text(&txt);
                        self.dispatch_ui_event(ev);
                    }
                    return;
                }
                KeyCode::Char('v') => {
                    if let Ok(clip) = self.clipboard.get_text()
                        && let Some(ev) = self
                            .mounted
                            .tree
                            .handle_edit_key(key, mods, Some(clip.as_str()))
                    {
                        self.dispatch_ui_event(ev);
                    }
                    self.recompute_layout();
                    return;
                }
                _ => {}
            }
        }

        // 2.5 Enterprise Table keyboard grid navigation & inline cell edit keys
        if let Some(fid) = self.mounted.tree.focused_node
            && self
                .mounted
                .tree
                .get(fid)
                .is_some_and(|n| matches!(n.kind, UiNodeKind::Table { .. }))
            && !matches!(key, KeyCode::Tab)
        {
            let body_h = self
                .last_layout
                .rects
                .get(&fid)
                .map_or(180.0, |r| (r.h - 32.0).max(28.0));
            let evs = self
                .mounted
                .tree
                .handle_table_grid_key(fid, key, mods, body_h);
            if evs.is_empty() {
                self.recompute_layout();
            } else {
                for e in evs {
                    self.dispatch_ui_event(e);
                }
            }
            return;
        }

        // 3. Structural navigation & editing keys
        let ev = match key {
            KeyCode::Tab => {
                self.mounted.tree.focus_next(mods.shift);
                None
            }
            KeyCode::Enter => self.mounted.tree.activate_focused(),
            KeyCode::Space if !self.mounted.tree.has_text_focus() => {
                self.mounted.tree.activate_focused()
            }
            KeyCode::Space => self.mounted.tree.handle_text_input(" "),
            KeyCode::Escape => self.mounted.tree.close_topmost_modal(),
            KeyCode::ArrowLeft | KeyCode::ArrowRight if !self.mounted.tree.has_text_focus() => {
                let dir = if key == KeyCode::ArrowLeft { -1 } else { 1 };
                self.mounted.tree.nudge_focused(dir)
            }
            _ => self.mounted.tree.handle_edit_key(key, mods, None),
        };
        if let Some(e) = ev {
            self.dispatch_ui_event(e);
        } else {
            self.recompute_layout();
        }
    }

    /// Feeds an OS IME preedit event into the focused pure-vector text buffer.
    pub fn ime_preedit(&mut self, text: impl Into<String>, cursor_range: Option<(usize, usize)>) {
        if let Some(ev) = self
            .mounted
            .tree
            .handle_ime_preedit(text.into(), cursor_range)
        {
            self.dispatch_ui_event(ev);
        } else {
            self.recompute_layout();
        }
    }

    /// Commits an OS IME string into the focused pure-vector text buffer.
    pub fn ime_commit(&mut self, text: &str) {
        if let Some(ev) = self.mounted.tree.handle_ime_commit(text) {
            self.dispatch_ui_event(ev);
        } else {
            self.recompute_layout();
        }
    }

    /// Simulates dropping external files onto the application window.
    pub fn drop_files(&mut self, paths: Vec<String>) {
        self.dispatch_ui_event(UiEvent::FilesDropped { paths });
    }

    /// Simulates a window close request and returns the app's [`CloseDecision`].
    pub fn request_close(&mut self) -> CloseDecision {
        self.mounted.app.on_close_requested()
    }

    /// Advances the deterministic virtual clock by `delta` and fires all due timers!
    pub fn advance_time(&mut self, delta: Duration) {
        self.clock.advance(delta);
        let now = self.clock.now_ms();
        self.mounted.now_ms = now;
        let fired = self.timers.poll_due(now);
        for (timer_id, _tag) in fired {
            if let Some(cb) = self.timer_callbacks.remove(&timer_id) {
                let msg = cb();
                self.send(msg);
            }
        }
        self.mounted.refresh_view();
        self.recompute_layout();
    }

    /// Renders a solid pure-vector frame.
    pub fn render_solid(&mut self) -> RenderFrame {
        self.recompute_layout();
        let w = self.mounted.viewport_w.round().clamp(1.0, 8192.0) as u16;
        let h = self.mounted.viewport_h.round().clamp(1.0, 8192.0) as u16;
        self.renderer
            .render_with_mode(&self.mounted.tree, &self.last_layout, w, h, RenderMode::Solid)
    }

    /// Renders a pure-vector wireframe inspection frame (`DIR-05`).
    pub fn render_wireframe(&mut self) -> RenderFrame {
        let prev_wf = self.mounted.wireframe;
        if !prev_wf {
            self.mounted.wireframe = true;
            self.mounted.refresh_view();
        }
        self.recompute_layout();
        let w = self.mounted.viewport_w.round().clamp(1.0, 8192.0) as u16;
        let h = self.mounted.viewport_h.round().clamp(1.0, 8192.0) as u16;
        let frame = self.renderer.render_with_mode(
            &self.mounted.tree,
            &self.last_layout,
            w,
            h,
            RenderMode::Wireframe,
        );
        if !prev_wf {
            self.mounted.wireframe = false;
            self.mounted.refresh_view();
            self.recompute_layout();
        }
        frame
    }

    /// Runs mathematical UX equation audit (overlap, WCAG 2.2 AA touch targets, WCAG 2.1 AA contrast, viewport bounds).
    pub fn audit_ux(&mut self) -> UxAuditReport {
        self.recompute_layout();
        self.last_layout.audit_ux_equations(&self.mounted.tree)
    }

    /// Builds a validated `accesskit::TreeUpdate` covering every visible widget.
    pub fn build_a11y(&mut self) -> TreeUpdate {
        self.recompute_layout();
        build_accesskit_tree_update(&self.mounted.tree, &self.last_layout)
    }

    /// Lowers the live `UiTree` into a Tier-0 `vux-math` pure-vector scene (`0 <text>`, `0 <image>`).
    pub fn lower_tier0(&mut self) -> Tier0VectorScene {
        self.recompute_layout();
        lower_ui_tree_to_tier0(&self.mounted.tree, &self.last_layout)
    }

    /// Exports a standalone pure-vector SVG document (`0 <text>`, `0 <image>`).
    pub fn export_tier0_svg(&mut self, wireframe: bool) -> String {
        self.lower_tier0().to_pure_vector_svg(wireframe)
    }

    fn process_commands(&mut self, mut queue: CommandQueue<A::Message>) {
        // Bounded breadth-first drain so chained messages terminate deterministically
        for _ in 0..32 {
            let batch = queue.drain();
            if batch.is_empty() {
                break;
            }
            for cmd in batch {
                match cmd {
                    Command::None => {}
                    Command::Message(m) => {
                        self.mounted.dispatch_message(m, &mut queue);
                    }
                    Command::Window(wc) => {
                        match &wc {
                            WindowCommand::SetTitle(t) => self.title = t.clone(),
                            WindowCommand::SetWireframe(wf) => {
                                self.mounted.wireframe = *wf;
                                self.renderer.set_render_mode(if *wf {
                                    RenderMode::Wireframe
                                } else {
                                    RenderMode::Solid
                                });
                            }
                            _ => {}
                        }
                        self.window_commands.push(wc);
                    }
                    Command::SetFocusKey(key) => {
                        if let Some(nid) = self.mounted.tree.find_by_key(&key) {
                            self.mounted.tree.set_focus(nid);
                        }
                    }
                    Command::ClipboardSet(txt) => {
                        let _ = self.clipboard.set_text(&txt);
                    }
                    Command::ClipboardGet(cb) => {
                        let res = self.clipboard.get_text();
                        let msg = cb(res);
                        self.mounted.dispatch_message(msg, &mut queue);
                    }
                    Command::TimerOnce {
                        delay,
                        tag,
                        on_fire,
                    } => {
                        let id = self.timers.schedule_once(self.clock.now_ms(), delay, tag);
                        self.timer_callbacks.insert(id, on_fire);
                    }
                    Command::SpawnBlocking { work } => {
                        let msg = work();
                        self.mounted.dispatch_message(msg, &mut queue);
                    }
                    Command::Http {
                        request,
                        on_response,
                    } => {
                        let res = self.http.send(&request);
                        let msg = on_response(res);
                        self.mounted.dispatch_message(msg, &mut queue);
                    }
                    Command::SseStream { request, on_event } => {
                        let mut delivered = Vec::new();
                        let _ = self.http.stream_sse(&request, |ev| {
                            if let Some(m) = on_event(ev) {
                                delivered.push(m);
                            }
                            true
                        });
                        for m in delivered {
                            self.mounted.dispatch_message(m, &mut queue);
                        }
                    }
                }
            }
        }
    }
}
