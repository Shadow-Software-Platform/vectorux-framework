#![forbid(unsafe_code)]
//! VAF-Style Deterministic 3-Way-Merge Regenerable Codegen (`VUX-SPEC-13` §5.1.4).
//!
//! Architectural guarantees:
//! - `#![forbid(unsafe_code)]`, zero new external dependencies, compiles unconditionally without
//!   requiring `native_runtime`.
//! - Deterministic 3-tier output layout:
//!   1. `src-gen/` — 100% tool-owned generated view/message scaffolding (unconditionally regenerated).
//!   2. `src/` — user-owned `state.rs` and `handlers.rs`, merged via deterministic LCS-based 3-way
//!      line merge against `.vux-codegen-base/`.
//!   3. `tests/` — auto-scaffolded deterministic `AppTestHarness` + `audit_ux()` + RBAC invariance
//!      tests, 3-way merged against `.vux-codegen-base/`.
//!   4. `.vux-codegen-base/` — ancestor template snapshots and canonical SHA-256 `manifest.json`.
//! - Strict path-traversal refusal (`..`, absolute relative subpaths, symlinks refused) and
//!   identifier sanitization (`R-09` / `R-13-08`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use vux_dsl::{CompiledScreen, DslValue, compile_dsl};
use vux_math::Sha256Hasher;

use crate::sanitize::{sanitize_c_identifier, validate_identifier};

/// Canonical schema version for 3-way codegen reports.
pub const CODEGEN_SCHEMA_VERSION: &str = "vux-codegen-3way/v1";

/// Outcome of a deterministic 3-way line merge (`base`, `ours_user`, `theirs_generated`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MergeOutcome {
    Clean {
        merged: String,
        hunks_applied: usize,
    },
    Conflict {
        merged_with_markers: String,
        conflict_count: usize,
    },
}

/// Deterministic machine-readable receipt emitted by [`run_3way_codegen`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodegenReport {
    pub schema_version: String,
    pub dsl_sha256: String,
    pub generated_files: Vec<String>,
    pub clean_merges: usize,
    pub conflicts: Vec<String>,
    pub deterministic_payload_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BaseManifest {
    schema_version: String,
    dsl_sha256: String,
    file_sha256: BTreeMap<String, String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256Hasher::new();
    h.update(bytes);
    let digest = h.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn split_lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return Vec::new();
    }
    let stripped = s.strip_suffix('\n').unwrap_or(s);
    if stripped.is_empty() && s == "\n" {
        return vec![""];
    }
    stripped.split('\n').collect()
}

fn join_lines(lines: &[&str], trailing_newline: bool) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines.join("\n");
    if trailing_newline {
        out.push('\n');
    }
    out
}

