//! Full KDE Plasma / Windows 11-Class Pure-Vector Window Manager & Desktop Shell (`wm.rs`).
//!
//! Features:
//! - 4 Virtual Workspaces (`1..4`), Start Menu with live instant search & power actions
//! - Desktop Icons (click / double-click), Right-click Context Menu, Calendar Popup, Toast notifications
//! - Floating + Edge-Snap Window Manager (Drag, Left/Right/Top Snap, Resize grip, Min/Max/Close, Alt+Tab)
//! - Exact reverse painter's-order Hit-Zone Registry (zero render/hit-test drift!)
//! - Full keyboard routing (global shortcuts + focused app input + clipboard Ctrl+C/V)

use std::path::PathBuf;

use crate::apps::{
    AppInstance, BrowserState, CalcState, DrawTool, EditorState, FilesState, SettingsState,
    StudioState, SysMonState, TerminalAction, TerminalState, VectorShape, default_home_dir,
};
use crate::compositor::VectorIcon;
use crate::fbdev::SystemTelemetry;
use crate::input::{InputMsg, KeyMods, MouseButton, RawInputEvent, keycode_to_char};
use crate::theme::ThemeKind;

/// Unique window identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub u32);

/// Virtual workspace index (`0..=3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorkspaceId(pub u8);

impl WorkspaceId {
    pub const COUNT: u8 = 4;
}

/// Canonical application kinds available from Desktop Icons, Start Menu, and Taskbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppKind {
    Terminal,
    Files,
    Editor,
    Browser,
    SysMon,
    Calc,
    Studio,
    Settings,
}

impl AppKind {
    pub const ALL: [Self; 8] = [
        Self::Terminal,
        Self::Files,
        Self::Editor,
        Self::Browser,
        Self::SysMon,
        Self::Calc,
        Self::Studio,
        Self::Settings,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Terminal => "VUX Terminal",
            Self::Files => "VUX Files",
            Self::Editor => "VUX Editor",
            Self::Browser => "VUX Browser",
            Self::SysMon => "System Monitor",
            Self::Calc => "Calculator",
            Self::Studio => "Vector Studio",
            Self::Settings => "Settings",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Terminal => "Terminal",
            Self::Files => "Files",
            Self::Editor => "Editor",
            Self::Browser => "Browser",
            Self::SysMon => "Monitor",
            Self::Calc => "Calc",
            Self::Studio => "Studio",
            Self::Settings => "Settings",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Terminal => "Interactive Linux Bash Shell",
            Self::Files => "Browse & Manage Filesystem",
            Self::Editor => "Code & Text Editor (Save to Disk)",
            Self::Browser => "Pure-Vector HTML5 / SVG Web Browser",
            Self::SysMon => "Live CPU/RAM Telemetry & Processes",
            Self::Calc => "Analytical Scientific Calculator",
            Self::Studio => "Vector Drawing & SVG Export",
            Self::Settings => "Themes, Network, Display & Power",
        }
    }

    pub const fn icon(self) -> VectorIcon {
        match self {
            Self::Terminal => VectorIcon::Terminal,
            Self::Files => VectorIcon::Folder,
            Self::Editor => VectorIcon::Code,
            Self::Browser => VectorIcon::Globe,
            Self::SysMon => VectorIcon::Cpu,
            Self::Calc => VectorIcon::Calc,
            Self::Studio => VectorIcon::Palette,
            Self::Settings => VectorIcon::Settings,
        }
    }
}

/// Screen-space rectangle for exact hit-testing.
#[derive(Debug, Clone, Copy)]
pub struct HitRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl HitRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// Exact interactive action bound to a rendered pure-vector widget.
#[derive(Debug, Clone)]
pub enum HitAction {
    // Desktop & Shell chrome
    DesktopIcon(AppKind),
    ToggleStartMenu,
    ToggleCalendar,
    ToggleWireframe,
    SwitchWorkspace(u8),
    TaskbarWindow(WindowId),
    LaunchApp(AppKind),
    PowerReboot,
    PowerShutdown,
    ContextNewTerminal,
    ContextNewNote,
    ContextOpenFiles,
    ContextOpenSettings,
    ContextToggleWireframe,
    ContextRefresh,

    // Window chrome
    WindowBody(WindowId),
    WindowTitleDrag(WindowId),
    WindowMinimize(WindowId),
    WindowMaximize(WindowId),
    WindowClose(WindowId),
    WindowResize(WindowId),

    // Files app
    FilesPlace(WindowId, PathBuf),
    FilesUp(WindowId),
    FilesRefresh(WindowId),
    FilesNewFile(WindowId),
    FilesNewFolder(WindowId),
    FilesDelete(WindowId),
    FilesRow(WindowId, usize),

    // Editor app
    EditorSave(WindowId),
    EditorNew(WindowId),
    EditorLineClick(WindowId, usize),

    // Browser app
    BrowserBack(WindowId),
    BrowserForward(WindowId),
    BrowserReload(WindowId),
    BrowserUrlFocus(WindowId),
    BrowserGo(WindowId),
    BrowserBookmark(WindowId, String),
    BrowserLink(WindowId, String),
    BrowserTogglePaper(WindowId),
    BrowserFormFocus(WindowId, usize),
    BrowserFormSubmit(WindowId, usize),
    BrowserVideoTogglePause(WindowId),
    BrowserVideoReplay(WindowId),

    // SysMon app
    SysMonSelectPid(WindowId, u32),
    SysMonKillSelected(WindowId),

    // Calc app
    CalcButton(WindowId, String),

    // Studio app
    StudioTool(WindowId, DrawTool),
    StudioColor(WindowId, usize),
    StudioUndo(WindowId),
    StudioClear(WindowId),
    StudioToggleNodes(WindowId),
    StudioExportSvg(WindowId),
    StudioCanvas(WindowId, HitRect),

    // Settings app
    SettingsTheme(ThemeKind),
    SettingsToggleGrid,
    SettingsToggleWireframe,
    SettingsRenewDhcp(WindowId),
    SettingsScreenshot,
}

/// Active interactive mouse drag operation.
#[derive(Debug, Clone)]
pub enum DragOp {
    MoveWindow {
        id: WindowId,
        off_x: f32,
        off_y: f32,
    },
    ResizeWindow {
        id: WindowId,
        start_w: f32,
        start_h: f32,
        start_x: f32,
        start_y: f32,
    },
    StudioDraw {
        id: WindowId,
        canvas_rect: HitRect,
    },
}

/// Floating/tiled pure-vector window instance.
#[derive(Debug, Clone)]
pub struct VectorWindow {
    pub id: WindowId,
    pub kind: AppKind,
    pub title: String,
    pub workspace: WorkspaceId,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub minimized: bool,
    pub maximized: bool,
    pub restore_rect: Option<(f32, f32, f32, f32)>,
    pub app: AppInstance,
}

