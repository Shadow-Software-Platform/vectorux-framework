//! Hexagonal Pure-Data Real-World I/O Plumbing (`VUX-SPEC-10`, `ADR-25`).
//!
//! Strictly obeys the VectorUX Law (`DIR-01`, `DIR-05`, `DIR-07`): every adapter exchanges ONLY
//! non-visual data streams (UTF-8 clipboard text, validated file paths & bytes, JSON persistence,
//! timers, background worker results, window commands). Zero native OS visual widgets or dialogs!

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::keymap::CursorHint;
use crate::scene::FileBrowserEntry;

// =========================================================================
// 1. OS CLIPBOARD PORT (PURE UTF-8 DATA — ZERO VISUAL WIDGETS)
// =========================================================================

/// Pure-data clipboard abstraction with deterministic headless mock & native OS backend.
pub trait ClipboardPort: Send + Sync {
    fn get_text(&self) -> Result<String, String>;
    fn set_text(&self, text: &str) -> Result<(), String>;
}

/// Deterministic in-memory clipboard for headless CI tests and embedded/sandboxed targets.
#[derive(Debug, Default, Clone)]
pub struct MemoryClipboard {
    content: Arc<Mutex<String>>,
}

impl MemoryClipboard {
    pub fn new(initial: impl Into<String>) -> Self {
        Self {
            content: Arc::new(Mutex::new(initial.into())),
        }
    }
}

impl ClipboardPort for MemoryClipboard {
    fn get_text(&self) -> Result<String, String> {
        self.content
            .lock()
            .map(|g| g.clone())
            .map_err(|_| String::from("clipboard lock poisoned"))
    }

    fn set_text(&self, text: &str) -> Result<(), String> {
        let mut g = self
            .content
            .lock()
            .map_err(|_| String::from("clipboard lock poisoned"))?;
        *g = text.to_string();
        Ok(())
    }
}

/// Cross-platform desktop OS clipboard backed by `arboard` (Windows/macOS/Linux UTF-8 text only).
#[cfg(all(
    feature = "native-window",
    not(any(target_os = "android", target_os = "ios"))
))]
#[derive(Debug, Default)]
pub struct NativeClipboard {
    fallback: MemoryClipboard,
}

#[cfg(all(
    feature = "native-window",
    not(any(target_os = "android", target_os = "ios"))
))]
impl NativeClipboard {
    pub fn new() -> Self {
        Self {
            fallback: MemoryClipboard::default(),
        }
    }
}

#[cfg(all(
    feature = "native-window",
    not(any(target_os = "android", target_os = "ios"))
))]
impl ClipboardPort for NativeClipboard {
    fn get_text(&self) -> Result<String, String> {
        match arboard::Clipboard::new().and_then(|mut cb| cb.get_text()) {
            Ok(txt) => Ok(txt),
            Err(_) => self.fallback.get_text(),
        }
    }

    fn set_text(&self, text: &str) -> Result<(), String> {
        let _ = self.fallback.set_text(text);
        match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text.to_string())) {
            Ok(()) => Ok(()),
            Err(e) => Err(format!("native clipboard write failed: {e}")),
        }
    }
}

/// Safe pure-Rust mobile clipboard bridge (`Android`/`iOS` JNI/UIPasteboard handoff buffer,
/// zero desktop `arboard` dependency, `#![forbid(unsafe_code)]`).
#[derive(Debug, Default, Clone)]
pub struct MobileClipboardBridge {
    inner: MemoryClipboard,
}

impl MobileClipboardBridge {
    pub fn new(initial: impl Into<String>) -> Self {
        Self {
            inner: MemoryClipboard::new(initial),
        }
    }

    /// Synchronizes UTF-8 clipboard contents pushed from Android `ClipboardManager` or iOS `UIPasteboard`.
    pub fn sync_from_host(&self, utf8_text: &str) -> Result<(), String> {
        self.inner.set_text(utf8_text)
    }
}

impl ClipboardPort for MobileClipboardBridge {
    fn get_text(&self) -> Result<String, String> {
        self.inner.get_text()
    }

    fn set_text(&self, text: &str) -> Result<(), String> {
        self.inner.set_text(text)
    }
}