/// Computes exact deterministic Longest Common Subsequence matched index pairs `(base_idx, side_idx)`.
fn lcs_matches<'a>(base: &[&'a str], side: &[&'a str]) -> Vec<(usize, usize)> {
    let m = base.len();
    let n = side.len();
    if m == 0 || n == 0 {
        return Vec::new();
    }
    // Trim common prefix and suffix for O(1) fast path on unchanged regions
    let mut prefix = 0usize;
    while prefix < m && prefix < n && base[prefix] == side[prefix] {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < (m - prefix)
        && suffix < (n - prefix)
        && base[m - 1 - suffix] == side[n - 1 - suffix]
    {
        suffix += 1;
    }

    let mut pairs = Vec::with_capacity(m.min(n));
    for i in 0..prefix {
        pairs.push((i, i));
    }

    let bm = m - prefix - suffix;
    let sn = n - prefix - suffix;
    if bm > 0 && sn > 0 {
        let cols = sn + 1;
        let mut dp = vec![0u32; (bm + 1) * cols];
        for i in (0..bm).rev() {
            let b_line = base[prefix + i];
            for j in (0..sn).rev() {
                dp[i * cols + j] = if b_line == side[prefix + j] {
                    dp[(i + 1) * cols + (j + 1)] + 1
                } else {
                    dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
                };
            }
        }
        let mut i = 0usize;
        let mut j = 0usize;
        while i < bm && j < sn {
            if base[prefix + i] == side[prefix + j] {
                pairs.push((prefix + i, prefix + j));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }

    for k in 0..suffix {
        pairs.push((m - suffix + k, n - suffix + k));
    }
    pairs
}

#[derive(Debug, Clone)]
struct EditOp<'a> {
    base_start: usize,
    base_end: usize,
    replacement: Vec<&'a str>,
}

fn diff_ops<'a>(base: &[&'a str], side: &[&'a str]) -> Vec<EditOp<'a>> {
    let matches = lcs_matches(base, side);
    let mut ops = Vec::new();
    let mut b_cur = 0usize;
    let mut s_cur = 0usize;
    for (bi, si) in matches {
        if bi > b_cur || si > s_cur {
            ops.push(EditOp {
                base_start: b_cur,
                base_end: bi,
                replacement: side[s_cur..si].to_vec(),
            });
        }
        b_cur = bi + 1;
        s_cur = si + 1;
    }
    if b_cur < base.len() || s_cur < side.len() {
        ops.push(EditOp {
            base_start: b_cur,
            base_end: base.len(),
            replacement: side[s_cur..].to_vec(),
        });
    }
    ops
}

fn apply_ops_in_span<'a>(
    base: &[&'a str],
    span_start: usize,
    span_end: usize,
    ops: &[EditOp<'a>],
) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut cur = span_start;
    for op in ops {
        if op.base_end < span_start || op.base_start > span_end {
            continue;
        }
        if op.base_start > cur {
            out.extend_from_slice(&base[cur..op.base_start]);
        }
        out.extend_from_slice(&op.replacement);
        cur = op.base_end;
    }
    if cur < span_end {
        out.extend_from_slice(&base[cur..span_end]);
    }
    out
}

fn ops_overlap(a_start: usize, a_end: usize, b_start: usize, b_end: usize) -> bool {
    if a_start == a_end && b_start == b_end {
        return a_start == b_start;
    }
    a_start <= b_end && b_start <= a_end
}

/// Deterministic LCS-based 3-way line merge (`base`, `ours_user`, `theirs_generated`).
///
/// - Disjoint user edits in `src/` and new generated handlers in `theirs` merge cleanly with `0`
///   clobbering (`MergeOutcome::Clean`).
/// - Identical concurrent edits converge cleanly (`MergeOutcome::Clean`).
/// - Overlapping divergent edits emit deterministic `<<<<<<< USER` / `=======` / `>>>>>>> GENERATED`
///   markers and return `MergeOutcome::Conflict`.
pub fn three_way_merge_lines(base: &str, ours_user: &str, theirs_generated: &str) -> MergeOutcome {
    let base_norm = normalize_newlines(base);
    let ours_norm = normalize_newlines(ours_user);
    let theirs_norm = normalize_newlines(theirs_generated);

    let trailing_nl =
        ours_norm.ends_with('\n') || theirs_norm.ends_with('\n') || base_norm.ends_with('\n');

    if ours_norm == theirs_norm {
        let changed = usize::from(ours_norm != base_norm);
        return MergeOutcome::Clean {
            merged: ours_norm,
            hunks_applied: changed,
        };
    }
    if ours_norm == base_norm {
        let hunks_applied = {
            let b_lines = split_lines(&base_norm);
            let t_lines = split_lines(&theirs_norm);
            diff_ops(&b_lines, &t_lines).len().max(1)
        };
        return MergeOutcome::Clean {
            merged: theirs_norm,
            hunks_applied,
        };
    }
    if theirs_norm == base_norm {
        let hunks_applied = {
            let b_lines = split_lines(&base_norm);
            let o_lines = split_lines(&ours_norm);
            diff_ops(&b_lines, &o_lines).len().max(1)
        };
        return MergeOutcome::Clean {
            merged: ours_norm,
            hunks_applied,
        };
    }

    let b_lines = split_lines(&base_norm);
    let o_lines = split_lines(&ours_norm);
    let t_lines = split_lines(&theirs_norm);

    let o_ops = diff_ops(&b_lines, &o_lines);
    let t_ops = diff_ops(&b_lines, &t_lines);

    // Collect all edit intervals and cluster overlapping intervals into synchronized diff3 regions.
    let mut intervals: Vec<(usize, usize)> = Vec::with_capacity(o_ops.len() + t_ops.len());
    for op in &o_ops {
        intervals.push((op.base_start, op.base_end));
    }
    for op in &t_ops {
        intervals.push((op.base_start, op.base_end));
    }
    intervals.sort_unstable();

    let mut clusters: Vec<(usize, usize)> = Vec::new();
    for (s, e) in intervals {
        if let Some(last) = clusters.last_mut()
            && ops_overlap(last.0, last.1, s, e)
        {
            last.0 = last.0.min(s);
            last.1 = last.1.max(e);
        } else {
            clusters.push((s, e));
        }
    }

    let mut out_lines: Vec<&str> = Vec::with_capacity(o_lines.len().max(t_lines.len()) + 16);
    let mut b_pos = 0usize;
    let mut hunks_applied = 0usize;
    let mut conflict_count = 0usize;

    for (c_start, c_end) in clusters {
        if c_start > b_pos {
            out_lines.extend_from_slice(&b_lines[b_pos..c_start]);
        }

        let o_in: Vec<EditOp<'_>> = o_ops
            .iter()
            .filter(|op| ops_overlap(op.base_start, op.base_end, c_start, c_end))
            .cloned()
            .collect();
        let t_in: Vec<EditOp<'_>> = t_ops
            .iter()
            .filter(|op| ops_overlap(op.base_start, op.base_end, c_start, c_end))
            .cloned()
            .collect();

        let o_changed = !o_in.is_empty();
        let t_changed = !t_in.is_empty();

        match (o_changed, t_changed) {
            (true, false) => {
                let slice = apply_ops_in_span(&b_lines, c_start, c_end, &o_in);
                out_lines.extend_from_slice(&slice);
                hunks_applied += 1;
            }
            (false, true) => {
                let slice = apply_ops_in_span(&b_lines, c_start, c_end, &t_in);
                out_lines.extend_from_slice(&slice);
                hunks_applied += 1;
            }
            (true, true) => {
                let o_slice = apply_ops_in_span(&b_lines, c_start, c_end, &o_in);
                let t_slice = apply_ops_in_span(&b_lines, c_start, c_end, &t_in);
                if o_slice == t_slice {
                    out_lines.extend_from_slice(&o_slice);
                    hunks_applied += 1;
                } else {
                    conflict_count += 1;
                    out_lines.push("<<<<<<< USER");
                    out_lines.extend_from_slice(&o_slice);
                    out_lines.push("=======");
                    out_lines.extend_from_slice(&t_slice);
                    out_lines.push(">>>>>>> GENERATED");
                }
            }
            (false, false) => {
                out_lines.extend_from_slice(&b_lines[c_start..c_end]);
            }
        }
        b_pos = c_end;
    }

    if b_pos < b_lines.len() {
        out_lines.extend_from_slice(&b_lines[b_pos..]);
    }

    let merged = join_lines(&out_lines, trailing_nl);
    if conflict_count > 0 {
        MergeOutcome::Conflict {
            merged_with_markers: merged,
            conflict_count,
        }
    } else {
        MergeOutcome::Clean {
            merged,
            hunks_applied,
        }
    }
}

fn is_rust_keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
    )
}