/// Transient toast notification shown in the top-right corner.
#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub ttl_sec: f32,
}

/// Complete live VectorUX OS 2.0 Desktop state.
pub struct DesktopState {
    pub width: u32,
    pub height: u32,
    pub theme: ThemeKind,
    pub wireframe: bool,
    pub show_grid: bool,
    pub active_workspace: WorkspaceId,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub left_down: bool,
    pub mods: KeyMods,

    pub windows: Vec<VectorWindow>,
    pub next_window_id: u32,
    pub drag: Option<DragOp>,
    pub snap_preview: Option<HitRect>,

    pub start_menu_open: bool,
    pub start_search: String,
    pub calendar_open: bool,
    pub context_menu: Option<(f32, f32)>,
    pub alt_tab_open: bool,
    pub alt_tab_idx: usize,

    pub last_click_time: f64,
    pub last_click_pos: (f32, f32),
    pub selected_desktop_icon: Option<AppKind>,

    pub clipboard: String,
    pub toasts: Vec<Toast>,
    pub telemetry: SystemTelemetry,

    /// Populated by `ui::render_desktop` in back-to-front painter's order.
    pub hit_zones: Vec<(HitRect, HitAction)>,

    pub time_sec: f64,
    pub frame_count: u64,
    pub dirty_full: bool,
    pub request_screenshot: bool,
    pub should_quit: bool,
}

impl DesktopState {
    pub const TASKBAR_H: f32 = 46.0;
    pub const TITLEBAR_H: f32 = 32.0;

    /// Constructs the rich default VectorUX OS 2.0 desktop session.
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.clamp(640, 7680);
        let h = height.clamp(480, 4320);
        let telemetry = SystemTelemetry::default();
        let mut state = Self {
            width: w,
            height: h,
            theme: ThemeKind::AnalyticalMidnight,
            wireframe: false,
            show_grid: true,
            active_workspace: WorkspaceId(0),
            cursor_x: (w as f32) * 0.50,
            cursor_y: (h as f32) * 0.48,
            left_down: false,
            mods: KeyMods::default(),
            windows: Vec::new(),
            next_window_id: 1,
            drag: None,
            snap_preview: None,
            start_menu_open: false,
            start_search: String::new(),
            calendar_open: false,
            context_menu: None,
            alt_tab_open: false,
            alt_tab_idx: 0,
            last_click_time: -10.0,
            last_click_pos: (0.0, 0.0),
            selected_desktop_icon: None,
            clipboard: String::new(),
            toasts: vec![Toast {
                message: "VectorUX OS 2.0 Ready  |  Super: Start Menu  |  F2: Wireframe".to_string(),
                ttl_sec: 7.0,
            }],
            telemetry,
            hit_zones: Vec::with_capacity(256),
            time_sec: 0.0,
            frame_count: 0,
            dirty_full: true,
            request_screenshot: false,
            should_quit: false,
        };

        // Open 3 immediately useful interactive windows arranged cleanly inside [0..wf, 0..work_h]!
        let wf = w as f32;
        let hf = h as f32;
        let work_h = hf - Self::TASKBAR_H;

        if wf < 960.0 || work_h < 500.0 {
            // Compact layout (e.g., 640x480): neatly cascaded strictly inside work area!
            let left_x = 96.0_f32.min((wf - 340.0).max(8.0));
            let win_w = (wf - left_x - 36.0).clamp(240.0, 480.0);
            let win_h = (work_h - 48.0).clamp(200.0, 360.0);
            state.spawn_window_rect(AppKind::SysMon, left_x, 12.0, win_w, win_h);
            state.spawn_window_rect(AppKind::Files, left_x + 14.0, 24.0, win_w, win_h);
            state.spawn_window_rect(AppKind::Terminal, left_x + 28.0, 36.0, win_w, win_h);
        } else {
            // 1. Live System Monitor (top-left, right of desktop icon column)
            let left_x = 112.0;
            let left_w = ((wf - 144.0) * 0.44).clamp(360.0, 520.0);
            let top_h = ((work_h - 48.0) * 0.47).clamp(220.0, 340.0);
            state.spawn_window_rect(AppKind::SysMon, left_x, 18.0, left_w, top_h);

            // 2. Live File Manager (bottom-left)
            let bot_y = 18.0 + top_h + 14.0;
            let bot_h = (work_h - bot_y - 16.0).max(200.0);
            state.spawn_window_rect(AppKind::Files, left_x, bot_y, left_w, bot_h);

            // 3. Live Interactive Terminal (right half, focused!)
            let right_x = left_x + left_w + 16.0;
            let right_w = (wf - right_x - 18.0).max(340.0);
            let right_h = (work_h - 34.0).max(360.0);
            state.spawn_window_rect(AppKind::Terminal, right_x, 18.0, right_w, right_h);
        }