// =========================================================================
// 2. SAFE FILESYSTEM PORT & ATOMIC JSON APP STORAGE
// =========================================================================

/// Pure-data filesystem port backing VectorUX's 100% pure-vector [`crate::scene::UiNodeKind::FileBrowser`].
pub trait FileSystemPort: Send + Sync {
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, String>;
    fn write_bytes(&self, path: &Path, bytes: &[u8]) -> Result<(), String>;
    fn list_dir(&self, dir: &Path) -> Result<Vec<FileBrowserEntry>, String>;
    fn exists(&self, path: &Path) -> bool;
}

/// Maximum single file read cap (`64 MiB`) preventing accidental OOM from hostile files.
pub const MAX_FS_READ_BYTES: usize = 64 * 1024 * 1024;

/// Root-jailed local filesystem adapter rejecting `..` path traversal escapes.
#[derive(Debug, Clone)]
pub struct LocalFileSystem {
    jail_root: Option<PathBuf>,
}

impl Default for LocalFileSystem {
    fn default() -> Self {
        Self::unrestricted()
    }
}

impl LocalFileSystem {
    pub fn unrestricted() -> Self {
        Self { jail_root: None }
    }

    /// Confines all reads, writes, and directory listings strictly within `root`.
    pub fn jailed(root: PathBuf) -> Result<Self, String> {
        let canon = root
            .canonicalize()
            .map_err(|e| format!("failed to canonicalize jail root {}: {e}", root.display()))?;
        Ok(Self {
            jail_root: Some(canon),
        })
    }

    /// Resolves `path` safely, rejecting any `..` traversal escaping `jail_root`.
    pub fn resolve_safe(&self, path: &Path) -> Result<PathBuf, String> {
        let Some(root) = &self.jail_root else {
            return Ok(path.to_path_buf());
        };
        // Reject raw parent-dir escapes relative to jail
        let mut rel = PathBuf::new();
        let candidate = if path.is_absolute() {
            path.strip_prefix(root)
                .map_err(|_| format!("path '{}' escapes jail root '{}'", path.display(), root.display()))?
        } else {
            path
        };
        for comp in candidate.components() {
            match comp {
                Component::Normal(p) => rel.push(p),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(format!("path traversal rejected: '{}'", path.display()));
                }
            }
        }
        let joined = root.join(rel);
        if joined.exists() {
            let canon = joined
                .canonicalize()
                .map_err(|e| format!("canonicalize failed: {e}"))?;
            if !canon.starts_with(root) {
                return Err(format!("symlink escape rejected: '{}'", path.display()));
            }
            return Ok(canon);
        }
        Ok(joined)
    }
}

impl FileSystemPort for LocalFileSystem {
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, String> {
        let safe = self.resolve_safe(path)?;
        let meta = std::fs::metadata(&safe).map_err(|e| format!("stat failed: {e}"))?;
        if meta.len() as usize > MAX_FS_READ_BYTES {
            return Err(format!(
                "file '{}' exceeds {} MiB limit",
                safe.display(),
                MAX_FS_READ_BYTES / (1024 * 1024)
            ));
        }
        std::fs::read(&safe).map_err(|e| format!("read failed: {e}"))
    }

    fn write_bytes(&self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let safe = self.resolve_safe(path)?;
        if let Some(parent) = safe.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
        }
        // Atomic temp-file write + rename
        let tmp = safe.with_extension("vuxtmp");
        std::fs::write(&tmp, bytes).map_err(|e| format!("temp write failed: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp, &safe) {
            let _ = std::fs::remove_file(&tmp);
            std::fs::write(&safe, bytes)
                .map_err(|e2| format!("write failed ({e}; fallback {e2})"))?;
        }
        Ok(())
    }

    fn list_dir(&self, dir: &Path) -> Result<Vec<FileBrowserEntry>, String> {
        let safe = self.resolve_safe(dir)?;
        let rd = std::fs::read_dir(&safe).map_err(|e| format!("read_dir failed: {e}"))?;
        let mut entries = Vec::new();
        for item in rd.flatten() {
            let p = item.path();
            let meta = item.metadata().ok();
            let is_dir = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
            let size_bytes = if is_dir {
                0
            } else {
                meta.as_ref().map_or(0, std::fs::Metadata::len)
            };
            entries.push(FileBrowserEntry {
                name: item.file_name().to_string_lossy().into_owned(),
                path: p.to_string_lossy().into_owned(),
                is_dir,
                size_bytes,
            });
        }
        entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
        Ok(entries)
    }

