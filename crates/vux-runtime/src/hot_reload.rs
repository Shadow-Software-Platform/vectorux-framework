//! Live Zero-Recompile VUX-DSL Hot-Reload (`VUX-SPEC-14` §5.1.2).
//!
//! Compiles modified `.vuxdsl` source directly into a running Tier-1 `vux-runtime` tree in
//! `< 16 ms` without Rust recompilation, preserving retained focus, scroll offsets, text
//! selections/undo stacks via [`reconcile_trees`], and holding the last-known-good [`UiTree`]
//! intact whenever incoming source contains syntax or compile errors.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use vux_dsl::{DslSeverity, RuntimeWorld, compile_dsl};
use vux_math::sha256;

use crate::app::DslApp;
use crate::reconcile::reconcile_trees;
use crate::scene::{UiEvent, UiTree};

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = sha256(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use core::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn collect_error_diagnostics(bundle: &vux_dsl::CompiledDslBundle) -> Vec<String> {
    bundle
        .diagnostics
        .iter()
        .filter(|d| d.severity == DslSeverity::Error)
        .map(|d| format!("[{}] L{}:C{}: {}", d.code, d.span.line, d.span.col, d.message))
        .collect()
}

/// Deterministic outcome returned by [`DslHotReloadSession::reload_source`] and [`DslHotReloadSession::poll_file`].
#[derive(Debug, Clone, PartialEq)]
pub enum HotReloadOutcome {
    /// Source SHA-256 matched the currently active valid revision; no rebuild performed.
    Unchanged,
    /// Modified `.vuxdsl` compiled cleanly and reconciled into the live [`UiTree`] preserving state.
    Reloaded {
        revision: u64,
        elapsed_ms: f64,
        node_count: usize,
        source_sha256: String,
    },
    /// Incoming `.vuxdsl` contained syntax/compile errors; the last-known-good [`UiTree`] remains untouched.
    DiagnosticsHeld {
        elapsed_ms: f64,
        diagnostics: Vec<String>,
    },
}

/// Stateful zero-recompile VUX-DSL hot-reload session (`VUX-SPEC-14` §5.1.2).
pub struct DslHotReloadSession {
    pub dsl: DslApp,
    pub tree: UiTree,
    pub revision: u64,
    pub last_good_source: String,
    pub last_good_sha256: String,
    pub last_diagnostics: Vec<String>,
    watch_path: Option<PathBuf>,
    last_mtime: Option<SystemTime>,
    last_seen_sha256: String,
}

impl DslHotReloadSession {
    /// Creates a new live hot-reload session from an initial valid `.vuxdsl` source string.
    pub fn new(initial_source: &str) -> Result<Self, Vec<String>> {
        let bundle = compile_dsl(initial_source);
        let errs = collect_error_diagnostics(&bundle);
        if !errs.is_empty() {
            return Err(errs);
        }
        let world = RuntimeWorld::from_bundle(bundle);
        let dsl = DslApp::from_world(world);
        let tree = dsl.build_tree();
        let hash = sha256_hex(initial_source.as_bytes());
        Ok(Self {
            dsl,
            tree,
            revision: 1,
            last_good_source: initial_source.to_string(),
            last_good_sha256: hash.clone(),
            last_diagnostics: Vec::new(),
            watch_path: None,
            last_mtime: None,
            last_seen_sha256: hash,
        })
    }

    /// Loads and tracks a `.vuxdsl` source file on disk for deterministic polling (`vux run --watch`).
    pub fn from_file(path: impl Into<PathBuf>) -> Result<Self, String> {
        let path = path.into();
        let src = fs::read_to_string(&path)
            .map_err(|e| format!("failed reading '{}': {e}", path.display()))?;
        let mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
        let mut sess = Self::new(&src).map_err(|errs| errs.join("; "))?;
        sess.watch_path = Some(path);
        sess.last_mtime = mtime;
        Ok(sess)
    }

    /// Returns the watched `.vuxdsl` file path, if created via [`Self::from_file`].
    pub fn watch_path(&self) -> Option<&Path> {
        self.watch_path.as_deref()
    }

    /// Compiles `new_source` live and reconciles into `self.tree` preserving focus, scroll offsets,
    /// selection, and input buffers; holds the last-known-good tree intact on any compile error.
    pub fn reload_source(&mut self, new_source: &str) -> HotReloadOutcome {
        let t0 = Instant::now();
        let incoming_hash = sha256_hex(new_source.as_bytes());
        if incoming_hash == self.last_good_sha256 && self.last_diagnostics.is_empty() {
            self.last_seen_sha256 = incoming_hash;
            return HotReloadOutcome::Unchanged;
        }

        let bundle = compile_dsl(new_source);
        let errs = collect_error_diagnostics(&bundle);
        if !errs.is_empty() {
            self.last_diagnostics = errs.clone();
            self.last_seen_sha256 = incoming_hash;
            return HotReloadOutcome::DiagnosticsHeld {
                elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                diagnostics: errs,
            };
        }

        let new_world = RuntimeWorld::from_bundle(bundle);
        let new_dsl = DslApp::from_world(new_world);
        let mut next_tree = new_dsl.build_tree();
        reconcile_trees(&self.tree, &mut next_tree);

        self.dsl = new_dsl;
        self.tree = next_tree;
        self.revision = self.revision.saturating_add(1);
        self.last_good_source = new_source.to_string();
        self.last_good_sha256 = incoming_hash.clone();
        self.last_seen_sha256 = incoming_hash.clone();
        self.last_diagnostics.clear();

        HotReloadOutcome::Reloaded {
            revision: self.revision,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
            node_count: self.tree.nodes.len(),
            source_sha256: incoming_hash,
        }
    }

    /// Deterministically polls the watched file's mtime & SHA-256 and reloads if modified.
    pub fn poll_file(&mut self) -> Result<HotReloadOutcome, String> {
        let Some(path) = self.watch_path.clone() else {
            return Ok(HotReloadOutcome::Unchanged);
        };
        let meta_mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
        let src = fs::read_to_string(&path)
            .map_err(|e| format!("failed reading '{}': {e}", path.display()))?;
        let hash = sha256_hex(src.as_bytes());
        if meta_mtime == self.last_mtime && hash == self.last_seen_sha256 {
            return Ok(HotReloadOutcome::Unchanged);
        }
        self.last_mtime = meta_mtime;
        Ok(self.reload_source(&src))
    }

    /// Handles a native UI event against the live hot-reloaded DSL world.
    pub fn handle_ui_event(&mut self, event: &UiEvent) -> bool {
        if self.dsl.handle_ui_event(event, Some(&self.tree)) {
            let mut next = self.dsl.build_tree();
            reconcile_trees(&self.tree, &mut next);
            self.tree = next;
            return true;
        }
        false
    }
}

#[cfg(feature = "native-window")]
impl crate::window::NativeAppHandler for DslHotReloadSession {
    fn tree(&self) -> &UiTree {
        &self.tree
    }

    fn tree_mut(&mut self) -> &mut UiTree {
        let _ = self.poll_file();
        &mut self.tree
    }

    fn on_event(&mut self, event: UiEvent) {
        let _ = self.poll_file();
        let _ = self.handle_ui_event(&event);
    }
}
