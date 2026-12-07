//! 8 Real Interactive Pure-Vector Linux Desktop Applications for VectorUX OS 2.0.
//!
//! 1. `TerminalState` — Real interactive Linux shell (`cd`, history, tab-complete, `/bin/bash -c`).
//! 2. `FilesState` — Real live filesystem browser (`read_dir`, open in Editor/Browser, create/delete).
//! 3. `EditorState` — Real multi-line code & text editor (syntax colors, cursor, real save to disk).
//! 4. `BrowserState` — Real Vector HTML5/SVG browser (`vux_html::parse_html` + `curl` + `file://`).
//! 5. `SysMonState` — Live `/proc` telemetry, CPU sparkline, RAM gauge, and process manager (`kill`).
//! 6. `CalcState` — Analytical scientific calculator (`vux_math::det_f64` expression parser + keypad).
//! 7. `StudioState` — Interactive pure-vector drawing studio with zero-`<text>` `.svg` disk export.
//! 8. `SettingsState` — Live OKLCH themes, Wireframe/X-Ray, Network DHCP, Screenshot & Power control.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use vux_math::{cos_f64, sin_f64, sqrt_f64, tan_f64};

pub use crate::browser::BrowserState;
use crate::theme::Rgba8;

/// Strips ANSI CSI escape sequences so real Linux command output renders cleanly.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for ch in chars.by_ref() {
                    if ('@'..='~').contains(&ch) {
                        break;
                    }
                }
            }
        } else if c == '\t' {
            out.push_str("    ");
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

/// Returns the user's home directory (`/home/vux` on VectorUX OS if present, else `/root` or `.`).
pub fn default_home_dir() -> PathBuf {
    let vux_home = PathBuf::from("/home/vux");
    if vux_home.is_dir() {
        return vux_home;
    }
    if let Ok(home) = std::env::var("HOME") {
        let p = PathBuf::from(home);
        if p.is_dir() {
            return p;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
}

// ============================================================================
// 1. REAL INTERACTIVE LINUX TERMINAL (VUX-SH)
// ============================================================================

#[derive(Debug, Clone)]
pub struct TerminalState {
    pub cwd: PathBuf,
    pub lines: Vec<String>,
    pub input: String,
    pub cursor_col: usize,
    pub history: Vec<String>,
    pub history_idx: Option<usize>,
    pub scroll_from_bottom: usize,
}

impl Default for TerminalState {
    fn default() -> Self {
        let cwd = default_home_dir();
        let mut t = Self {
            cwd,
            lines: vec![
                "VectorUX OS 2.0 Interactive Shell (vux-sh / Debian Bookworm)".to_string(),
                "Type real Linux commands (ls, uname -a, ip a, free -h, vux --help, edit <file>, clear).".to_string(),
                String::new(),
            ],
            input: String::new(),
            cursor_col: 0,
            history: Vec::new(),
            history_idx: None,
            scroll_from_bottom: 0,
        };
        t.run_initial_probe();
        t
    }
}

impl TerminalState {
    fn run_initial_probe(&mut self) {
        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = Command::new("uname").arg("-srm").output() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    self.lines.push(format!("Kernel: {s}"));
                }
            }
        }
    }

    pub fn prompt(&self) -> String {
        let dir = self
            .cwd
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("/");
        format!("vux@vectorux:{dir}$ ")
    }

    pub fn insert_char(&mut self, c: char) {
        let idx = self.byte_idx_at(self.cursor_col);
        self.input.insert(idx, c);
        self.cursor_col += 1;
        self.scroll_from_bottom = 0;
    }

    pub fn backspace(&mut self) {
        if self.cursor_col > 0 {
            let start = self.byte_idx_at(self.cursor_col - 1);
            let end = self.byte_idx_at(self.cursor_col);
            self.input.replace_range(start..end, "");
            self.cursor_col -= 1;
        }
    }

    pub fn delete(&mut self) {
        let len = self.input.chars().count();
        if self.cursor_col < len {
            let start = self.byte_idx_at(self.cursor_col);
            let end = self.byte_idx_at(self.cursor_col + 1);
            self.input.replace_range(start..end, "");
        }
    }

    pub fn history_up(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next = match self.history_idx {
            None => self.history.len() - 1,
            Some(i) => i.saturating_sub(1),
        };
        self.history_idx = Some(next);
        self.input = self.history[next].clone();
        self.cursor_col = self.input.chars().count();
    }

    pub fn history_down(&mut self) {
        let Some(idx) = self.history_idx else {
            return;
        };
        if idx + 1 < self.history.len() {
            self.history_idx = Some(idx + 1);
            self.input = self.history[idx + 1].clone();
        } else {
            self.history_idx = None;
            self.input.clear();
        }
        self.cursor_col = self.input.chars().count();
    }

    pub fn tab_complete(&mut self) {
        let token = self.input.split_whitespace().last().unwrap_or("");
        if token.is_empty() {
            return;
        }
        if let Ok(entries) = fs::read_dir(&self.cwd) {
            for ent in entries.flatten() {
                if let Some(name) = ent.file_name().to_str()
                    && name.starts_with(token)
                    && name.len() > token.len()
                {
                    let suffix = &name[token.len()..];
                    self.input.push_str(suffix);
                    if ent.path().is_dir() {
                        self.input.push('/');
                    }
                    self.cursor_col = self.input.chars().count();
                    break;
                }
            }
        }
    }

    /// Executes the current input line, returning an optional desktop action (e.g. open file/wireframe).
    pub fn submit(&mut self) -> Option<TerminalAction> {
        let raw = self.input.clone();
        let prompt = self.prompt();
        self.lines.push(format!("{prompt}{raw}"));
        self.input.clear();
        self.cursor_col = 0;
        self.history_idx = None;
        self.scroll_from_bottom = 0;

        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        if self.history.last().map(|s| s.as_str()) != Some(trimmed) {
            self.history.push(trimmed.to_string());
            if self.history.len() > 200 {
                self.history.remove(0);
            }
        }

        // Built-in desktop & shell commands
        if trimmed == "clear" {
            self.lines.clear();
            return None;
        }
        if trimmed == "help" {
            self.push_output(
                "Built-ins: cd <dir>, pwd, clear, wireframe, edit <file>, browse <url>, files, calc\n\
                 All other commands run directly in Debian /bin/bash (ls, ps, free -h, ip a, curl, python3, vux).",
            );
            return None;
        }
        if trimmed == "wireframe" {
            self.push_output("Toggled pure-vector Wireframe / X-Ray mode (F2).");
            return Some(TerminalAction::ToggleWireframe);
        }
        if let Some(arg) = trimmed.strip_prefix("edit ") {
            let p = self.resolve_path(arg.trim());
            self.push_output(&format!("Opening {} in VUX Editor...", p.display()));
            return Some(TerminalAction::OpenInEditor(p));
        }
        if let Some(arg) = trimmed.strip_prefix("browse ") {
            let u = arg.trim().to_string();
            self.push_output(&format!("Opening {u} in VUX Browser..."));
            return Some(TerminalAction::OpenInBrowser(u));
        }
        if trimmed == "cd" || trimmed.starts_with("cd ") {
            let target = trimmed.strip_prefix("cd").unwrap_or("").trim();
            let dest = if target.is_empty() || target == "~" {
                default_home_dir()
            } else {
                self.resolve_path(target)
            };
            if dest.is_dir() {
                self.cwd = fs::canonicalize(&dest).unwrap_or(dest);
            } else {
                self.push_output(&format!("cd: no such directory: {}", dest.display()));
            }
            return None;
        }
        if trimmed == "pwd" {
            let s = self.cwd.display().to_string();
            self.push_output(&s);
            return None;
        }

        // Bounded OS shell execution with concurrent bounded pipe readers (prevents stdout/stderr
        // pipe deadlock and grandchild FD-inheritance hangs).
        let (mut cmd, used_linux_timeout) = {
            #[cfg(target_os = "linux")]
            {
                let (mut c, used_timeout) = if Path::new("/usr/bin/timeout").is_file() {
                    let mut t = Command::new("/usr/bin/timeout");
                    t.args(["-k", "1", "5", "/bin/bash", "-c", trimmed]);
                    (t, true)
                } else {
                    let mut b = Command::new("/bin/bash");
                    b.args(["-c", trimmed]);
                    (b, false)
                };
                c.current_dir(&self.cwd)
                    .env("TERM", "dumb")
                    .env("COLUMNS", "96");
                (c, used_timeout)
            }
            #[cfg(not(target_os = "linux"))]
            {
                let mut c = Command::new("cmd");
                c.args(["/C", trimmed]).current_dir(&self.cwd);
                (c, false)
            }
        };
        match cmd
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(mut child) => {
                use std::io::Read;
                const MAX_CMD_OUT_BYTES: u64 = 256 * 1024;
                let out_pipe = child.stdout.take();
                let err_pipe = child.stderr.take();
                let (out_tx, out_rx) = std::sync::mpsc::channel();
                let (err_tx, err_rx) = std::sync::mpsc::channel();
                let _ = std::thread::spawn(move || {
                    let mut buf = Vec::new();
                    if let Some(p) = out_pipe {
                        let _ = p.take(MAX_CMD_OUT_BYTES).read_to_end(&mut buf);
                    }
                    let _ = out_tx.send(buf);
                });
                let _ = std::thread::spawn(move || {
                    let mut buf = Vec::new();
                    if let Some(p) = err_pipe {
                        let _ = p.take(MAX_CMD_OUT_BYTES).read_to_end(&mut buf);
                    }
                    let _ = err_tx.send(buf);
                });

                // Give `/usr/bin/timeout -k 1 5` 7s so it can signal/kill the child group cleanly before fallback kill!
                let timeout_secs = if used_linux_timeout { 7 } else { 5 };
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
                let mut timed_out = false;
                let mut exit_status = None;
                loop {
                    match child.try_wait() {
                        Ok(Some(st)) => {
                            exit_status = Some(st);
                            if used_linux_timeout && matches!(st.code(), Some(124 | 137)) {
                                timed_out = true;
                            }
                            break;
                        }
                        Ok(None) if std::time::Instant::now() >= deadline => {
                            let _ = child.kill();
                            exit_status = child.wait().ok();
                            timed_out = true;
                            break;
                        }
                        Ok(None) => std::thread::sleep(std::time::Duration::from_millis(15)),
                        Err(_) => break,
                    }
                }
                let pipe_grace = std::time::Duration::from_millis(250);
                let out_bytes = out_rx.recv_timeout(pipe_grace).unwrap_or_default();
                let err_bytes = err_rx.recv_timeout(pipe_grace).unwrap_or_default();
                let stdout = strip_ansi(&String::from_utf8_lossy(&out_bytes));
                let stderr = strip_ansi(&String::from_utf8_lossy(&err_bytes));
                if !stdout.is_empty() {
                    self.push_output(&stdout);
                }
                if !stderr.is_empty() {
                    self.push_output(&stderr);
                }
                if timed_out {
                    self.push_output("[terminated: command exceeded 5s non-interactive timeout]");
                } else if stdout.is_empty()
                    && stderr.is_empty()
                    && let Some(st) = exit_status
                    && !st.success()
                {
                    self.push_output(&format!("[exit status: {:?}]", st.code()));
                }
            }
            Err(e) => {
                self.push_output(&format!("exec error: {e}"));
            }
        }
        None
    }

    fn resolve_path(&self, raw: &str) -> PathBuf {
        let p = Path::new(raw);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.cwd.join(p)
        }
    }

    pub fn push_output(&mut self, text: &str) {
        for line in text.lines() {
            // Soft wrap at 96 chars
            let mut rem = line;
            if rem.is_empty() {
                self.lines.push(String::new());
                continue;
            }
            while !rem.is_empty() {
                let split = rem
                    .char_indices()
                    .nth(96)
                    .map(|(i, _)| i)
                    .unwrap_or(rem.len());
                self.lines.push(rem[..split].to_string());
                rem = &rem[split..];
            }
        }
        if self.lines.len() > 600 {
            let drop_n = self.lines.len() - 600;
            self.lines.drain(0..drop_n);
        }
    }

    fn byte_idx_at(&self, char_col: usize) -> usize {
        self.input
            .char_indices()
            .nth(char_col)
            .map(|(i, _)| i)
            .unwrap_or(self.input.len())
    }
}