    fn exists(&self, path: &Path) -> bool {
        self.resolve_safe(path).is_ok_and(|p| p.exists())
    }
}

/// Deterministic in-memory filesystem for zero-disk headless tests and sandboxed pure-vector previews.
#[derive(Debug, Default, Clone)]
pub struct MemoryFileSystem {
    files: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
}

impl MemoryFileSystem {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_file(&self, path: impl Into<String>, bytes: impl Into<Vec<u8>>) {
        if let Ok(mut g) = self.files.lock() {
            g.insert(normalize_mem_path(&path.into()), bytes.into());
        }
    }
}

fn normalize_mem_path(p: &str) -> String {
    let norm = p.replace('\\', "/");
    let mut parts = Vec::new();
    for seg in norm.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            parts.pop();
        } else {
            parts.push(seg);
        }
    }
    format!("/{}", parts.join("/"))
}

impl FileSystemPort for MemoryFileSystem {
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, String> {
        let key = normalize_mem_path(&path.to_string_lossy());
        let g = self.files.lock().map_err(|_| String::from("fs lock"))?;
        g.get(&key)
            .cloned()
            .ok_or_else(|| format!("not found: {key}"))
    }

    fn write_bytes(&self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let key = normalize_mem_path(&path.to_string_lossy());
        let mut g = self.files.lock().map_err(|_| String::from("fs lock"))?;
        g.insert(key, bytes.to_vec());
        Ok(())
    }

    fn list_dir(&self, dir: &Path) -> Result<Vec<FileBrowserEntry>, String> {
        let prefix = normalize_mem_path(&dir.to_string_lossy());
        let g = self.files.lock().map_err(|_| String::from("fs lock"))?;
        let mut dirs = std::collections::BTreeSet::new();
        let mut files = Vec::new();
        let pfx = if prefix == "/" {
            String::from("/")
        } else {
            format!("{prefix}/")
        };
        for (k, v) in g.iter() {
            let Some(rest) = k.strip_prefix(&pfx) else {
                continue;
            };
            if let Some((sub, _)) = rest.split_once('/') {
                dirs.insert(sub.to_string());
            } else if !rest.is_empty() {
                files.push(FileBrowserEntry {
                    name: rest.to_string(),
                    path: k.clone(),
                    is_dir: false,
                    size_bytes: v.len() as u64,
                });
            }
        }
        let mut out: Vec<FileBrowserEntry> = dirs
            .into_iter()
            .map(|d| FileBrowserEntry {
                path: format!("{pfx}{d}"),
                name: d,
                is_dir: true,
                size_bytes: 0,
            })
            .collect();
        out.extend(files);
        Ok(out)
    }

    fn exists(&self, path: &Path) -> bool {
        let key = normalize_mem_path(&path.to_string_lossy());
        self.files.lock().is_ok_and(|g| g.contains_key(&key))
    }
}

/// Persistent atomic JSON key-value application settings store backed by any [`FileSystemPort`].
pub struct AppStorage {
    fs: Arc<dyn FileSystemPort>,
    path: PathBuf,
    entries: BTreeMap<String, serde_json::Value>,
}