        state
    }

    pub fn push_toast(&mut self, msg: impl Into<String>) {
        self.toasts.push(Toast {
            message: msg.into(),
            ttl_sec: 4.5,
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        self.dirty_full = true;
    }

    pub fn spawn_app(&mut self, kind: AppKind) -> WindowId {
        let work_h = self.height as f32 - Self::TASKBAR_H;
        let (dw, dh): (f32, f32) = match kind {
            AppKind::Terminal => (620.0, 420.0),
            AppKind::Files => (600.0, 420.0),
            AppKind::Editor => (660.0, 460.0),
            AppKind::Browser => (740.0, 500.0),
            AppKind::SysMon => (560.0, 430.0),
            AppKind::Calc => (340.0, 430.0),
            AppKind::Studio => (680.0, 460.0),
            AppKind::Settings => (580.0, 420.0),
        };
        let w = dw.min((self.width as f32) - 48.0);
        let h = dh.min(work_h - 36.0);
        let cascade = ((self.windows.len() % 7) as f32) * 28.0;
        let x = (130.0 + cascade).min((self.width as f32 - w - 16.0).max(16.0));
        let y = (36.0 + cascade).min((work_h - h - 16.0).max(16.0));
        self.spawn_window_rect(kind, x, y, w, h)
    }

    pub fn spawn_window_rect(
        &mut self,
        kind: AppKind,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) -> WindowId {
        let id = WindowId(self.next_window_id);
        self.next_window_id = self.next_window_id.saturating_add(1);
        let app = match kind {
            AppKind::Terminal => AppInstance::Terminal(TerminalState::default()),
            AppKind::Files => AppInstance::Files(FilesState::default()),
            AppKind::Editor => AppInstance::Editor(EditorState::default()),
            AppKind::Browser => AppInstance::Browser(BrowserState::default()),
            AppKind::SysMon => AppInstance::SysMon(SysMonState::default()),
            AppKind::Calc => AppInstance::Calc(CalcState::default()),
            AppKind::Studio => AppInstance::Studio(StudioState::default()),
            AppKind::Settings => AppInstance::Settings(SettingsState::default()),
        };
        self.windows.push(VectorWindow {
            id,
            kind,
            title: kind.name().to_string(),
            workspace: self.active_workspace,
            x,
            y,
            w,
            h,
            minimized: false,
            maximized: false,
            restore_rect: None,
            app,
        });
        self.dirty_full = true;
        id
    }

    pub fn open_in_editor(&mut self, path: PathBuf) {
        let id = self.spawn_app(AppKind::Editor);
        if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("file")
                .to_string();
            win.title = format!("VUX Editor — {fname}");
            win.app = AppInstance::Editor(EditorState::open_file(path));
        }
        self.dirty_full = true;
    }

    pub fn open_in_browser(&mut self, url: String) {
        let id = self.spawn_app(AppKind::Browser);
        if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
            && let AppInstance::Browser(ref mut br) = win.app
        {
            br.navigate(&url, true);
        }
        self.dirty_full = true;
    }

    /// Raises `id` to the front of the Z-stack and un-minimizes it.
    pub fn focus_window(&mut self, id: WindowId) {
        if let Some(pos) = self.windows.iter().position(|w| w.id == id) {
            let mut win = self.windows.remove(pos);
            win.minimized = false;
            self.active_workspace = win.workspace;
            self.windows.push(win);
            self.dirty_full = true;
        }
    }

    pub fn toggle_maximize(&mut self, id: WindowId) {
        let work_w = self.width as f32;
        let work_h = self.height as f32 - Self::TASKBAR_H;
        if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
            if win.maximized {
                if let Some((rx, ry, rw, rh)) = win.restore_rect.take() {
                    win.x = rx;
                    win.y = ry;
                    win.w = rw;
                    win.h = rh;
                }
                win.maximized = false;
            } else {
                win.restore_rect = Some((win.x, win.y, win.w, win.h));
                win.x = 0.0;
                win.y = 0.0;
                win.w = work_w;
                win.h = work_h;
                win.maximized = true;
            }
            self.dirty_full = true;
        }
    }

    pub fn snap_window(&mut self, id: WindowId, side: i8) {
        let work_w = self.width as f32;
        let work_h = self.height as f32 - Self::TASKBAR_H;
        if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
            if win.restore_rect.is_none() {
                win.restore_rect = Some((win.x, win.y, win.w, win.h));
            }
            win.maximized = side == 0;
            match side {
                -1 => {
                    win.x = 0.0;
                    win.y = 0.0;
                    win.w = work_w * 0.5;
                    win.h = work_h;
                }
                1 => {
                    win.x = work_w * 0.5;
                    win.y = 0.0;
                    win.w = work_w * 0.5;
                    win.h = work_h;
                }
                _ => {
                    win.x = 0.0;
                    win.y = 0.0;
                    win.w = work_w;
                    win.h = work_h;
                }
            }
            self.dirty_full = true;
        }
    }

    pub fn close_window(&mut self, id: WindowId) {
        self.windows.retain(|w| w.id != id);
        self.dirty_full = true;
    }

    pub fn focused_window_id(&self) -> Option<WindowId> {
        self.windows
            .iter()
            .rev()
            .find(|w| w.workspace == self.active_workspace && !w.minimized)
            .map(|w| w.id)
    }

    /// Processes a live `InputMsg` from Linux `evdev` or automated test script.
    /// Returns `true` if full desktop needs recompositing (cursor-only moves return `false` for <0.3ms fast path!).
    pub fn handle_input(&mut self, msg: InputMsg) -> bool {
        match msg {
            InputMsg::MouseMoveRel { dx, dy } => {
                self.cursor_x = (self.cursor_x + dx as f32).clamp(0.0, (self.width - 1) as f32);
                self.cursor_y = (self.cursor_y + dy as f32).clamp(0.0, (self.height - 1) as f32);
                self.update_drag()
            }
            InputMsg::MouseMoveAbs { norm_x, norm_y } => {
                if !norm_x.is_finite() || !norm_y.is_finite() {
                    return false;
                }
                self.cursor_x = (norm_x * (self.width - 1) as f32).clamp(0.0, (self.width - 1) as f32);
                self.cursor_y = (norm_y * (self.height - 1) as f32).clamp(0.0, (self.height - 1) as f32);
                self.update_drag()
            }
            InputMsg::MouseButton { button, pressed } => {
                match button {
                    MouseButton::Left => {
                        self.left_down = pressed;
                        if pressed {
                            self.handle_left_down();
                        } else {
                            self.handle_left_up();
                        }
                    }
                    MouseButton::Right if pressed => {
                        self.start_menu_open = false;
                        self.calendar_open = false;
                        let mx = self.cursor_x.min((self.width as f32 - 220.0).max(8.0));
                        let my = self
                            .cursor_y
                            .min((self.height as f32 - Self::TASKBAR_H - 190.0).max(8.0));
                        self.context_menu = Some((mx, my));
                        self.dirty_full = true;
                    }
                    _ => {}
                }
                self.dirty_full
            }
            InputMsg::MouseWheel { delta } => {
                self.handle_wheel(delta);
                self.dirty_full
            }
            InputMsg::Key {
                code,
                pressed,
                repeat: _,
            } => {
                self.handle_key(code, pressed);
                self.dirty_full
            }
        }
    }

    /// Periodic tick for toasts & async background HTTP browser fetches.
    pub fn tick(&mut self, dt_sec: f32) {
        self.time_sec += dt_sec as f64;
        let mut changed = false;
        for t in &mut self.toasts {
            t.ttl_sec -= dt_sec;
        }
        let before = self.toasts.len();
        self.toasts.retain(|t| t.ttl_sec > 0.0);
        if self.toasts.len() != before {
            changed = true;
        }
        if self.poll_background_tasks() {
            changed = true;
        }
        if changed {
            self.dirty_full = true;
        }
    }

    /// Polls non-blocking background HTTP fetch channels in all open Browser windows.
    pub fn poll_background_tasks(&mut self) -> bool {
        let mut any = false;
        for win in &mut self.windows {
            if let AppInstance::Browser(ref mut br) = win.app
                && br.poll_fetch()
            {
                let short_t: String = br.title.chars().take(36).collect();
                win.title = format!("VUX Browser — {short_t}");
                any = true;
            }
        }
        if any {
            self.dirty_full = true;
        }
        any
    }

    fn update_drag(&mut self) -> bool {
        let Some(drag) = self.drag.clone() else {
            return false;
        };
        let work_w = self.width as f32;
        let work_h = self.height as f32 - Self::TASKBAR_H;
        match drag {
            DragOp::MoveWindow { id, off_x, off_y } => {
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                    if win.maximized {
                        if let Some((_, _, rw, rh)) = win.restore_rect.take() {
                            win.w = rw;
                            win.h = rh;
                        }
                        win.maximized = false;
                    }
                    let min_x = -win.w + 80.0;
                    let max_x = (work_w - 80.0).max(min_x);
                    let max_y = (work_h - 32.0).max(0.0);
                    win.x = (self.cursor_x - off_x).clamp(min_x, max_x);
                    win.y = (self.cursor_y - off_y).clamp(0.0, max_y);
                }
                // Windows 11 / KDE Snap preview at screen edges
                if self.cursor_x <= 8.0 {
                    self.snap_preview = Some(HitRect::new(0.0, 0.0, work_w * 0.5, work_h));
                } else if self.cursor_x >= work_w - 8.0 {
                    self.snap_preview =
                        Some(HitRect::new(work_w * 0.5, 0.0, work_w * 0.5, work_h));
                } else if self.cursor_y <= 6.0 {
                    self.snap_preview = Some(HitRect::new(0.0, 0.0, work_w, work_h));
                } else {
                    self.snap_preview = None;
                }
                self.dirty_full = true;
                true
            }
            DragOp::ResizeWindow {
                id,
                start_w,
                start_h,
                start_x,
                start_y,
            } => {
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                    win.maximized = false;
                    let max_rw = work_w.max(300.0);
                    let max_rh = work_h.max(220.0);
                    win.w = (start_w + (self.cursor_x - start_x)).clamp(300.0, max_rw);
                    win.h = (start_h + (self.cursor_y - start_y)).clamp(220.0, max_rh);
                }
                self.dirty_full = true;
                true
            }
            DragOp::StudioDraw { id, canvas_rect } => {
                let lx = (self.cursor_x - canvas_rect.x).clamp(0.0, canvas_rect.w.max(0.0));
                let ly = (self.cursor_y - canvas_rect.y).clamp(0.0, canvas_rect.h.max(0.0));
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Studio(ref mut st) = win.app
                {
                    st.drag_cur = Some((lx, ly));
                    if st.tool == DrawTool::Freehand {
                        st.active_poly.push((lx, ly));
                    }
                }
                self.dirty_full = true;
                true
            }
        }
    }

    fn handle_left_up(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        match drag {
            DragOp::MoveWindow { id, .. } => {
                let work_w = self.width as f32;
                if self.cursor_x <= 8.0 {
                    self.snap_window(id, -1);
                } else if self.cursor_x >= work_w - 8.0 {
                    self.snap_window(id, 1);
                } else if self.cursor_y <= 6.0 {
                    self.snap_window(id, 0);
                }
                self.snap_preview = None;
                self.dirty_full = true;
            }
            DragOp::ResizeWindow { .. } => {
                self.dirty_full = true;
            }
            DragOp::StudioDraw { id, .. } => {
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Studio(ref mut st) = win.app
                {
                    let col = st.active_color();
                    let sw = st.stroke_w;
                    if st.tool == DrawTool::Freehand {
                        let pts = std::mem::take(&mut st.active_poly);
                        if pts.len() >= 2 {
                            st.shapes.push(VectorShape::Polyline {
                                pts,
                                col,
                                stroke: sw,
                            });
                        }
                    } else if let (Some((x0, y0)), Some((x1, y1))) = (st.drag_start, st.drag_cur) {
                        match st.tool {
                            DrawTool::Line => st.shapes.push(VectorShape::Line {
                                x0,
                                y0,
                                x1,
                                y1,
                                col,
                                w: sw,
                            }),
                            DrawTool::Rect => st.shapes.push(VectorShape::Rect {
                                x: x0.min(x1),
                                y: y0.min(y1),
                                w: (x1 - x0).abs().max(4.0),
                                h: (y1 - y0).abs().max(4.0),
                                col,
                                stroke: sw,
                            }),
                            DrawTool::Circle => {
                                let r = (x1 - x0).hypot(y1 - y0).max(4.0);
                                st.shapes.push(VectorShape::Circle {
                                    cx: x0,
                                    cy: y0,
                                    r,
                                    col,
                                    stroke: sw,
                                });
                            }
                            DrawTool::Freehand => {}
                        }
                    }
                    st.drag_start = None;
                    st.drag_cur = None;
                    st.status_msg = format!("{} analytical vector shapes", st.shapes.len());
                }
                self.dirty_full = true;
            }
        }
    }

    fn handle_left_down(&mut self) {
        let cx = self.cursor_x;
        let cy = self.cursor_y;
        let is_double = (self.time_sec - self.last_click_time) < 0.42
            && (cx - self.last_click_pos.0).abs() < 12.0
            && (cy - self.last_click_pos.1).abs() < 12.0;
        self.last_click_time = self.time_sec;
        self.last_click_pos = (cx, cy);

        // Scan top-most hit zone first (reverse painter's order)
        let hit = self
            .hit_zones
            .iter()
            .rev()
            .find(|(r, _)| r.contains(cx, cy))
            .map(|(_, a)| a.clone());

        // Close transient menus unless clicking inside them
        let clicked_start = matches!(
            hit,
            Some(HitAction::ToggleStartMenu | HitAction::LaunchApp(_) | HitAction::PowerReboot | HitAction::PowerShutdown)
        );
        let clicked_cal = matches!(hit, Some(HitAction::ToggleCalendar));
        let clicked_ctx = matches!(
            hit,
            Some(
                HitAction::ContextNewTerminal
                    | HitAction::ContextNewNote
                    | HitAction::ContextOpenFiles
                    | HitAction::ContextOpenSettings
                    | HitAction::ContextToggleWireframe
                    | HitAction::ContextRefresh
            )
        );
        if !clicked_start && self.start_menu_open {
            self.start_menu_open = false;
            self.dirty_full = true;
        }
        if !clicked_cal && self.calendar_open {
            self.calendar_open = false;
            self.dirty_full = true;
        }
        if !clicked_ctx && self.context_menu.is_some() {
            self.context_menu = None;
            self.dirty_full = true;
        }

        let Some(action) = hit else {
            self.selected_desktop_icon = None;
            self.dirty_full = true;
            return;
        };

        self.execute_hit_action(action, is_double);
    }

    fn execute_hit_action(&mut self, action: HitAction, is_double: bool) {
        match action {
            HitAction::DesktopIcon(kind) => {
                if self.selected_desktop_icon == Some(kind) || is_double {
                    self.spawn_app(kind);
                    self.selected_desktop_icon = None;
                } else {
                    self.selected_desktop_icon = Some(kind);
                }
                self.dirty_full = true;
            }
            HitAction::ToggleStartMenu => {
                self.start_menu_open = !self.start_menu_open;
                self.start_search.clear();
                self.calendar_open = false;
                self.context_menu = None;
                self.dirty_full = true;
            }
            HitAction::ToggleCalendar => {
                self.calendar_open = !self.calendar_open;
                self.start_menu_open = false;
                self.dirty_full = true;
            }
            HitAction::ToggleWireframe => {
                self.wireframe = !self.wireframe;
                self.push_toast(if self.wireframe {
                    "Wireframe / X-Ray Mode: ON (F2)"
                } else {
                    "Wireframe / X-Ray Mode: OFF (F2)"
                });
            }
            HitAction::SwitchWorkspace(ws) => {
                self.active_workspace = WorkspaceId(ws % WorkspaceId::COUNT);
                self.dirty_full = true;
            }
            HitAction::TaskbarWindow(id) => {
                let is_top = self.focused_window_id() == Some(id);
                if is_top {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
                        w.minimized = true;
                    }
                    self.dirty_full = true;
                } else {
                    self.focus_window(id);
                }
            }
            HitAction::LaunchApp(kind) => {
                self.start_menu_open = false;
                self.start_search.clear();
                self.spawn_app(kind);
            }
            HitAction::PowerReboot => {
                self.start_menu_open = false;
                let mut s = SettingsState::default();
                s.system_power(true);
                self.push_toast(s.status_msg);
            }
            HitAction::PowerShutdown => {
                self.start_menu_open = false;
                let mut s = SettingsState::default();
                s.system_power(false);
                self.push_toast(s.status_msg);
            }
            HitAction::ContextNewTerminal => {
                self.context_menu = None;
                self.spawn_app(AppKind::Terminal);
            }
            HitAction::ContextNewNote => {
                self.context_menu = None;
                self.spawn_app(AppKind::Editor);
            }
            HitAction::ContextOpenFiles => {
                self.context_menu = None;
                self.spawn_app(AppKind::Files);
            }
            HitAction::ContextOpenSettings => {
                self.context_menu = None;
                self.spawn_app(AppKind::Settings);
            }
            HitAction::ContextToggleWireframe => {
                self.context_menu = None;
                self.wireframe = !self.wireframe;
                self.dirty_full = true;
            }
            HitAction::ContextRefresh => {
                self.context_menu = None;
                self.telemetry.refresh();
                self.push_toast("Desktop refreshed");
            }
            HitAction::WindowBody(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    br.url_focused = false;
                }
            }
            HitAction::WindowTitleDrag(id) => {
                self.focus_window(id);
                if is_double {
                    self.toggle_maximize(id);
                } else if let Some(win) = self.windows.iter().find(|w| w.id == id) {
                    self.drag = Some(DragOp::MoveWindow {
                        id,
                        off_x: self.cursor_x - win.x,
                        off_y: self.cursor_y - win.y,
                    });
                }
            }
            HitAction::WindowMinimize(id) => {
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                    win.minimized = true;
                }
                self.dirty_full = true;
            }
            HitAction::WindowMaximize(id) => {
                self.focus_window(id);
                self.toggle_maximize(id);
            }
            HitAction::WindowClose(id) => {
                self.close_window(id);
            }
            HitAction::WindowResize(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter().find(|w| w.id == id) {
                    self.drag = Some(DragOp::ResizeWindow {
                        id,
                        start_w: win.w,
                        start_h: win.h,
                        start_x: self.cursor_x,
                        start_y: self.cursor_y,
                    });
                }
            }
            // Files actions
            HitAction::FilesPlace(id, dir) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Files(ref mut f) = win.app
                {
                    f.navigate(dir);
                }
                self.dirty_full = true;
            }
            HitAction::FilesUp(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Files(ref mut f) = win.app
                {
                    f.navigate_up();
                }
                self.dirty_full = true;
            }
            HitAction::FilesRefresh(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Files(ref mut f) = win.app
                {
                    f.reload();
                }
                self.dirty_full = true;
            }
            HitAction::FilesNewFile(id) => {
                self.focus_window(id);
                let mut created = None;
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Files(ref mut f) = win.app
                {
                    created = f.create_new_file();
                }
                if let Some(p) = created {
                    self.push_toast(format!("Created {}", p.display()));
                }
            }
            HitAction::FilesNewFolder(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Files(ref mut f) = win.app
                {
                    f.create_new_folder();
                }
                self.dirty_full = true;
            }
            HitAction::FilesDelete(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Files(ref mut f) = win.app
                {
                    f.delete_selected();
                }
                self.dirty_full = true;
            }
            HitAction::FilesRow(id, row) => {
                self.focus_window(id);
                let mut open_file: Option<PathBuf> = None;
                let mut open_html: Option<String> = None;
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Files(ref mut f) = win.app
                {
                    let same = f.selected == Some(row);
                    f.selected = Some(row);
                    if (same || is_double)
                        && let Some(item) = f.entries.get(row).cloned()
                    {
                        if item.is_dir {
                            f.navigate(item.path);
                        } else {
                            let ext = item
                                .path
                                .extension()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .to_ascii_lowercase();
                            if ext == "html" || ext == "htm" || ext == "svg" {
                                open_html = Some(format!("file://{}", item.path.display()));
                            } else {
                                open_file = Some(item.path);
                            }
                        }
                    }
                }
                if let Some(p) = open_file {
                    self.open_in_editor(p);
                } else if let Some(u) = open_html {
                    self.open_in_browser(u);
                }
                self.dirty_full = true;
            }
            // Editor actions
            HitAction::EditorSave(id) => {
                self.focus_window(id);
                let mut toast = None;
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Editor(ref mut ed) = win.app
                {
                    toast = Some(match ed.save() {
                        Ok(m) | Err(m) => m,
                    });
                }
                if let Some(m) = toast {
                    self.push_toast(m);
                }
            }
            HitAction::EditorNew(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Editor(ref mut ed) = win.app
                {
                    ed.file_path = Some(default_home_dir().join("untitled.txt"));
                    ed.lines = vec![String::new()];
                    ed.cursor_row = 0;
                    ed.cursor_col = 0;
                    ed.dirty = false;
                    ed.status_msg = "New buffer".to_string();
                }
                self.dirty_full = true;
            }
            HitAction::EditorLineClick(id, line_idx) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Editor(ref mut ed) = win.app
                    && line_idx < ed.lines.len()
                {
                    ed.cursor_row = line_idx;
                    ed.cursor_col = ed.lines[line_idx].chars().count();
                }
                self.dirty_full = true;
            }
            // Browser actions
            HitAction::BrowserBack(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    br.go_back();
                }
                self.dirty_full = true;
            }
            HitAction::BrowserForward(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    br.go_forward();
                }
                self.dirty_full = true;
            }
            HitAction::BrowserReload(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    let u = br.current_url.clone();
                    br.navigate(&u, false);
                }
                self.dirty_full = true;
            }
            HitAction::BrowserUrlFocus(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    br.url_focused = true;
                }
                self.dirty_full = true;
            }
            HitAction::BrowserGo(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    let u = br.url_input.clone();
                    br.url_focused = false;
                    br.navigate(&u, true);
                }
                self.dirty_full = true;
            }
            HitAction::BrowserBookmark(id, url) | HitAction::BrowserLink(id, url) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    br.url_focused = false;
                    br.navigate(&url, true);
                }
                self.dirty_full = true;
            }
            HitAction::BrowserTogglePaper(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    br.paper_light = !br.paper_light;
                }
                self.dirty_full = true;
            }
            HitAction::BrowserFormFocus(id, fidx) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    br.focus_form(fidx);
                }
                self.dirty_full = true;
            }
            HitAction::BrowserFormSubmit(id, fidx) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    br.submit_form(fidx);
                }
                self.dirty_full = true;
            }
            HitAction::BrowserVideoTogglePause(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    br.toggle_video_pause();
                }
                self.dirty_full = true;
            }
            HitAction::BrowserVideoReplay(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Browser(ref mut br) = win.app
                {
                    br.replay_video();
                }
                self.dirty_full = true;
            }
            // SysMon actions
            HitAction::SysMonSelectPid(id, pid) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::SysMon(ref mut sm) = win.app
                {
                    sm.selected_pid = Some(pid);
                }
                self.dirty_full = true;
            }
            HitAction::SysMonKillSelected(id) => {
                self.focus_window(id);
                let mut msg = None;
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::SysMon(ref mut sm) = win.app
                {
                    sm.kill_selected();
                    msg = Some(sm.status_msg.clone());
                }
                self.telemetry.refresh();
                if let Some(m) = msg {
                    self.push_toast(m);
                }
            }
            // Calc actions
            HitAction::CalcButton(id, tok) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Calc(ref mut c) = win.app
                {
                    c.press_token(&tok);
                }
                self.dirty_full = true;
            }
            // Studio actions
            HitAction::StudioTool(id, tool) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Studio(ref mut st) = win.app
                {
                    st.tool = tool;
                }
                self.dirty_full = true;
            }
            HitAction::StudioColor(id, cidx) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Studio(ref mut st) = win.app
                {
                    st.color_idx = cidx;
                }
                self.dirty_full = true;
            }
            HitAction::StudioUndo(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Studio(ref mut st) = win.app
                {
                    st.shapes.pop();
                }
                self.dirty_full = true;
            }
            HitAction::StudioClear(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Studio(ref mut st) = win.app
                {
                    st.shapes.clear();
                }
                self.dirty_full = true;
            }
            HitAction::StudioToggleNodes(id) => {
                self.focus_window(id);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Studio(ref mut st) = win.app
                {
                    st.show_nodes = !st.show_nodes;
                }
                self.dirty_full = true;
            }
            HitAction::StudioExportSvg(id) => {
                self.focus_window(id);
                let mut msg = None;
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Studio(ref mut st) = win.app
                {
                    msg = Some(match st.export_svg() {
                        Ok(p) => format!("Exported pure-vector SVG: {}", p.display()),
                        Err(e) => format!("SVG export error: {e}"),
                    });
                }
                if let Some(m) = msg {
                    self.push_toast(m);
                }
            }
            HitAction::StudioCanvas(id, rect) => {
                self.focus_window(id);
                let lx = (self.cursor_x - rect.x).clamp(0.0, rect.w);
                let ly = (self.cursor_y - rect.y).clamp(0.0, rect.h);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Studio(ref mut st) = win.app
                {
                    st.drag_start = Some((lx, ly));
                    st.drag_cur = Some((lx, ly));
                    st.active_poly.clear();
                    if st.tool == DrawTool::Freehand {
                        st.active_poly.push((lx, ly));
                    }
                }
                self.drag = Some(DragOp::StudioDraw {
                    id,
                    canvas_rect: rect,
                });
                self.dirty_full = true;
            }
            // Settings actions
            HitAction::SettingsTheme(theme) => {
                self.theme = theme;
                self.wireframe = theme == ThemeKind::PhosphorXRay;
                self.push_toast(format!("Theme: {}", theme.name()));
            }
            HitAction::SettingsToggleGrid => {
                self.show_grid = !self.show_grid;
                self.dirty_full = true;
            }
            HitAction::SettingsToggleWireframe => {
                self.wireframe = !self.wireframe;
                self.dirty_full = true;
            }
            HitAction::SettingsRenewDhcp(id) => {
                self.focus_window(id);
                let mut msg = None;
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id)
                    && let AppInstance::Settings(ref mut s) = win.app
                {
                    s.renew_dhcp();
                    msg = Some(s.status_msg.clone());
                }
                self.telemetry.refresh();
                if let Some(m) = msg {
                    self.push_toast(m);
                }
            }
            HitAction::SettingsScreenshot => {
                self.request_screenshot = true;
                self.dirty_full = true;
            }
        }
    }

    fn handle_wheel(&mut self, delta: i32) {
        let Some(fid) = self.focused_window_id() else {
            return;
        };
        if let Some(win) = self.windows.iter_mut().find(|w| w.id == fid) {
            match &mut win.app {
                AppInstance::Terminal(t) => {
                    if delta > 0 {
                        t.scroll_from_bottom = (t.scroll_from_bottom + 3).min(t.lines.len());
                    } else {
                        t.scroll_from_bottom = t.scroll_from_bottom.saturating_sub(3);
                    }
                }
                AppInstance::Files(f) => {
                    if delta < 0 {
                        f.scroll = (f.scroll + 2).min(f.entries.len().saturating_sub(1));
                    } else {
                        f.scroll = f.scroll.saturating_sub(2);
                    }
                }
                AppInstance::Editor(ed) => {
                    if delta < 0 {
                        ed.scroll_row = (ed.scroll_row + 3).min(ed.lines.len().saturating_sub(1));
                    } else {
                        ed.scroll_row = ed.scroll_row.saturating_sub(3);
                    }
                }
                AppInstance::Browser(br) => {
                    let max_scroll = (br.content_height_px - (win.h - 130.0)).max(0.0);
                    if delta < 0 {
                        br.scroll_px = (br.scroll_px + 56.0).min(max_scroll);
                    } else {
                        br.scroll_px = (br.scroll_px - 56.0).max(0.0);
                    }
                }
                AppInstance::SysMon(sm) => {
                    if delta < 0 {
                        sm.scroll = (sm.scroll + 2).min(30);
                    } else {
                        sm.scroll = sm.scroll.saturating_sub(2);
                    }
                }
                _ => {}
            }
        }
        self.dirty_full = true;
    }

    fn handle_key(&mut self, code: u16, pressed: bool) {
        // Track modifiers first
        match code {
            RawInputEvent::KEY_LEFTSHIFT | RawInputEvent::KEY_RIGHTSHIFT => {
                self.mods.shift = pressed;
                return;
            }
            RawInputEvent::KEY_LEFTCTRL | RawInputEvent::KEY_RIGHTCTRL => {
                self.mods.ctrl = pressed;
                return;
            }
            RawInputEvent::KEY_LEFTALT | RawInputEvent::KEY_RIGHTALT => {
                self.mods.alt = pressed;
                if !pressed && self.alt_tab_open {
                    self.commit_alt_tab();
                }
                return;
            }
            RawInputEvent::KEY_LEFTMETA | RawInputEvent::KEY_RIGHTMETA => {
                if !pressed && self.mods.super_key {
                    // Release of Super toggles Start Menu (like Windows 11 / KDE Plasma!)
                    self.start_menu_open = !self.start_menu_open;
                    self.start_search.clear();
                    self.dirty_full = true;
                }
                self.mods.super_key = pressed;
                return;
            }
            RawInputEvent::KEY_CAPSLOCK if pressed => {
                self.mods.caps_lock = !self.mods.caps_lock;
                return;
            }
            _ => {}
        }

        if !pressed {
            return;
        }

        // Global Desktop Shortcuts
        if code == RawInputEvent::KEY_F2 {
            self.wireframe = !self.wireframe;
            self.push_toast(if self.wireframe {
                "Wireframe / X-Ray Mode: ON (F2)"
            } else {
                "Wireframe / X-Ray Mode: OFF (F2)"
            });
            return;
        }
        if code == RawInputEvent::KEY_SYSRQ || code == RawInputEvent::KEY_F12 {
            self.request_screenshot = true;
            self.dirty_full = true;
            return;
        }
        if code == RawInputEvent::KEY_ESC
            && (self.start_menu_open || self.calendar_open || self.context_menu.is_some())
        {
            self.start_menu_open = false;
            self.calendar_open = false;
            self.context_menu = None;
            self.dirty_full = true;
            return;
        }
        if self.mods.alt && code == RawInputEvent::KEY_TAB {
            let visible: Vec<WindowId> = self
                .windows
                .iter()
                .rev()
                .filter(|w| w.workspace == self.active_workspace)
                .map(|w| w.id)
                .collect();
            if !visible.is_empty() {
                if !self.alt_tab_open {
                    self.alt_tab_open = true;
                    self.alt_tab_idx = 1 % visible.len();
                } else {
                    self.alt_tab_idx = (self.alt_tab_idx + 1) % visible.len();
                }
                self.dirty_full = true;
            }
            return;
        }
        if self.mods.alt && code == RawInputEvent::KEY_F4 {
            if let Some(fid) = self.focused_window_id() {
                self.close_window(fid);
            }
            return;
        }
        if self.mods.ctrl && self.mods.alt {
            match code {
                20 => {
                    // Ctrl+Alt+T -> Open Terminal
                    self.spawn_app(AppKind::Terminal);
                    return;
                }
                2..=5 => {
                    // Ctrl+Alt+1..4 -> Switch workspace
                    self.active_workspace = WorkspaceId((code - 2) as u8);
                    self.dirty_full = true;
                    return;
                }
                _ => {}
            }
        }
        if self.mods.super_key
            && let Some(fid) = self.focused_window_id()
        {
            match code {
                RawInputEvent::KEY_LEFT => {
                    self.snap_window(fid, -1);
                    self.mods.super_key = false;
                    return;
                }
                RawInputEvent::KEY_RIGHT => {
                    self.snap_window(fid, 1);
                    self.mods.super_key = false;
                    return;
                }
                RawInputEvent::KEY_UP => {
                    self.snap_window(fid, 0);
                    self.mods.super_key = false;
                    return;
                }
                _ => {}
            }
        }

        // Route to Start Menu search if open
        if self.start_menu_open {
            match code {
                RawInputEvent::KEY_BACKSPACE => {
                    self.start_search.pop();
                }
                RawInputEvent::KEY_ENTER | RawInputEvent::KEY_KPENTER => {
                    let q = self.start_search.to_ascii_lowercase();
                    if let Some(&kind) = AppKind::ALL.iter().find(|k| {
                        q.is_empty()
                            || k.name().to_ascii_lowercase().contains(&q)
                            || k.description().to_ascii_lowercase().contains(&q)
                    }) {
                        self.start_menu_open = false;
                        self.start_search.clear();
                        self.spawn_app(kind);
                    }
                }
                _ => {
                    if let Some(ch) = keycode_to_char(code, self.mods) {
                        self.start_search.push(ch);
                    }
                }
            }
            self.dirty_full = true;
            return;
        }

        // Route to focused window app
        let Some(fid) = self.focused_window_id() else {
            return;
        };
        let mut pending_term_action: Option<TerminalAction> = None;
        let mut toast_msg: Option<String> = None;
        let mods = self.mods;
        let clipboard = self.clipboard.clone();
        let mut new_clipboard: Option<String> = None;

        if let Some(win) = self.windows.iter_mut().find(|w| w.id == fid) {
            match &mut win.app {
                AppInstance::Terminal(t) => {
                    if mods.ctrl && code == 38 {
                        // Ctrl+L clear
                        t.lines.clear();
                    } else if mods.ctrl && code == 46 {
                        // Ctrl+C cancel line
                        t.lines.push(format!("{}{}^C", t.prompt(), t.input));
                        t.input.clear();
                        t.cursor_col = 0;
                    } else if mods.ctrl && code == 47 {
                        // Ctrl+V paste
                        for ch in clipboard.chars() {
                            if ch != '\n' && ch != '\r' {
                                t.insert_char(ch);
                            }
                        }
                    } else {
                        match code {
                            RawInputEvent::KEY_ENTER | RawInputEvent::KEY_KPENTER => {
                                pending_term_action = t.submit();
                            }
                            RawInputEvent::KEY_BACKSPACE => t.backspace(),
                            RawInputEvent::KEY_DELETE => t.delete(),
                            RawInputEvent::KEY_LEFT => {
                                t.cursor_col = t.cursor_col.saturating_sub(1);
                            }
                            RawInputEvent::KEY_RIGHT => {
                                let max = t.input.chars().count();
                                t.cursor_col = (t.cursor_col + 1).min(max);
                            }
                            RawInputEvent::KEY_HOME => t.cursor_col = 0,
                            RawInputEvent::KEY_END => t.cursor_col = t.input.chars().count(),
                            RawInputEvent::KEY_UP => t.history_up(),
                            RawInputEvent::KEY_DOWN => t.history_down(),
                            RawInputEvent::KEY_TAB => t.tab_complete(),
                            _ => {
                                if let Some(ch) = keycode_to_char(code, mods) {
                                    t.insert_char(ch);
                                }
                            }
                        }
                    }
                }
                AppInstance::Editor(ed) => {
                    if mods.ctrl && code == 31 {
                        // Ctrl+S save to disk
                        toast_msg = Some(match ed.save() {
                            Ok(m) | Err(m) => m,
                        });
                    } else if mods.ctrl && code == 46 {
                        // Ctrl+C copy active line
                        if let Some(l) = ed.lines.get(ed.cursor_row) {
                            new_clipboard = Some(l.clone());
                            toast_msg = Some("Copied line to clipboard".to_string());
                        }
                    } else if mods.ctrl && code == 47 {
                        // Ctrl+V paste
                        for ch in clipboard.chars() {
                            if ch == '\n' {
                                ed.newline();
                            } else if ch != '\r' {
                                ed.insert_char(ch);
                            }
                        }
                    } else {
                        match code {
                            RawInputEvent::KEY_ENTER | RawInputEvent::KEY_KPENTER => ed.newline(),
                            RawInputEvent::KEY_BACKSPACE => ed.backspace(),
                            RawInputEvent::KEY_DELETE => ed.delete(),
                            RawInputEvent::KEY_TAB => {
                                for _ in 0..4 {
                                    ed.insert_char(' ');
                                }
                            }
                            RawInputEvent::KEY_UP => ed.move_up(),
                            RawInputEvent::KEY_DOWN => ed.move_down(),
                            RawInputEvent::KEY_LEFT => ed.move_left(),
                            RawInputEvent::KEY_RIGHT => ed.move_right(),
                            RawInputEvent::KEY_HOME => ed.cursor_col = 0,
                            RawInputEvent::KEY_END => {
                                ed.ensure_valid_cursor();
                                ed.cursor_col = ed.lines[ed.cursor_row].chars().count();
                            }
                            _ => {
                                if let Some(ch) = keycode_to_char(code, mods) {
                                    ed.insert_char(ch);
                                }
                            }
                        }
                    }
                }
                AppInstance::Browser(br) => {
                    if mods.ctrl && code == 38 {
                        // Ctrl+L focuses URL bar
                        br.clear_form_focus();
                        br.url_focused = true;
                    } else if br.url_focused {
                        match code {
                            RawInputEvent::KEY_BACKSPACE => {
                                br.url_input.pop();
                            }
                            RawInputEvent::KEY_ENTER | RawInputEvent::KEY_KPENTER => {
                                let u = br.url_input.clone();
                                br.url_focused = false;
                                br.navigate(&u, true);
                            }
                            _ => {
                                if let Some(ch) = keycode_to_char(code, mods) {
                                    br.url_input.push(ch);
                                }
                            }
                        }
                    } else if let Some(fidx) = br.focused_form_idx() {
                        match code {
                            RawInputEvent::KEY_BACKSPACE => {
                                if let Some(f) = br.form_inputs.get_mut(fidx) {
                                    f.value.pop();
                                }
                            }
                            RawInputEvent::KEY_ENTER | RawInputEvent::KEY_KPENTER => {
                                br.submit_form(fidx);
                            }
                            _ => {
                                if let Some(ch) = keycode_to_char(code, mods)
                                    && let Some(f) = br.form_inputs.get_mut(fidx)
                                {
                                    f.value.push(ch);
                                }
                            }
                        }
                    } else {
                        let max_scroll = (br.content_height_px - (win.h - 130.0)).max(0.0);
                        match code {
                            RawInputEvent::KEY_DOWN => {
                                br.scroll_px = (br.scroll_px + 48.0).min(max_scroll);
                            }
                            RawInputEvent::KEY_UP => {
                                br.scroll_px = (br.scroll_px - 48.0).max(0.0);
                            }
                            RawInputEvent::KEY_PAGEDOWN | RawInputEvent::KEY_SPACE => {
                                br.scroll_px = (br.scroll_px + 260.0).min(max_scroll);
                            }
                            RawInputEvent::KEY_PAGEUP => {
                                br.scroll_px = (br.scroll_px - 260.0).max(0.0);
                            }
                            RawInputEvent::KEY_HOME => br.scroll_px = 0.0,
                            RawInputEvent::KEY_END => br.scroll_px = max_scroll,
                            _ => {}
                        }
                    }
                }
                AppInstance::Calc(c) => match code {
                    RawInputEvent::KEY_ENTER | RawInputEvent::KEY_KPENTER => c.evaluate(),
                    RawInputEvent::KEY_BACKSPACE => {
                        c.expr.pop();
                    }
                    RawInputEvent::KEY_ESC => c.press_token("C"),
                    _ => {
                        if let Some(ch) = keycode_to_char(code, mods) {
                            if ch == '=' {
                                c.evaluate();
                            } else {
                                c.expr.push(ch);
                            }
                        }
                    }
                },
                AppInstance::Files(f) => match code {
                    RawInputEvent::KEY_BACKSPACE => f.navigate_up(),
                    RawInputEvent::KEY_F5 => f.reload(),
                    _ => {}
                },
                _ => {}
            }
        }

        if let Some(c) = new_clipboard {
            self.clipboard = c;
        }
        if let Some(m) = toast_msg {
            self.push_toast(m);
        }
        if let Some(act) = pending_term_action {
            match act {
                TerminalAction::ToggleWireframe => {
                    self.wireframe = !self.wireframe;
                }
                TerminalAction::OpenInEditor(p) => self.open_in_editor(p),
                TerminalAction::OpenInBrowser(u) => self.open_in_browser(u),
            }
        }
        self.dirty_full = true;
    }

    fn commit_alt_tab(&mut self) {
        self.alt_tab_open = false;
        let visible: Vec<WindowId> = self
            .windows
            .iter()
            .rev()
            .filter(|w| w.workspace == self.active_workspace)
            .map(|w| w.id)
            .collect();
        if let Some(&id) = visible.get(self.alt_tab_idx) {
            self.focus_window(id);
        }
        self.dirty_full = true;
    }
}