#[derive(Debug, Clone)]
pub enum TerminalAction {
    ToggleWireframe,
    OpenInEditor(PathBuf),
    OpenInBrowser(String),
}

// ============================================================================
// 2. REAL LINUX FILE MANAGER (VUX-FILES)
// ============================================================================

#[derive(Debug, Clone)]
pub struct DirItem {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct FilesState {
    pub current_dir: PathBuf,
    pub entries: Vec<DirItem>,
    pub selected: Option<usize>,
    pub scroll: usize,
    pub status_msg: String,
}

impl Default for FilesState {
    fn default() -> Self {
        let dir = default_home_dir();
        let mut f = Self {
            current_dir: dir,
            entries: Vec::new(),
            selected: None,
            scroll: 0,
            status_msg: String::new(),
        };
        f.reload();
        f
    }
}

impl FilesState {
    pub fn navigate(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.current_dir = fs::canonicalize(&dir).unwrap_or(dir);
            self.selected = None;
            self.scroll = 0;
            self.reload();
        }
    }

    pub fn navigate_up(&mut self) {
        if let Some(parent) = self.current_dir.parent() {
            self.navigate(parent.to_path_buf());
        }
    }

    pub fn reload(&mut self) {
        self.entries.clear();
        match fs::read_dir(&self.current_dir) {
            Ok(rd) => {
                for ent in rd.flatten() {
                    let path = ent.path();
                    let name = ent.file_name().to_string_lossy().to_string();
                    // Use symlink_metadata (lstat) so symlinks to directories are never misclassified as real dirs
                    let meta = fs::symlink_metadata(&path).ok();
                    let is_symlink = meta
                        .as_ref()
                        .map(|m| m.file_type().is_symlink())
                        .unwrap_or(false);
                    let is_dir = !is_symlink && meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                    let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                    self.entries.push(DirItem {
                        name,
                        path,
                        is_dir,
                        size_bytes,
                    });
                }
                self.entries.sort_by(|a, b| {
                    b.is_dir
                        .cmp(&a.is_dir)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
                self.status_msg = format!("{} items", self.entries.len());
            }
            Err(e) => {
                self.status_msg = format!("Error: {e}");
            }
        }
    }

    pub fn create_new_file(&mut self) -> Option<PathBuf> {
        for n in 1..100 {
            let cand = self.current_dir.join(format!("note_{n}.txt"));
            if !cand.exists() {
                if fs::write(&cand, "# New VectorUX OS Note\n").is_ok() {
                    self.reload();
                    self.status_msg = format!("Created note_{n}.txt");
                    return Some(cand);
                }
                break;
            }
        }
        None
    }

    pub fn create_new_folder(&mut self) {
        for n in 1..100 {
            let cand = self.current_dir.join(format!("folder_{n}"));
            if !cand.exists() {
                if fs::create_dir(&cand).is_ok() {
                    self.reload();
                    self.status_msg = format!("Created folder_{n}");
                }
                break;
            }
        }
    }

    pub fn delete_selected(&mut self) {
        let Some(idx) = self.selected else {
            return;
        };
        let Some(item) = self.entries.get(idx).cloned() else {
            return;
        };
        // Re-check with symlink_metadata so a symlink is NEVER traversed by remove_dir_all!
        let is_real_dir = fs::symlink_metadata(&item.path)
            .map(|m| !m.file_type().is_symlink() && m.is_dir())
            .unwrap_or(false);
        let res = if is_real_dir {
            fs::remove_dir_all(&item.path)
        } else {
            fs::remove_file(&item.path)
        };
        match res {
            Ok(()) => {
                self.selected = None;
                self.reload();
                self.status_msg = format!("Deleted {}", item.name);
            }
            Err(e) => self.status_msg = format!("Delete failed: {e}"),
        }
    }
}

pub fn format_size(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

// ============================================================================
// 3. REAL MULTI-LINE CODE & TEXT EDITOR (VUX-EDITOR)
// ============================================================================

#[derive(Debug, Clone)]
pub struct EditorState {
    pub file_path: Option<PathBuf>,
    pub lines: Vec<String>,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub scroll_row: usize,
    pub dirty: bool,
    pub status_msg: String,
}

impl Default for EditorState {
    fn default() -> Self {
        let default_file = default_home_dir().join("Documents/hello.rs");
        if default_file.is_file() {
            return Self::open_file(default_file);
        }
        Self {
            file_path: Some(default_home_dir().join("scratch.rs")),
            lines: vec![
                "// VectorUX OS 2.0 Code Editor (Pure-Vector vux-font)".to_string(),
                "// Press Ctrl+S to save directly to disk.".to_string(),
                "".to_string(),
                "fn main() {".to_string(),
                "    let msg = \"Zero raster assets, zero OS fonts!\";".to_string(),
                "    println!(\"{msg}\");".to_string(),
                "}".to_string(),
            ],
            cursor_row: 4,
            cursor_col: 4,
            scroll_row: 0,
            dirty: false,
            status_msg: "Ready (Ctrl+S to Save)".to_string(),
        }
    }
}

impl EditorState {
    pub fn open_file(path: PathBuf) -> Self {
        match fs::read_to_string(&path) {
            Ok(content) => {
                let mut lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();
                if lines.is_empty() {
                    lines.push(String::new());
                }
                Self {
                    status_msg: format!("Opened {}", path.display()),
                    file_path: Some(path),
                    lines,
                    cursor_row: 0,
                    cursor_col: 0,
                    scroll_row: 0,
                    dirty: false,
                }
            }
            Err(e) => Self {
                status_msg: format!("Open error: {e}"),
                file_path: Some(path),
                lines: vec![String::new()],
                cursor_row: 0,
                cursor_col: 0,
                scroll_row: 0,
                dirty: false,
            },
        }
    }

    pub fn save(&mut self) -> Result<String, String> {
        let path = self
            .file_path
            .clone()
            .unwrap_or_else(|| default_home_dir().join("untitled.txt"));
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = self.lines.join("\n") + "\n";
        match fs::write(&path, body) {
            Ok(()) => {
                self.dirty = false;
                let msg = format!("Saved {}", path.display());
                self.status_msg = msg.clone();
                Ok(msg)
            }
            Err(e) => {
                let msg = format!("Save failed: {e}");
                self.status_msg = msg.clone();
                Err(msg)
            }
        }
    }

    pub fn insert_char(&mut self, c: char) {
        self.ensure_valid_cursor();
        let line = &mut self.lines[self.cursor_row];
        let bi = char_to_byte(line, self.cursor_col);
        line.insert(bi, c);
        self.cursor_col += 1;
        self.dirty = true;
    }

    pub fn newline(&mut self) {
        self.ensure_valid_cursor();
        let bi = char_to_byte(&self.lines[self.cursor_row], self.cursor_col);
        let tail = self.lines[self.cursor_row].split_off(bi);
        self.cursor_row += 1;
        self.lines.insert(self.cursor_row, tail);
        self.cursor_col = 0;
        self.dirty = true;
    }

    pub fn backspace(&mut self) {
        self.ensure_valid_cursor();
        if self.cursor_col > 0 {
            let line = &mut self.lines[self.cursor_row];
            let s = char_to_byte(line, self.cursor_col - 1);
            let e = char_to_byte(line, self.cursor_col);
            line.replace_range(s..e, "");
            self.cursor_col -= 1;
            self.dirty = true;
        } else if self.cursor_row > 0 {
            let cur = self.lines.remove(self.cursor_row);
            self.cursor_row -= 1;
            self.cursor_col = self.lines[self.cursor_row].chars().count();
            self.lines[self.cursor_row].push_str(&cur);
            self.dirty = true;
        }
    }

    pub fn delete(&mut self) {
        self.ensure_valid_cursor();
        let len = self.lines[self.cursor_row].chars().count();
        if self.cursor_col < len {
            let line = &mut self.lines[self.cursor_row];
            let s = char_to_byte(line, self.cursor_col);
            let e = char_to_byte(line, self.cursor_col + 1);
            line.replace_range(s..e, "");
            self.dirty = true;
        } else if self.cursor_row + 1 < self.lines.len() {
            let next = self.lines.remove(self.cursor_row + 1);
            self.lines[self.cursor_row].push_str(&next);
            self.dirty = true;
        }
    }

    pub fn move_up(&mut self) {
        self.ensure_valid_cursor();
        if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self
                .cursor_col
                .min(self.lines[self.cursor_row].chars().count());
            if self.cursor_row < self.scroll_row {
                self.scroll_row = self.cursor_row;
            }
        }
    }

    pub fn move_down(&mut self) {
        self.ensure_valid_cursor();
        if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.cursor_col = self
                .cursor_col
                .min(self.lines[self.cursor_row].chars().count());
        }
    }

    pub fn move_left(&mut self) {
        self.ensure_valid_cursor();
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self.lines[self.cursor_row].chars().count();
        }
    }

