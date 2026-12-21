//! Structured Actionable Diagnostics, Tips, Levenshtein Typo Resolution & Machine-Applicable
//! Quick-Fixes for `VUX-DSL` (`VUX-SPEC-08` FR-DSL-03).
//!
//! Every syntax, semantic, layout, WCAG contrast, Nyquist legibility, navigation, or equation
//! diagnostic carries:
//! - Exact UTF-8 byte & 1-based `(line, col)` `Span`
//! - Clear, concise `message`
//! - Actionable `tip`
//! - Optional machine-applicable `SuggestedFix` (`TextEdit` replacements)

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// Exact source span in UTF-8 bytes and 1-based `(line, col)` coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Span {
    pub byte_start: usize,
    pub byte_end: usize,
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

impl Span {
    #[inline]
    pub const fn new(
        byte_start: usize,
        byte_end: usize,
        line: u32,
        col: u32,
        end_line: u32,
        end_col: u32,
    ) -> Self {
        Self {
            byte_start,
            byte_end,
            line,
            col,
            end_line,
            end_col,
        }
    }

    #[inline]
    pub const fn point(byte_offset: usize, line: u32, col: u32) -> Self {
        Self {
            byte_start: byte_offset,
            byte_end: byte_offset,
            line,
            col,
            end_line: line,
            end_col: col,
        }
    }

    #[inline]
    pub fn merge(self, other: Self) -> Self {
        let (bs, l, c) = if self.byte_start <= other.byte_start {
            (self.byte_start, self.line, self.col)
        } else {
            (other.byte_start, other.line, other.col)
        };
        let (be, el, ec) = if self.byte_end >= other.byte_end {
            (self.byte_end, self.end_line, self.end_col)
        } else {
            (other.byte_end, other.end_line, other.end_col)
        };
        Self {
            byte_start: bs,
            byte_end: be,
            line: l,
            col: c,
            end_line: el,
            end_col: ec,
        }
    }
}

/// Typed machine-checkable diagnostic code for bidirectional AST patching and multi-file imports (`VUX-SPEC-12` P1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DslDiagCode {
    /// Attempted to overwrite a `$token`-bound property without explicit `detach_token: true`.
    TokenBindingProtected,
    /// Attempted direct geometry move/resize on a node synthesized from a PlantUML `salt { ... }` grid.
    SaltGridLayoutLocked,
    /// Attempted direct edit on an internal node expanded from a reusable `component` template.
    ComponentCallSiteLocked,
    /// Attempted direct scalar edit on a property driven by a computed expression (e.g. `$x + 12`).
    ComputedExprLocked,
    /// Target node ID was not found in the compiled AST / screen graph.
    NodeNotFound,
    /// Target parent container ID was not found for insertion.
    ParentNotFound,
    /// Edit payload contained non-finite coordinates, empty kind/order, or invalid characters.
    InvalidEditPayload,
    /// Circular `.vuxdsl` import dependency (`A -> B -> A`).
    ImportCycleDetected,
    /// Import graph nesting exceeded `MAX_DSL_IMPORT_DEPTH` (`16`).
    ImportDepthExceeded,
    /// Total imported `.vuxdsl` files exceeded `MAX_DSL_IMPORT_FILES` (`64`).
    ImportLimitExceeded,
    /// Imported `.vuxdsl` file could not be resolved by the host/project loader.
    ImportNotFound,
    /// Imported `.vuxdsl` path attempted directory traversal or invalid control/NUL characters.
    ImportPathTraversal,
}

impl DslDiagCode {
    #[inline]
    pub const fn as_code(self) -> &'static str {
        match self {
            Self::TokenBindingProtected => "VUX-PATCH-001",
            Self::SaltGridLayoutLocked => "VUX-PATCH-002",
            Self::ComponentCallSiteLocked => "VUX-PATCH-003",
            Self::ComputedExprLocked => "VUX-PATCH-004",
            Self::NodeNotFound => "VUX-PATCH-005",
            Self::ParentNotFound => "VUX-PATCH-006",
            Self::InvalidEditPayload => "VUX-PATCH-007",
            Self::ImportCycleDetected => "VUX-IMP-001",
            Self::ImportDepthExceeded => "VUX-IMP-002",
            Self::ImportLimitExceeded => "VUX-IMP-003",
            Self::ImportNotFound => "VUX-IMP-004",
            Self::ImportPathTraversal => "VUX-IMP-005",
        }
    }

    #[inline]
    pub const fn message(self) -> &'static str {
        match self {
            Self::TokenBindingProtected => {
                "Property is bound to a design `$token`; pass `detach_token: true` to explicitly override."
            }
            Self::SaltGridLayoutLocked => {
                "Node layout is synthesized from a `salt { ... }` wireframe grid and cannot be freely moved."
            }
            Self::ComponentCallSiteLocked => {
                "Node originates inside an expanded `component` body; edit the master component or pass props."
            }
            Self::ComputedExprLocked => {
                "Property is driven by a computed DSL expression and cannot be silently overwritten by a scalar."
            }
            Self::NodeNotFound => "Target node identifier not found in compiled DSL screen.",
            Self::ParentNotFound => "Target parent container identifier not found in compiled DSL screen.",
            Self::InvalidEditPayload => "AST edit payload contains non-finite or malformed values.",
            Self::ImportCycleDetected => "Circular `.vuxdsl` import dependency detected.",
            Self::ImportDepthExceeded => "Maximum `.vuxdsl` import depth (16) exceeded.",
            Self::ImportLimitExceeded => "Maximum imported `.vuxdsl` file count (64) exceeded.",
            Self::ImportNotFound => "Imported `.vuxdsl` module could not be loaded.",
            Self::ImportPathTraversal => "Imported `.vuxdsl` path escapes project root or contains invalid characters.",
        }
    }
}