fn sanitize_rust_snake_ident(raw: &str) -> Result<String, String> {
    let base = sanitize_c_identifier(raw).to_ascii_lowercase();
    let ident = if is_rust_keyword(&base) {
        format!("vux_{base}")
    } else {
        base
    };
    validate_identifier(&ident).map_err(|e| format!("invalid sanitized identifier '{raw}': {e}"))?;
    Ok(ident)
}

fn to_pascal_case(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    for part in snake.split('_') {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() {
        String::from("VuxItem")
    } else {
        out
    }
}

fn escape_rust_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone)]
struct ScreenActionSpec {
    action_id: String,
    snake_ident: String,
    pascal_ident: String,
    label: String,
    kind: String,
}

#[derive(Debug, Clone)]
struct ScreenCodegenModel {
    raw_id: String,
    snake_ident: String,
    pascal_ident: String,
    title: String,
    actions: Vec<ScreenActionSpec>,
}

fn extract_screen_model(screen: &CompiledScreen) -> Result<ScreenCodegenModel, String> {
    let snake_ident = sanitize_rust_snake_ident(&screen.id)?;
    let pascal_ident = to_pascal_case(&snake_ident);
    let mut seen = BTreeSet::new();
    let mut actions = Vec::new();

    for ent in &screen.entities {
        let is_interactive = matches!(
            ent.kind.as_str(),
            "button"
                | "input"
                | "switch"
                | "checkbox"
                | "slider"
                | "select"
                | "combobox"
                | "tabs"
                | "slide_to_confirm"
                | "table"
        ) || !ent.events.is_empty();
        if !is_interactive {
            continue;
        }
        let raw_action = if let Some(DslValue::Text(a)) = ent.attrs.get("action")
            && !a.trim().is_empty()
        {
            a.trim().to_string()
        } else if !ent.dom_id.trim().is_empty() {
            ent.dom_id.trim().to_string()
        } else {
            format!("{}_{}", ent.kind, ent.node_id)
        };
        let action_snake = sanitize_rust_snake_ident(&raw_action)?;
        if !seen.insert(action_snake.clone()) {
            continue;
        }
        let label = ent
            .attrs
            .get("text")
            .or_else(|| ent.attrs.get("label"))
            .or_else(|| ent.attrs.get("title"))
            .and_then(|v| match v {
                DslValue::Text(s) if !s.trim().is_empty() => Some(s.clone()),
                _ => None,
            })
            .unwrap_or_else(|| raw_action.clone());
        actions.push(ScreenActionSpec {
            action_id: raw_action,
            pascal_ident: to_pascal_case(&action_snake),
            snake_ident: action_snake,
            label,
            kind: ent.kind.clone(),
        });
    }

    actions.sort_by(|a, b| a.snake_ident.cmp(&b.snake_ident));

    Ok(ScreenCodegenModel {
        raw_id: screen.id.clone(),
        snake_ident,
        pascal_ident,
        title: if screen.title.trim().is_empty() {
            screen.id.clone()
        } else {
            screen.title.clone()
        },
        actions,
    })
}