    pub fn move_right(&mut self) {
        self.ensure_valid_cursor();
        let len = self.lines[self.cursor_row].chars().count();
        if self.cursor_col < len {
            self.cursor_col += 1;
        } else if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.cursor_col = 0;
        }
    }

    pub fn ensure_valid_cursor(&mut self) {
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        self.cursor_row = self.cursor_row.min(self.lines.len() - 1);
        self.cursor_col = self
            .cursor_col
            .min(self.lines[self.cursor_row].chars().count());
    }
}

fn char_to_byte(s: &str, col: usize) -> usize {
    s.char_indices()
        .nth(col)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

// ============================================================================
// 4. REAL VECTOR HTML5 / SVG BROWSER (re-exported from crate::browser)
// ============================================================================

// ============================================================================
// 5. SYSTEM MONITOR STATE (VUX-SYSMON)
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct SysMonState {
    pub selected_pid: Option<u32>,
    pub scroll: usize,
    pub status_msg: String,
}

impl SysMonState {
    pub fn kill_selected(&mut self) {
        let Some(pid) = self.selected_pid else {
            self.status_msg = "Select a process first".to_string();
            return;
        };
        if pid <= 2 {
            self.status_msg = format!("Refusing to terminate PID {pid}");
            return;
        }
        #[cfg(target_os = "linux")]
        {
            match Command::new("kill").args(["-TERM", &pid.to_string()]).status() {
                Ok(st) if st.success() => {
                    self.status_msg = format!("Sent SIGTERM to PID {pid}");
                }
                _ => {
                    self.status_msg = format!("Failed to signal PID {pid}");
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.status_msg = format!("Simulated SIGTERM -> PID {pid}");
        }
    }
}

// ============================================================================
// 6. ANALYTICAL SCIENTIFIC CALCULATOR (VUX-CALC)
// ============================================================================

#[derive(Debug, Clone)]
pub struct CalcState {
    pub expr: String,
    pub result: String,
    pub tape: Vec<String>,
}

impl Default for CalcState {
    fn default() -> Self {
        Self {
            expr: "sqrt(2)*sin(pi/4)".to_string(),
            result: "1".to_string(),
            tape: vec!["sqrt(2)*sin(pi/4) = 1".to_string()],
        }
    }
}

impl CalcState {
    pub fn press_token(&mut self, tok: &str) {
        match tok {
            "C" => {
                self.expr.clear();
                self.result = "0".to_string();
            }
            "DEL" => {
                self.expr.pop();
            }
            "=" => self.evaluate(),
            other => self.expr.push_str(other),
        }
    }

    pub fn evaluate(&mut self) {
        let trimmed = self.expr.trim();
        if trimmed.is_empty() {
            return;
        }
        match eval_math_expr(trimmed) {
            Ok(v) => {
                let fmt = if (v - v.round()).abs() < 1e-10 && v.abs() < 1e15 {
                    format!("{}", v.round() as i64)
                } else {
                    format!("{v:.8}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_string()
                };
                self.tape.push(format!("{trimmed} = {fmt}"));
                if self.tape.len() > 20 {
                    self.tape.remove(0);
                }
                self.result = fmt;
            }
            Err(e) => {
                self.result = format!("ERR: {e}");
            }
        }
    }
}

const MAX_EXPR_DEPTH: usize = 64;

/// Deterministic recursive-descent math expression evaluator using `vux-math` `det_f64`.
pub fn eval_math_expr(input: &str) -> Result<f64, &'static str> {
    let bytes: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    let mut pos = 0usize;
    let val = parse_add(&bytes, &mut pos, 0)?;
    if pos != bytes.len() {
        return Err("unexpected token");
    }
    if !val.is_finite() {
        return Err("non-finite");
    }
    Ok(val)
}

fn parse_add(b: &[u8], pos: &mut usize, depth: usize) -> Result<f64, &'static str> {
    if depth >= MAX_EXPR_DEPTH {
        return Err("max depth");
    }
    let mut v = parse_mul(b, pos, depth + 1)?;
    while *pos < b.len() {
        match b[*pos] {
            b'+' => {
                *pos += 1;
                v += parse_mul(b, pos, depth + 1)?;
            }
            b'-' => {
                *pos += 1;
                v -= parse_mul(b, pos, depth + 1)?;
            }
            _ => break,
        }
    }
    Ok(v)
}

fn parse_mul(b: &[u8], pos: &mut usize, depth: usize) -> Result<f64, &'static str> {
    if depth >= MAX_EXPR_DEPTH {
        return Err("max depth");
    }
    let mut v = parse_pow(b, pos, depth + 1)?;
    while *pos < b.len() {
        match b[*pos] {
            b'*' => {
                *pos += 1;
                v *= parse_pow(b, pos, depth + 1)?;
            }
            b'/' => {
                *pos += 1;
                let rhs = parse_pow(b, pos, depth + 1)?;
                if rhs == 0.0 {
                    return Err("div by zero");
                }
                v /= rhs;
            }
            _ => break,
        }
    }
    Ok(v)
}

fn parse_pow(b: &[u8], pos: &mut usize, depth: usize) -> Result<f64, &'static str> {
    if depth >= MAX_EXPR_DEPTH {
        return Err("max depth");
    }
    let base = parse_unary(b, pos, depth + 1)?;
    if *pos < b.len() && b[*pos] == b'^' {
        *pos += 1;
        let exp = parse_pow(b, pos, depth + 1)?;
        return Ok(vux_math::pow_f64(base, exp));
    }
    Ok(base)
}