impl core::fmt::Display for DslDiagCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}: {}", self.as_code(), self.message())
    }
}

/// Diagnostic severity aligned with LSP 3.17 (`Error=1, Warning=2, Info=3, Hint=4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum DslSeverity {
    Error = 1,
    Warning = 2,
    Info = 3,
    Hint = 4,
}

impl DslSeverity {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Hint => "hint",
        }
    }

    #[inline]
    pub const fn lsp_code(self) -> u8 {
        self as u8
    }
}

/// Exact UTF-8 byte-range source replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub byte_start: usize,
    pub byte_end: usize,
    pub replacement: String,
}

impl TextEdit {
    #[inline]
    pub fn new(byte_start: usize, byte_end: usize, replacement: impl Into<String>) -> Self {
        Self {
            byte_start,
            byte_end,
            replacement: replacement.into(),
        }
    }
}

/// Machine-applicable quick-fix attached to a diagnostic (maps directly to LSP `CodeAction`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestedFix {
    pub title: String,
    pub edits: Vec<TextEdit>,
}

impl SuggestedFix {
    #[inline]
    pub fn single(
        title: impl Into<String>,
        byte_start: usize,
        byte_end: usize,
        replacement: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            edits: vec![TextEdit::new(byte_start, byte_end, replacement)],
        }
    }
}

/// Actionable DSL syntax, semantic, layout, accessibility, or equation diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DslDiagnostic {
    pub code: String,
    pub severity: DslSeverity,
    pub span: Span,
    pub message: String,
    pub tip: String,
    pub suggested_fix: Option<SuggestedFix>,
}

impl DslDiagnostic {
    pub fn error(
        code: impl Into<String>,
        span: Span,
        message: impl Into<String>,
        tip: impl Into<String>,
        suggested_fix: Option<SuggestedFix>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: DslSeverity::Error,
            span,
            message: message.into(),
            tip: tip.into(),
            suggested_fix,
        }
    }

    pub fn warning(
        code: impl Into<String>,
        span: Span,
        message: impl Into<String>,
        tip: impl Into<String>,
        suggested_fix: Option<SuggestedFix>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: DslSeverity::Warning,
            span,
            message: message.into(),
            tip: tip.into(),
            suggested_fix,
        }
    }

    pub fn info(
        code: impl Into<String>,
        span: Span,
        message: impl Into<String>,
        tip: impl Into<String>,
        suggested_fix: Option<SuggestedFix>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: DslSeverity::Info,
            span,
            message: message.into(),
            tip: tip.into(),
            suggested_fix,
        }
    }

    /// Formats a clear, concise human-readable diagnostic block with Tip & Suggested Fix.
    pub fn format_human(&self) -> String {
        let mut out = format!(
            "[{} {}] L{}:C{}: {}\n  Tip: {}",
            self.severity.as_str().to_ascii_uppercase(),
            self.code,
            self.span.line,
            self.span.col,
            self.message,
            self.tip
        );
        if let Some(ref fix) = self.suggested_fix {
            out.push_str("\n  Fix: ");
            out.push_str(&fix.title);
        }
        out
    }

    /// Serializes this diagnostic deterministically to RFC 8259 JSON.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push_str("{\"code\":\"");
        push_json_escaped(&mut out, &self.code);
        out.push_str("\",\"severity\":\"");
        out.push_str(self.severity.as_str());
        out.push_str(&format!(
            "\",\"line\":{},\"col\":{},\"end_line\":{},\"end_col\":{},\"byte_start\":{},\"byte_end\":{},\"message\":\"",
            self.span.line,
            self.span.col,
            self.span.end_line,
            self.span.end_col,
            self.span.byte_start,
            self.span.byte_end
        ));
        push_json_escaped(&mut out, &self.message);
        out.push_str("\",\"tip\":\"");
        push_json_escaped(&mut out, &self.tip);
        out.push('"');
        if let Some(ref fix) = self.suggested_fix {
            out.push_str(",\"suggested_fix\":{\"title\":\"");
            push_json_escaped(&mut out, &fix.title);
            out.push_str("\",\"edits\":[");
            for (i, e) in fix.edits.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&format!(
                    "{{\"byte_start\":{},\"byte_end\":{},\"replacement\":\"",
                    e.byte_start, e.byte_end
                ));
                push_json_escaped(&mut out, &e.replacement);
                out.push_str("\"}");
            }
            out.push_str("]}");
        } else {
            out.push_str(",\"suggested_fix\":null");
        }
        out.push('}');
        out
    }
}