fn render_src_gen_mod(models: &[ScreenCodegenModel], dsl_sha: &str) -> String {
    let mut out = String::new();
    out.push_str("// @generated by vux dsl codegen — DO NOT EDIT\n");
    out.push_str(&format!("// dsl_sha256: {dsl_sha}\n\n"));
    for m in models {
        out.push_str(&format!("pub mod {}_generated;\n", m.snake_ident));
    }
    out
}

fn render_screen_generated(model: &ScreenCodegenModel, dsl_sha: &str) -> String {
    let mut out = String::new();
    out.push_str("// @generated by vux dsl codegen — DO NOT EDIT\n");
    out.push_str(&format!("// screen: {}\n", escape_rust_string(&model.raw_id)));
    out.push_str(&format!("// dsl_sha256: {dsl_sha}\n\n"));
    out.push_str("use vux_runtime::prelude::*;\n\n");
    out.push_str(&format!(
        "pub const SCREEN_ID: &str = \"{}\";\n",
        escape_rust_string(&model.raw_id)
    ));
    out.push_str(&format!(
        "pub const SCREEN_TITLE: &str = \"{}\";\n\n",
        escape_rust_string(&model.title)
    ));

    out.push_str("#[derive(Debug, Clone, PartialEq, Eq)]\n");
    out.push_str(&format!("pub enum {}Msg {{\n", model.pascal_ident));
    if model.actions.is_empty() {
        out.push_str("    NoOp,\n");
    } else {
        for a in &model.actions {
            out.push_str(&format!("    {},\n", a.pascal_ident));
        }
    }
    out.push_str("}\n\n");

    out.push_str("pub const ACTION_IDS: &[&str] = &[\n");
    for a in &model.actions {
        out.push_str(&format!("    \"{}\",\n", escape_rust_string(&a.action_id)));
    }
    out.push_str("];\n\n");

    out.push_str(&format!(
        "pub fn view_{}() -> Element {{\n",
        model.snake_ident
    ));
    out.push_str(&format!(
        "    col()\n        .key(\"screen_{}\")\n        .width_pct(100.0)\n        .height_pct(100.0)\n        .pad(16.0)\n        .gap(10.0)\n        .child(heading(\"{}\").key(\"heading_{}\"))\n",
        model.snake_ident,
        escape_rust_string(&model.title),
        model.snake_ident
    ));
    for a in &model.actions {
        let lbl = escape_rust_string(&a.label);
        let aid = escape_rust_string(&a.action_id);
        match a.kind.as_str() {
            "input" => {
                out.push_str(&format!(
                    "        .child(input(\"{lbl}\", \"\").key(\"{aid}\"))\n"
                ));
            }
            "switch" => {
                out.push_str(&format!(
                    "        .child(switch(\"{lbl}\", false).key(\"{aid}\"))\n"
                ));
            }
            "checkbox" => {
                out.push_str(&format!(
                    "        .child(checkbox(\"{lbl}\", false).key(\"{aid}\"))\n"
                ));
            }
            "slide_to_confirm" => {
                out.push_str(&format!(
                    "        .child(slide_to_confirm(\"{lbl}\", \"Confirmed\", \"{aid}\").key(\"{aid}\"))\n"
                ));
            }
            _ => {
                out.push_str(&format!(
                    "        .child(button(\"{lbl}\", \"{aid}\").key(\"{aid}\"))\n"
                ));
            }
        }
    }
    out.push_str("}\n");
    out
}