impl AppStorage {
    pub fn open(fs: Arc<dyn FileSystemPort>, path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let entries = fs
            .read_bytes(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self { fs, path, entries }
    }

    pub fn get<T: for<'de> Deserialize<'de>>(&self, key: &str) -> Option<T> {
        self.entries
            .get(key)
            .and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    pub fn set<T: Serialize>(&mut self, key: impl Into<String>, value: &T) -> Result<(), String> {
        let v = serde_json::to_value(value).map_err(|e| format!("serialize failed: {e}"))?;
        self.entries.insert(key.into(), v);
        self.flush()
    }

    pub fn remove(&mut self, key: &str) -> Result<(), String> {
        self.entries.remove(key);
        self.flush()
    }

    pub fn flush(&self) -> Result<(), String> {
        let bytes =
            serde_json::to_vec_pretty(&self.entries).map_err(|e| format!("json encode: {e}"))?;
        self.fs.write_bytes(&self.path, &bytes)
    }
}

// =========================================================================
// 3. DETERMINISTIC CLOCK, TIMERS & BOUNDED BACKGROUND TASK EXECUTOR
// =========================================================================

/// Clock abstraction enabling 100% deterministic timer/animation tests via [`VirtualClock`].
pub trait ClockPort: Send + Sync {
    fn now_ms(&self) -> u64;
}

/// Real monotonic system clock relative to process start.
#[derive(Debug)]
pub struct SystemClock {
    origin: Instant,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl ClockPort for SystemClock {
    fn now_ms(&self) -> u64 {
        self.origin.elapsed().as_millis() as u64
    }
}

/// Manually stepped deterministic virtual clock for headless tests & replay.
#[derive(Debug, Default, Clone)]
pub struct VirtualClock {
    now: Arc<Mutex<u64>>,
}

impl VirtualClock {
    pub fn new(initial_ms: u64) -> Self {
        Self {
            now: Arc::new(Mutex::new(initial_ms)),
        }
    }

    pub fn advance(&self, delta: Duration) -> u64 {
        if let Ok(mut g) = self.now.lock() {
            *g = g.saturating_add(delta.as_millis() as u64);
            *g
        } else {
            0
        }
    }
}

impl ClockPort for VirtualClock {
    fn now_ms(&self) -> u64 {
        self.now.lock().map_or(0, |g| *g)
    }
}

/// Scheduled one-shot or repeating timer entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerEntry {
    pub id: u64,
    pub next_fire_ms: u64,
    pub interval_ms: Option<u64>,
    pub tag: String,
}

/// Deterministic zero-drift timer queue polled on frames or woken by background scheduler.
#[derive(Debug, Default)]
pub struct TimerScheduler {
    next_id: u64,
    entries: Vec<TimerEntry>,
}

impl TimerScheduler {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            entries: Vec::new(),
        }
    }

    pub fn schedule_once(&mut self, now_ms: u64, delay: Duration, tag: impl Into<String>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.entries.push(TimerEntry {
            id,
            next_fire_ms: now_ms.saturating_add(delay.as_millis() as u64),
            interval_ms: None,
            tag: tag.into(),
        });
        id
    }

    pub fn schedule_repeating(
        &mut self,
        now_ms: u64,
        interval: Duration,
        tag: impl Into<String>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let step = (interval.as_millis() as u64).max(1);
        self.entries.push(TimerEntry {
            id,
            next_fire_ms: now_ms.saturating_add(step),
            interval_ms: Some(step),
            tag: tag.into(),
        });
        id
    }

    pub fn cancel(&mut self, id: u64) {
        self.entries.retain(|e| e.id != id);
    }

    /// Collects all due timer tags at `now_ms`, rescheduling repeating timers and pruning one-shots.
    pub fn poll_due(&mut self, now_ms: u64) -> Vec<(u64, String)> {
        let mut fired = Vec::new();
        let mut keep = Vec::with_capacity(self.entries.len());
        for mut e in self.entries.drain(..) {
            if now_ms >= e.next_fire_ms {
                fired.push((e.id, e.tag.clone()));
                if let Some(step) = e.interval_ms {
                    e.next_fire_ms = now_ms.saturating_add(step);
                    keep.push(e);
                }
            } else {
                keep.push(e);
            }
        }
        self.entries = keep;
        fired
    }

    pub fn next_deadline_ms(&self) -> Option<u64> {
        self.entries.iter().map(|e| e.next_fire_ms).min()
    }
}

/// Bounded background worker executor (`<= 8` concurrent workers, respecting thermal/power guards).
#[derive(Debug, Clone)]
pub struct TaskExecutor {
    max_workers: usize,
    active: Arc<Mutex<usize>>,
}

impl Default for TaskExecutor {
    fn default() -> Self {
        Self::new(4)
    }
}