/// Computes deterministic ASCII case-insensitive Levenshtein edit distance (`O(|a|*|b|)`).
pub fn levenshtein_ci(a: &str, b: &str) -> usize {
    let ab: Vec<u8> = a.bytes().map(|c| c.to_ascii_lowercase()).collect();
    let bb: Vec<u8> = b.bytes().map(|c| c.to_ascii_lowercase()).collect();
    let m = ab.len();
    let n = bb.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr: Vec<usize> = vec![0; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = usize::from(ab[i - 1] != bb[j - 1]);
            let del = prev[j] + 1;
            let ins = curr[j - 1] + 1;
            let sub = prev[j - 1] + cost;
            curr[j] = del.min(ins).min(sub);
        }
        core::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

/// Finds the closest valid candidate within `max_dist` (tie-broken lexicographically for determinism).
pub fn suggest_closest<'a>(query: &str, candidates: &[&'a str], max_dist: usize) -> Option<&'a str> {
    let mut best: Option<(&'a str, usize)> = None;
    for &cand in candidates {
        let d = levenshtein_ci(query, cand);
        if d <= max_dist {
            match best {
                None => best = Some((cand, d)),
                Some((prev_c, prev_d)) => {
                    if d < prev_d || (d == prev_d && cand < prev_c) {
                        best = Some((cand, d));
                    }
                }
            }
        }
    }
    best.map(|(c, _)| c)
}

/// Applies a single `SuggestedFix` atomically to `source`, verifying UTF-8 char boundaries and
/// non-overlapping spans. Returns updated source string if at least one valid edit applied.
pub fn apply_suggested_fix(source: &str, fix: &SuggestedFix) -> Option<String> {
    if fix.edits.is_empty() {
        return None;
    }
    let mut edits = fix.edits.clone();
    edits.sort_by(|a, b| b.byte_start.cmp(&a.byte_start).then_with(|| b.byte_end.cmp(&a.byte_end)));
    let mut out = source.to_string();
    let mut last_start = out.len();
    for e in &edits {
        if e.byte_start > e.byte_end || e.byte_end > out.len() || e.byte_end > last_start {
            return None;
        }
        if !out.is_char_boundary(e.byte_start) || !out.is_char_boundary(e.byte_end) {
            return None;
        }
        out.replace_range(e.byte_start..e.byte_end, &e.replacement);
        last_start = e.byte_start;
    }
    Some(out)
}

/// Applies all non-overlapping `SuggestedFix`es from a diagnostic list in reverse byte order.
pub fn apply_all_suggested_fixes(source: &str, diagnostics: &[DslDiagnostic]) -> (String, usize) {
    let mut all_edits: Vec<TextEdit> = Vec::new();
    for d in diagnostics {
        if let Some(ref fix) = d.suggested_fix {
            for e in &fix.edits {
                all_edits.push(e.clone());
            }
        }
    }
    all_edits.sort_by(|a, b| {
        b.byte_start
            .cmp(&a.byte_start)
            .then_with(|| b.byte_end.cmp(&a.byte_end))
            .then_with(|| a.replacement.cmp(&b.replacement))
    });
    all_edits.dedup();
    let mut out = source.to_string();
    let mut last_start = out.len();
    let mut applied = 0usize;
    for e in &all_edits {
        if e.byte_start <= e.byte_end
            && e.byte_end <= out.len()
            && e.byte_end <= last_start
            && out.is_char_boundary(e.byte_start)
            && out.is_char_boundary(e.byte_end)
        {
            out.replace_range(e.byte_start..e.byte_end, &e.replacement);
            last_start = e.byte_start;
            applied += 1;
        }
    }
    (out, applied)
}

/// Computes 1-based `(line, col)` from a UTF-8 byte offset inside `source`.
pub fn byte_offset_to_line_col(source: &str, byte_offset: usize) -> (u32, u32) {
    let clamped = byte_offset.min(source.len());
    let mut line = 1u32;
    let mut col = 1u32;
    for (idx, ch) in source.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line = line.saturating_add(1);
            col = 1;
        } else {
            col = col.saturating_add(1);
        }
    }
    (line, col)
}

/// Computes UTF-8 byte offset from 1-based `(line, col)`.
pub fn line_col_to_byte_offset(source: &str, target_line: u32, target_col: u32) -> usize {
    let mut line = 1u32;
    let mut col = 1u32;
    for (idx, ch) in source.char_indices() {
        if line == target_line && col >= target_col {
            return idx;
        }
        if line > target_line {
            return idx;
        }
        if ch == '\n' {
            if line == target_line {
                return idx;
            }
            line = line.saturating_add(1);
            col = 1;
        } else {
            col = col.saturating_add(1);
        }
    }
    source.len()
}

/// Deterministic RFC 8259 JSON string escaper (`#![no_std]`).
pub fn push_json_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
}