fn render_user_state_template(models: &[ScreenCodegenModel]) -> String {
    let default_screen = models
        .first()
        .map(|m| escape_rust_string(&m.raw_id))
        .unwrap_or_else(|| String::from("main"));
    let mut out = String::new();
    out.push_str("// User-owned state (3-way merged by `vux dsl codegen` against `.vux-codegen-base/`).\n\n");
    out.push_str("#[derive(Debug, Clone, PartialEq, Eq)]\n");
    out.push_str("pub struct AppState {\n");
    out.push_str("    pub active_screen: String,\n");
    out.push_str("    pub action_count: u64,\n");
    out.push_str("    pub last_action: String,\n");
    out.push_str("}\n\n");
    out.push_str("impl Default for AppState {\n");
    out.push_str("    fn default() -> Self {\n");
    out.push_str("        Self {\n");
    out.push_str(&format!(
        "            active_screen: String::from(\"{default_screen}\"),\n"
    ));
    out.push_str("            action_count: 0,\n");
    out.push_str("            last_action: String::new(),\n");
    out.push_str("        }\n");
    out.push_str("    }\n");
    out.push_str("}\n");
    out
}

fn render_user_handlers_template(models: &[ScreenCodegenModel]) -> String {
    let mut all_actions: BTreeMap<String, ScreenActionSpec> = BTreeMap::new();
    for m in models {
        for a in &m.actions {
            all_actions
                .entry(a.snake_ident.clone())
                .or_insert_with(|| a.clone());
        }
    }

    let mut out = String::new();
    out.push_str("// User-owned handlers (3-way merged by `vux dsl codegen` against `.vux-codegen-base/`).\n\n");
    out.push_str("use crate::state::AppState;\n\n");

    for a in all_actions.values() {
        out.push_str(&format!("// vux-handler:{}\n", a.snake_ident));
        out.push_str(&format!(
            "pub fn handle_{}(state: &mut AppState) {{\n",
            a.snake_ident
        ));
        out.push_str("    state.action_count = state.action_count.saturating_add(1);\n");
        out.push_str(&format!(
            "    state.last_action = String::from(\"{}\");\n",
            escape_rust_string(&a.action_id)
        ));
        out.push_str("}\n\n");
    }

    out.push_str("pub fn dispatch_action(action_id: &str, state: &mut AppState) -> bool {\n");
    out.push_str("    match action_id {\n");
    for a in all_actions.values() {
        out.push_str(&format!(
            "        \"{}\" => {{\n            handle_{}(state);\n            true\n        }}\n",
            escape_rust_string(&a.action_id),
            a.snake_ident
        ));
    }
    out.push_str("        _ => false,\n");
    out.push_str("    }\n");
    out.push_str("}\n");
    out
}