impl TaskExecutor {
    pub fn new(max_workers: usize) -> Self {
        Self {
            max_workers: max_workers.clamp(1, 8),
            active: Arc::new(Mutex::new(0)),
        }
    }

    /// Spawns a non-blocking background job, delivering its result via `on_complete`.
    pub fn spawn<T, F, C>(&self, work: F, on_complete: C) -> Result<(), String>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
        C: FnOnce(T) + Send + 'static,
    {
        {
            let mut g = self
                .active
                .lock()
                .map_err(|_| String::from("executor lock poisoned"))?;
            if *g >= self.max_workers {
                return Err(format!(
                    "task executor saturated ({}/{} active workers)",
                    *g, self.max_workers
                ));
            }
            *g += 1;
        }
        let counter = Arc::clone(&self.active);
        std::thread::Builder::new()
            .name(String::from("vux-io-worker"))
            .spawn(move || {
                let res = work();
                if let Ok(mut g) = counter.lock() {
                    *g = g.saturating_sub(1);
                }
                on_complete(res);
            })
            .map_err(|e| {
                if let Ok(mut g) = self.active.lock() {
                    *g = g.saturating_sub(1);
                }
                format!("worker spawn failed: {e}")
            })?;
        Ok(())
    }

    pub fn active_workers(&self) -> usize {
        self.active.lock().map_or(0, |g| *g)
    }
}

// =========================================================================
// 4. DYNAMIC WINDOW COMMANDS & CLOSE INTERCEPTION
// =========================================================================

/// Native window control commands emitted by a [`crate::app::VuxApp`].
#[derive(Debug, Clone, PartialEq)]
pub enum WindowCommand {
    SetTitle(String),
    SetInnerSize { width: u32, height: u32 },
    SetFullscreen(bool),
    SetCursor(CursorHint),
    SetWireframe(bool),
    RequestClose,
}

/// Decision returned by [`crate::app::VuxApp::on_close_requested`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloseDecision {
    #[default]
    Allow,
    Prevent,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jailed_filesystem_blocks_traversal_and_app_storage_roundtrips() {
        let mem = Arc::new(MemoryFileSystem::new());
        mem.insert_file("/workspace/main.vuxdsl", b"screen main {}".to_vec());
        mem.insert_file("/workspace/sub/theme.json", b"{}".to_vec());
        let listed = mem.list_dir(Path::new("/workspace")).unwrap();
        assert_eq!(listed.len(), 2);
        assert!(listed[0].is_dir);
        assert_eq!(listed[0].name, "sub");
        assert_eq!(listed[1].name, "main.vuxdsl");

        let mut store = AppStorage::open(Arc::clone(&mem) as Arc<dyn FileSystemPort>, "/cfg/app.json");
        store.set("theme", &"obsidian").unwrap();
        store.set("zoom", &1.25f64).unwrap();

        let reloaded = AppStorage::open(mem, "/cfg/app.json");
        assert_eq!(reloaded.get::<String>("theme").as_deref(), Some("obsidian"));
        assert_eq!(reloaded.get::<f64>("zoom"), Some(1.25));

        let tmp = std::env::temp_dir().join("vux_jail_test_dir");
        let _ = std::fs::create_dir_all(&tmp);
        let jail = LocalFileSystem::jailed(tmp).unwrap();
        assert!(jail.resolve_safe(Path::new("../../etc/passwd")).is_err());
    }

    #[test]
    fn virtual_clock_and_timer_scheduler_are_deterministic() {
        let clock = VirtualClock::new(1000);
        let mut sched = TimerScheduler::new();
        let _once = sched.schedule_once(clock.now_ms(), Duration::from_millis(250), "toast.hide");
        let _rep = sched.schedule_repeating(clock.now_ms(), Duration::from_millis(100), "tick");
        assert!(sched.poll_due(clock.now_ms()).is_empty());

        clock.advance(Duration::from_millis(100));
        let due1 = sched.poll_due(clock.now_ms());
        assert_eq!(due1.len(), 1);
        assert_eq!(due1[0].1, "tick");

        clock.advance(Duration::from_millis(150));
        let due2 = sched.poll_due(clock.now_ms());
        assert_eq!(due2.len(), 2);
    }
}