fn parse_unary(b: &[u8], pos: &mut usize, depth: usize) -> Result<f64, &'static str> {
    if depth >= MAX_EXPR_DEPTH {
        return Err("max depth");
    }
    let mut neg = false;
    let mut steps = 0usize;
    while *pos < b.len() && (b[*pos] == b'-' || b[*pos] == b'+') {
        steps += 1;
        if steps > MAX_EXPR_DEPTH {
            return Err("max depth");
        }
        if b[*pos] == b'-' {
            neg = !neg;
        }
        *pos += 1;
    }
    let v = parse_primary(b, pos, depth + 1)?;
    Ok(if neg { -v } else { v })
}

fn parse_primary(b: &[u8], pos: &mut usize, depth: usize) -> Result<f64, &'static str> {
    if depth >= MAX_EXPR_DEPTH {
        return Err("max depth");
    }
    if *pos >= b.len() {
        return Err("empty");
    }
    if b[*pos] == b'(' {
        *pos += 1;
        let v = parse_add(b, pos, depth + 1)?;
        if *pos >= b.len() || b[*pos] != b')' {
            return Err("missing )");
        }
        *pos += 1;
        return Ok(v);
    }
    if b[*pos].is_ascii_alphabetic() {
        let start = *pos;
        while *pos < b.len() && b[*pos].is_ascii_alphabetic() {
            *pos += 1;
        }
        let ident = std::str::from_utf8(&b[start..*pos]).unwrap_or("");
        if ident.eq_ignore_ascii_case("pi") {
            return Ok(vux_math::PI);
        }
        if ident.eq_ignore_ascii_case("e") {
            return Ok(std::f64::consts::E);
        }
        if *pos < b.len() && b[*pos] == b'(' {
            *pos += 1;
            let arg = parse_add(b, pos, depth + 1)?;
            if *pos >= b.len() || b[*pos] != b')' {
                return Err("missing )");
            }
            *pos += 1;
            return match ident {
                "sqrt" => Ok(sqrt_f64(arg)),
                "sin" => Ok(sin_f64(arg)),
                "cos" => Ok(cos_f64(arg)),
                "tan" => Ok(tan_f64(arg)),
                "abs" => Ok(arg.abs()),
                _ => Err("unknown fn"),
            };
        }
        return Err("unknown ident");
    }
    let start = *pos;
    while *pos < b.len() && (b[*pos].is_ascii_digit() || b[*pos] == b'.') {
        *pos += 1;
    }
    if start == *pos {
        return Err("expected number");
    }
    std::str::from_utf8(&b[start..*pos])
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .ok_or("bad number")
}