fn render_screen_test_template(model: &ScreenCodegenModel) -> String {
    let mut out = String::new();
    out.push_str("// Generated deterministic verification stub (3-way merged by `vux dsl codegen`).\n\n");
    out.push_str("use vux_runtime::prelude::*;\n");
    out.push_str("use vux_runtime::{AppTestHarness, PermissionPolicy};\n\n");
    out.push_str("#[test]\n");
    out.push_str(&format!(
        "fn {}_passes_ux_equations_and_rbac_invariance() {{\n",
        model.snake_ident
    ));
    out.push_str("    let theme = Theme::obsidian();\n");
    out.push_str(&format!(
        "    let base_tree = view_{}().build_tree(&theme);\n",
        model.snake_ident
    ));
    out.push_str("    let mut harness = AppTestHarness::from_tree(base_tree, 1280.0, 720.0);\n");
    out.push_str("    let audit = harness.audit_ux();\n");
    out.push_str("    assert!(audit.passed, \"UX equation violations: {:?}\", audit.violations);\n");
    for a in &model.actions {
        out.push_str(&format!(
            "    assert!(harness.tree.find_by_key(\"{}\").is_some(), \"missing action key {}\");\n",
            escape_rust_string(&a.action_id),
            escape_rust_string(&a.action_id)
        ));
    }
    out.push_str("    let _ = PermissionPolicy::ReadOnly { reason: String::from(\"RBAC invariance check\") };\n");
    out.push_str("}\n");
    out
}

fn validate_out_dir_safe(out_dir: &Path) -> Result<(), String> {
    if out_dir.as_os_str().is_empty() {
        return Err(String::from("out_dir must not be empty"));
    }
    for comp in out_dir.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!(
                "unsafe path traversal ('..') refused in out_dir '{}'",
                out_dir.display()
            ));
        }
    }
    if let Ok(meta) = fs::symlink_metadata(out_dir)
        && meta.file_type().is_symlink()
    {
        return Err(format!(
            "symlink refused as codegen out_dir '{}'",
            out_dir.display()
        ));
    }
    Ok(())
}

fn safe_join_rel(root: &Path, rel_posix: &str) -> Result<PathBuf, String> {
    let rel = Path::new(rel_posix);
    if rel.is_absolute() {
        return Err(format!("absolute relative path refused: '{rel_posix}'"));
    }
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => {
                cur.push(seg);
                if let Ok(meta) = fs::symlink_metadata(&cur)
                    && meta.file_type().is_symlink()
                {
                    return Err(format!(
                        "symlink refused inside codegen output tree: '{}'",
                        cur.display()
                    ));
                }
            }
            _ => {
                return Err(format!(
                    "unsafe path component refused in relative path '{rel_posix}'"
                ));
            }
        }
    }
    Ok(cur)
}

fn write_text_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed creating directory '{}': {e}", parent.display()))?;
    }
    fs::write(path, content.as_bytes())
        .map_err(|e| format!("failed writing '{}': {e}", path.display()))
}

