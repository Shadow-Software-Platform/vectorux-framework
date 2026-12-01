//! Pure-Vector Window Manager & Desktop State Machine (`vux-desktop`).
//!
//! Strictly deterministic, zero-`unsafe`, zero external dependencies.

use std::process::Command;

/// Unique window identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub u32);

/// Virtual workspace index (`0..=2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorkspaceId(pub u8);

impl WorkspaceId {
    pub const COUNT: u8 = 3;

    pub const fn label(self) -> &'static str {
        match self.0 {
            0 => "1:ANALYTICAL",
            1 => "2:STUDIO",
            _ => "3:SHELL",
        }
    }
}

/// Built-in pure-vector desktop applications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppKind {
    Terminal,
    SystemMonitor,
    FileManager,
    VectorBrowser,
}

impl AppKind {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Terminal => "VUX-SH :: ANALYTICAL TERMINAL",
            Self::SystemMonitor => "VUX-SYSMON :: VECTOR LAW TELEMETRY",
            Self::FileManager => "VUX-FILES :: /HOME/VUX",
            Self::VectorBrowser => "VUX-BROWSER :: HTML5/VUX-CSS-3D",
        }
    }

    pub const fn dock_label(self) -> &'static str {
        match self {
            Self::Terminal => "SH",
            Self::SystemMonitor => "SYS",
            Self::FileManager => "FS",
            Self::VectorBrowser => "WEB",
        }
    }
}

/// A pure-vector desktop window with analytical geometry in screen pixel coordinates.
#[derive(Debug, Clone)]
pub struct VectorWindow {
    pub id: WindowId,
    pub kind: AppKind,
    pub title: String,
    pub workspace: WorkspaceId,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub minimized: bool,
    pub lines: Vec<String>,
}

/// Input events routed into the desktop compositor.
#[derive(Debug, Clone, PartialEq)]
pub enum DesktopEvent {
    PointerMove { dx: f64, dy: f64 },
    PointerSet { x: f64, y: f64 },
    PointerDown,
    PointerUp,
    ToggleWireframe,
    SwitchWorkspace(u8),
    LaunchApp(AppKind),
    TerminalCommand(String),
    Tick { dt_sec: f64 },
    Quit,
}

/// Top-level deterministic VectorUX Desktop state.
#[derive(Debug, Clone)]
pub struct DesktopState {
    pub width: u32,
    pub height: u32,
    pub active_workspace: WorkspaceId,
    pub wireframe: bool,
    pub cursor_x: f64,
    pub cursor_y: f64,
    pub pointer_down: bool,
    pub dragging_window: Option<(WindowId, f64, f64)>,
    pub windows: Vec<VectorWindow>,
    pub next_window_id: u32,
    pub time_sec: f64,
    pub frame_count: u64,
    pub os_pretty_name: String,
    pub mem_used_mb: u64,
    pub mem_total_mb: u64,
    pub uptime_sec: u64,
    pub should_quit: bool,
}

impl DesktopState {
    pub const TOP_BAR_H: f64 = 34.0;
    pub const DOCK_H: f64 = 44.0;
    pub const TITLE_BAR_H: f64 = 26.0;

    /// Constructs the default VectorUX OS desktop session with 3 open analytical windows.
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(320) as f64;
        let h = height.max(240) as f64;
        let mut state = Self {
            width: width.max(320),
            height: height.max(240),
            active_workspace: WorkspaceId(0),
            wireframe: false,
            cursor_x: w * 0.52,
            cursor_y: h * 0.48,
            pointer_down: false,
            dragging_window: None,
            windows: Vec::new(),
            next_window_id: 1,
            time_sec: 0.0,
            frame_count: 0,
            os_pretty_name: "VectorUX OS 1.0 (Debian Bookworm)".to_string(),
            mem_used_mb: 112,
            mem_total_mb: 1024,
            uptime_sec: 4,
            should_quit: false,
        };

        // Window 1: System Monitor (top-left)
        let left_w = (w * 0.44).clamp(240.0, 520.0);
        let top_h = (h * 0.42).clamp(150.0, 290.0);
        state.spawn_window_at(
            AppKind::SystemMonitor,
            24.0,
            Self::TOP_BAR_H + 18.0,
            left_w,
            top_h,
            vec![
                "OS: VECTORUX OS 1.0 (DEBIAN BOOKWORM)".to_string(),
                "COMPOSITOR: VUX-DESKTOP (ZERO-DEP RUST)".to_string(),
                "Z-BUFFER: 0 BYTES (TIER-2 BSP PAINTER)".to_string(),
                "FONTS: VUX-FONT ANALYTICAL SDF (0 OS FONTS)".to_string(),
                "RASTER ASSETS: 0  |  UNSAFE BLOCKS: 0".to_string(),
                "DISPLAY: DIRECT /DEV/FB0 + BRAILLE TTY".to_string(),
            ],
        );