// ============================================================================
// 7. PURE-VECTOR DRAWING STUDIO (VUX-STUDIO)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawTool {
    Line,
    Rect,
    Circle,
    Freehand,
}

#[derive(Debug, Clone)]
pub enum VectorShape {
    Line {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        col: Rgba8,
        w: f32,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        col: Rgba8,
        stroke: f32,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        col: Rgba8,
        stroke: f32,
    },
    Polyline {
        pts: Vec<(f32, f32)>,
        col: Rgba8,
        stroke: f32,
    },
}

#[derive(Debug, Clone)]
pub struct StudioState {
    pub tool: DrawTool,
    pub color_idx: usize,
    pub stroke_w: f32,
    pub show_nodes: bool,
    pub shapes: Vec<VectorShape>,
    pub drag_start: Option<(f32, f32)>,
    pub drag_cur: Option<(f32, f32)>,
    pub active_poly: Vec<(f32, f32)>,
    pub status_msg: String,
}

impl StudioState {
    pub fn palette() -> [Rgba8; 6] {
        [
            Rgba8::from_oklch(0.78, 0.15, 3.55, 1.0), // Cyan
            Rgba8::from_oklch(0.78, 0.16, 2.55, 1.0), // Emerald
            Rgba8::from_oklch(0.82, 0.16, 1.35, 1.0), // Amber
            Rgba8::from_oklch(0.68, 0.19, 0.45, 1.0), // Coral
            Rgba8::from_oklch(0.74, 0.16, 5.20, 1.0), // Violet
            Rgba8::from_oklch(0.95, 0.01, 4.40, 1.0), // White
        ]
    }