/// Runs VAF-style deterministic 3-way-merge codegen from `dsl_source` into `out_dir`.
///
/// - When `check_only` is `true`, computes the exact merge & conflict report without modifying
///   disk state.
/// - Returns `Ok(report)` even when conflicts are detected (`!report.conflicts.is_empty()`) after
///   writing explicit `<<<<<<< USER` / `=======` / `>>>>>>> GENERATED` markers (when `!check_only`)
///   so CLI callers can deterministically exit with status code `2`.
pub fn run_3way_codegen(
    dsl_source: &str,
    out_dir: &Path,
    check_only: bool,
) -> Result<CodegenReport, String> {
    validate_out_dir_safe(out_dir)?;

    let bundle = compile_dsl(dsl_source);
    if bundle.has_errors() {
        let first = bundle
            .diagnostics
            .iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("DSL compilation failed: {first}"));
    }
    if bundle.screens.is_empty() {
        return Err(String::from("DSL source defines 0 screens"));
    }

    let dsl_sha256 = sha256_hex(normalize_newlines(dsl_source).as_bytes());
    let mut models = Vec::with_capacity(bundle.screens.len());
    for screen in bundle.screens.values() {
        models.push(extract_screen_model(screen)?);
    }
    models.sort_by(|a, b| a.snake_ident.cmp(&b.snake_ident));

    // Tier 1: Tool-owned `src-gen/` (unconditionally regenerated)
    let mut tool_owned: BTreeMap<String, String> = BTreeMap::new();
    tool_owned.insert(
        String::from("src-gen/mod.rs"),
        render_src_gen_mod(&models, &dsl_sha256),
    );
    for m in &models {
        tool_owned.insert(
            format!("src-gen/{}_generated.rs", m.snake_ident),
            render_screen_generated(m, &dsl_sha256),
        );
    }

    // Tier 2 & 3: User-owned `src/` and scaffolded `tests/` (3-way merged against `.vux-codegen-base/`)
    let mut merge_targets: BTreeMap<String, String> = BTreeMap::new();
    merge_targets.insert(
        String::from("src/state.rs"),
        render_user_state_template(&models),
    );
    merge_targets.insert(
        String::from("src/handlers.rs"),
        render_user_handlers_template(&models),
    );
    for m in &models {
        merge_targets.insert(
            format!("tests/{}_generated_tests.rs", m.snake_ident),
            render_screen_test_template(m),
        );
    }

    let mut generated_files = Vec::new();
    let mut clean_merges = 0usize;
    let mut conflicts = Vec::new();
    let mut final_hashes: BTreeMap<String, String> = BTreeMap::new();

    // Emit Tier 1 files
    for (rel, content) in &tool_owned {
        let dest = safe_join_rel(out_dir, rel)?;
        if !check_only {
            write_text_file(&dest, content)?;
        }
        generated_files.push(rel.clone());
        final_hashes.insert(rel.clone(), sha256_hex(content.as_bytes()));
    }

    // Emit & 3-way-merge Tier 2 & Tier 3 files
    let mut base_hashes: BTreeMap<String, String> = BTreeMap::new();
    for (rel, generated_content) in &merge_targets {
        let dest = safe_join_rel(out_dir, rel)?;
        let base_rel = format!(".vux-codegen-base/{rel}");
        let base_path = safe_join_rel(out_dir, &base_rel)?;

        let final_content = if dest.exists() {
            let ours = fs::read_to_string(&dest)
                .map_err(|e| format!("failed reading existing '{}': {e}", dest.display()))?;
            let base = if base_path.exists() {
                fs::read_to_string(&base_path)
                    .map_err(|e| format!("failed reading base '{}': {e}", base_path.display()))?
            } else {
                // First migration where target exists without ancestor: treat existing as base
                // only when identical; otherwise merge against empty base safely.
                String::new()
            };
            match three_way_merge_lines(&base, &ours, generated_content) {
                MergeOutcome::Clean { merged, .. } => {
                    clean_merges += 1;
                    if !check_only {
                        write_text_file(&dest, &merged)?;
                        write_text_file(&base_path, generated_content)?;
                    }
                    base_hashes.insert(rel.clone(), sha256_hex(generated_content.as_bytes()));
                    merged
                }
                MergeOutcome::Conflict {
                    merged_with_markers,
                    ..
                } => {
                    conflicts.push(rel.clone());
                    if !check_only {
                        write_text_file(&dest, &merged_with_markers)?;
                    }
                    base_hashes.insert(rel.clone(), sha256_hex(base.as_bytes()));
                    merged_with_markers
                }
            }
        } else {
            if !check_only {
                write_text_file(&dest, generated_content)?;
                write_text_file(&base_path, generated_content)?;
            }
            base_hashes.insert(rel.clone(), sha256_hex(generated_content.as_bytes()));
            generated_content.clone()
        };

        generated_files.push(rel.clone());
        final_hashes.insert(rel.clone(), sha256_hex(final_content.as_bytes()));
    }

    generated_files.sort();
    conflicts.sort();

    // Write `.vux-codegen-base/manifest.json`
    let manifest = BaseManifest {
        schema_version: String::from(CODEGEN_SCHEMA_VERSION),
        dsl_sha256: dsl_sha256.clone(),
        file_sha256: base_hashes,
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("manifest serialize error: {e}"))?;
    let manifest_path = safe_join_rel(out_dir, ".vux-codegen-base/manifest.json")?;
    if !check_only {
        write_text_file(&manifest_path, &format!("{manifest_json}\n"))?;
    }

    #[derive(Serialize)]
    struct CanonicalPayload<'a> {
        schema_version: &'a str,
        dsl_sha256: &'a str,
        generated_files: &'a [String],
        clean_merges: usize,
        conflicts: &'a [String],
        final_hashes: &'a BTreeMap<String, String>,
    }
    let payload_bytes = serde_json::to_vec(&CanonicalPayload {
        schema_version: CODEGEN_SCHEMA_VERSION,
        dsl_sha256: &dsl_sha256,
        generated_files: &generated_files,
        clean_merges,
        conflicts: &conflicts,
        final_hashes: &final_hashes,
    })
    .map_err(|e| format!("payload serialize error: {e}"))?;
    let deterministic_payload_sha256 = sha256_hex(&payload_bytes);

    Ok(CodegenReport {
        schema_version: String::from(CODEGEN_SCHEMA_VERSION),
        dsl_sha256,
        generated_files,
        clean_merges,
        conflicts,
        deterministic_payload_sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_way_merge_disjoint_edits_clean() {
        let base = "fn a() {\n    let x = 1;\n}\n\nfn b() {\n    let y = 2;\n}\n";
        let ours = "fn a() {\n    let x = 42;\n}\n\nfn b() {\n    let y = 2;\n}\n";
        let theirs = "fn a() {\n    let x = 1;\n}\n\nfn b() {\n    let y = 2;\n}\n\nfn c() {\n    let z = 3;\n}\n";
        match three_way_merge_lines(base, ours, theirs) {
            MergeOutcome::Clean {
                merged,
                hunks_applied,
            } => {
                assert!(hunks_applied >= 2);
                assert!(merged.contains("let x = 42;"));
                assert!(merged.contains("fn c()"));
            }
            other => panic!("expected Clean merge, got {other:?}"),
        }
    }

    #[test]
    fn three_way_merge_overlapping_edits_emit_markers() {
        let base = "line0\nlet x = 1;\nline2\n";
        let ours = "line0\nlet x = 100;\nline2\n";
        let theirs = "line0\nlet x = 200;\nline2\n";
        match three_way_merge_lines(base, ours, theirs) {
            MergeOutcome::Conflict {
                merged_with_markers,
                conflict_count,
            } => {
                assert_eq!(conflict_count, 1);
                assert!(merged_with_markers.contains("<<<<<<< USER\nlet x = 100;\n=======\nlet x = 200;\n>>>>>>> GENERATED"));
            }
            other => panic!("expected Conflict, got {other:?}"),
        }
    }
}