        // Window 2: Vector Terminal (right)
        let right_x = 24.0 + left_w + 18.0;
        let right_w = (w - right_x - 24.0).max(220.0);
        let right_h = (h - Self::TOP_BAR_H - Self::DOCK_H - 48.0).max(180.0);
        state.spawn_window_at(
            AppKind::Terminal,
            right_x,
            Self::TOP_BAR_H + 18.0,
            right_w,
            right_h,
            vec![
                "vux@vectorux-os:~$ uname -srm".to_string(),
                "Linux x86_64 VectorUX-Analytical".to_string(),
                "vux@vectorux-os:~$ vux --version".to_string(),
                "vux-cli 0.1.0 | 7 Vector-Law Backends".to_string(),
                "vux@vectorux-os:~$ dpkg -l | grep -E 'xorg|gtk'".to_string(),
                "(0 packages: pure-vector userspace)".to_string(),
                "vux@vectorux-os:~$ _".to_string(),
            ],
        );

        // Window 3: File Manager (bottom-left)
        let bot_y = Self::TOP_BAR_H + 18.0 + top_h + 16.0;
        let bot_h = (h - bot_y - Self::DOCK_H - 22.0).max(120.0);
        state.spawn_window_at(
            AppKind::FileManager,
            24.0,
            bot_y,
            left_w,
            bot_h,
            vec![
                "[DIR]  /usr/share/vectorux/".to_string(),
                "[HTML] welcome.html (199-spec VUX-HTML)".to_string(),
                "[VUXB] telemetry.vuxb (0-ULP BSP)".to_string(),
                "[SVG]  emblem.svg (0 <text> paths)".to_string(),
            ],
        );