    pub fn active_color(&self) -> Rgba8 {
        let p = Self::palette();
        p[self.color_idx % p.len()]
    }

    /// Exports all drawn analytical shapes into a pure-vector SVG 2.0 file (0 `<text>` tags).
    pub fn export_svg(&mut self) -> Result<PathBuf, String> {
        let path = default_home_dir().join("Documents/vectorux_drawing.svg");
        if let Some(p) = path.parent() {
            let _ = fs::create_dir_all(p);
        }
        let mut svg = String::from(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 640 400\" width=\"640\" height=\"400\">\n\
             <rect width=\"640\" height=\"400\" fill=\"#0f172a\"/>\n",
        );
        for sh in &self.shapes {
            match sh {
                VectorShape::Line {
                    x0,
                    y0,
                    x1,
                    y1,
                    col,
                    w,
                } => {
                    svg.push_str(&format!(
                        "<line x1=\"{x0:.1}\" y1=\"{y0:.1}\" x2=\"{x1:.1}\" y2=\"{y1:.1}\" stroke=\"#{:02x}{:02x}{:02x}\" stroke-width=\"{w:.1}\" stroke-linecap=\"round\"/>\n",
                        col.r, col.g, col.b
                    ));
                }
                VectorShape::Rect {
                    x,
                    y,
                    w,
                    h,
                    col,
                    stroke,
                } => {
                    svg.push_str(&format!(
                        "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"6\" fill=\"none\" stroke=\"#{:02x}{:02x}{:02x}\" stroke-width=\"{stroke:.1}\"/>\n",
                        col.r, col.g, col.b
                    ));
                }
                VectorShape::Circle {
                    cx,
                    cy,
                    r,
                    col,
                    stroke,
                } => {
                    svg.push_str(&format!(
                        "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"none\" stroke=\"#{:02x}{:02x}{:02x}\" stroke-width=\"{stroke:.1}\"/>\n",
                        col.r, col.g, col.b
                    ));
                }
                VectorShape::Polyline { pts, col, stroke } => {
                    if pts.len() >= 2 {
                        let mut d = format!("M {:.1} {:.1}", pts[0].0, pts[0].1);
                        for &(px, py) in &pts[1..] {
                            d.push_str(&format!(" L {px:.1} {py:.1}"));
                        }
                        svg.push_str(&format!(
                            "<path d=\"{d}\" fill=\"none\" stroke=\"#{:02x}{:02x}{:02x}\" stroke-width=\"{stroke:.1}\" stroke-linecap=\"round\"/>\n",
                            col.r, col.g, col.b
                        ));
                    }
                }
            }
        }
        svg.push_str("</svg>\n");
        fs::write(&path, svg).map_err(|e| e.to_string())?;
        self.status_msg = format!("Exported {}", path.display());
        Ok(path)
    }
}

impl Default for StudioState {
    fn default() -> Self {
        let pal = Self::palette();
        Self {
            tool: DrawTool::Circle,
            color_idx: 0,
            stroke_w: 2.2,
            show_nodes: true,
            shapes: vec![
                VectorShape::Rect {
                    x: 44.0,
                    y: 36.0,
                    w: 210.0,
                    h: 130.0,
                    col: pal[0],
                    stroke: 2.2,
                },
                VectorShape::Circle {
                    cx: 340.0,
                    cy: 110.0,
                    r: 58.0,
                    col: pal[2],
                    stroke: 2.2,
                },
                VectorShape::Line {
                    x0: 44.0,
                    y0: 210.0,
                    x1: 420.0,
                    y1: 210.0,
                    col: pal[1],
                    w: 2.2,
                },
            ],
            drag_start: None,
            drag_cur: None,
            active_poly: Vec::new(),
            status_msg: "Drag on canvas to draw analytical vectors".to_string(),
        }
    }
}

// ============================================================================
// 8. SETTINGS STATE (VUX-SETTINGS)
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct SettingsState {
    pub status_msg: String,
}

impl SettingsState {
    pub fn renew_dhcp(&mut self) {
        #[cfg(target_os = "linux")]
        {
            let _ = Command::new("networkctl").arg("reconfigure").arg("enp0s3").status();
            let _ = Command::new("systemctl").args(["restart", "systemd-networkd"]).status();
            self.status_msg = "Requested DHCP renewal via systemd-networkd".to_string();
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.status_msg = "DHCP renew simulated (non-Linux host)".to_string();
        }
    }

    pub fn system_power(&mut self, reboot: bool) {
        #[cfg(target_os = "linux")]
        {
            let cmd = if reboot { "reboot" } else { "poweroff" };
            let _ = Command::new("systemctl").arg(cmd).spawn();
            self.status_msg = format!("Executing systemctl {cmd}...");
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.status_msg = if reboot {
                "Reboot requested".to_string()
            } else {
                "Shutdown requested".to_string()
            };
        }
    }
}

/// Union payload for each window's live interactive application instance.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum AppInstance {
    Terminal(TerminalState),
    Files(FilesState),
    Editor(EditorState),
    Browser(BrowserState),
    SysMon(SysMonState),
    Calc(CalcState),
    Studio(StudioState),
    Settings(SettingsState),
}