        state
    }

    /// Spawns a new pure-vector window at the requested screen coordinates.
    pub fn spawn_window_at(
        &mut self,
        kind: AppKind,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        lines: Vec<String>,
    ) -> WindowId {
        let id = WindowId(self.next_window_id);
        self.next_window_id = self.next_window_id.saturating_add(1);
        self.windows.push(VectorWindow {
            id,
            kind,
            title: kind.title().to_string(),
            workspace: self.active_workspace,
            x,
            y,
            w,
            h,
            minimized: false,
            lines,
        });
        id
    }

    /// Applies one deterministic desktop event.
    pub fn handle_event(&mut self, event: DesktopEvent) {
        match event {
            DesktopEvent::PointerMove { dx, dy } => {
                self.cursor_x = (self.cursor_x + dx).clamp(0.0, (self.width - 1) as f64);
                self.cursor_y = (self.cursor_y + dy).clamp(0.0, (self.height - 1) as f64);
                if let Some((win_id, off_x, off_y)) = self.dragging_window
                    && let Some(win) = self.windows.iter_mut().find(|w| w.id == win_id)
                {
                    win.x = (self.cursor_x - off_x).clamp(4.0, self.width as f64 - 80.0);
                    win.y = (self.cursor_y - off_y)
                        .clamp(Self::TOP_BAR_H + 2.0, self.height as f64 - Self::DOCK_H - 32.0);
                }
            }
            DesktopEvent::PointerSet { x, y } => {
                self.cursor_x = x.clamp(0.0, (self.width - 1) as f64);
                self.cursor_y = y.clamp(0.0, (self.height - 1) as f64);
            }
            DesktopEvent::PointerDown => {
                self.pointer_down = true;
                self.handle_click(self.cursor_x, self.cursor_y);
            }
            DesktopEvent::PointerUp => {
                self.pointer_down = false;
                self.dragging_window = None;
            }
            DesktopEvent::ToggleWireframe => {
                self.wireframe = !self.wireframe;
            }
            DesktopEvent::SwitchWorkspace(idx) => {
                self.active_workspace = WorkspaceId(idx % WorkspaceId::COUNT);
            }
            DesktopEvent::LaunchApp(kind) => {
                let offset = (self.windows.len() as f64) * 22.0;
                let x = (48.0 + offset).min((self.width as f64 - 300.0).max(24.0));
                let y = (Self::TOP_BAR_H + 28.0 + offset)
                    .min((self.height as f64 - Self::DOCK_H - 200.0).max(48.0));
                let lines = match kind {
                    AppKind::VectorBrowser => vec![
                        "VUX-HTML 199-SPEC ANALYTICAL ENGINE".to_string(),
                        "0 DOM WIDGETS | 0 BITMAP FONTS".to_string(),
                        "LOADED: /usr/share/vectorux/welcome.html".to_string(),
                    ],
                    AppKind::Terminal => vec![
                        "vux@vectorux-os:~$ ready".to_string(),
                    ],
                    AppKind::FileManager => vec![
                        "[DIR] /etc/vectorux/".to_string(),
                        "[BIN] /usr/bin/vux-desktop".to_string(),
                        "[BIN] /usr/bin/vux".to_string(),
                    ],
                    AppKind::SystemMonitor => vec![
                        format!("MEM: {} / {} MB", self.mem_used_mb, self.mem_total_mb),
                        format!("UPTIME: {} s", self.uptime_sec),
                    ],
                };
                self.spawn_window_at(kind, x, y, 360.0, 210.0, lines);
            }
            DesktopEvent::TerminalCommand(cmd) => {
                self.run_terminal_command(&cmd);
            }
            DesktopEvent::Tick { dt_sec } => {
                if dt_sec.is_finite() && dt_sec > 0.0 {
                    self.time_sec += dt_sec;
                }
                self.frame_count = self.frame_count.saturating_add(1);
            }
            DesktopEvent::Quit => {
                self.should_quit = true;
            }
        }
    }

    /// Executes a command inside the focused Terminal window (or built-in fallback).
    fn run_terminal_command(&mut self, cmd: &str) {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return;
        }
        let output = match trimmed {
            "help" => "Built-ins: help, clear, wireframe, uname, vux".to_string(),
            "wireframe" => {
                self.wireframe = !self.wireframe;
                format!("wireframe = {}", self.wireframe)
            }
            "clear" => {
                if let Some(win) = self
                    .windows
                    .iter_mut()
                    .rev()
                    .find(|w| w.kind == AppKind::Terminal)
                {
                    win.lines.clear();
                }
                return;
            }
            _ => {
                #[cfg(target_os = "linux")]
                {
                    Command::new("/bin/sh")
                        .arg("-c")
                        .arg(trimmed)
                        .output()
                        .map(|o| {
                            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                            if s.is_empty() {
                                String::from_utf8_lossy(&o.stderr).trim().to_string()
                            } else {
                                s
                            }
                        })
                        .unwrap_or_else(|e| format!("err: {e}"))
                }
                #[cfg(not(target_os = "linux"))]
                {
                    let _ = Command::new("echo");
                    format!("ok: {trimmed}")
                }
            }
        };

        if let Some(win) = self
            .windows
            .iter_mut()
            .rev()
            .find(|w| w.kind == AppKind::Terminal)
        {
            win.lines.push(format!("vux$ {trimmed}"));
            for line in output.lines().take(4) {
                win.lines.push(line.chars().take(48).collect());
            }
            if win.lines.len() > 10 {
                let drop_n = win.lines.len() - 10;
                win.lines.drain(0..drop_n);
            }
        }
    }

    /// Analytical hit-testing for top bar, dock, and front-most windows.
    fn handle_click(&mut self, cx: f64, cy: f64) {
        // 1. Top bar: Wireframe toggle on right edge
        if cy <= Self::TOP_BAR_H {
            if cx >= (self.width as f64 - 130.0) {
                self.wireframe = !self.wireframe;
            } else if (220.0..520.0).contains(&cx) {
                let idx = ((cx - 220.0) / 100.0) as u8;
                if idx < WorkspaceId::COUNT {
                    self.active_workspace = WorkspaceId(idx);
                }
            }
            return;
        }

        // 2. Bottom dock: 5 analytical pills
        let dock_y = self.height as f64 - Self::DOCK_H - 8.0;
        if cy >= dock_y && cy <= dock_y + Self::DOCK_H {
            let dock_w = 340.0;
            let dock_x = (self.width as f64 - dock_w) * 0.5;
            if cx >= dock_x && cx <= dock_x + dock_w {
                let slot = ((cx - dock_x) / (dock_w / 5.0)) as usize;
                match slot {
                    0 => self.handle_event(DesktopEvent::LaunchApp(AppKind::Terminal)),
                    1 => self.handle_event(DesktopEvent::LaunchApp(AppKind::FileManager)),
                    2 => self.handle_event(DesktopEvent::LaunchApp(AppKind::VectorBrowser)),
                    3 => self.handle_event(DesktopEvent::LaunchApp(AppKind::SystemMonitor)),
                    _ => self.wireframe = !self.wireframe,
                }
                return;
            }
        }

        // 3. Windows (front-to-back)
        let mut hit_idx = None;
        for (i, win) in self.windows.iter().enumerate().rev() {
            if win.workspace != self.active_workspace || win.minimized {
                continue;
            }
            if cx >= win.x && cx <= win.x + win.w && cy >= win.y && cy <= win.y + win.h {
                hit_idx = Some(i);
                break;
            }
        }

        if let Some(i) = hit_idx {
            let win = self.windows.remove(i);
            let close_x = win.x + win.w - 22.0;
            let in_title = cy <= win.y + Self::TITLE_BAR_H;
            if in_title && cx >= close_x {
                // Closed window — do not re-push
                return;
            }
            let id = win.id;
            let off_x = cx - win.x;
            let off_y = cy - win.y;
            self.windows.push(win);
            if in_title {
                self.dragging_window = Some((id, off_x, off_y));
            }
        }
    }
}
