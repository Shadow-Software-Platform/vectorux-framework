//! CopilotKit **AG-UI** Streaming Event Protocol, Strict RFC 6902 JSON-Patch Engine,
//! and WHATWG SSE + NDJSON Partial-Stream Tolerant Frame Parser (`VUX-SPEC-09` ADR-21).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::a2ui::{
    A2uiError, A2uiMessage, A2uiSurface, A2uiSurfaceRegistry, check_json_value_budget,
    parse_a2ui_value_or_envelope, parse_rfc6901_array_index, parse_rfc6901_pointer,
    resolve_json_segments,
};
use crate::gate::{
    GenUiVerificationGate, VerificationGateFailure, VerifiedSurfaceReceipt, VerifiedUiSurface,
};
pub use crate::a2ui::{MAX_JSON_VALUE_BYTES, MAX_JSON_VALUE_DEPTH, MAX_JSON_VALUE_NODES};

/// Maximum buffered bytes across `pending_line_buf` + `sse_data_lines` before rejecting (4 MiB).
pub const MAX_PENDING_BUF_BYTES: usize = 4 * 1024 * 1024;
/// Maximum buffered `data:` lines per single SSE event (prevents empty-line amplification DoS).
pub const MAX_SSE_DATA_LINES: usize = 65_536;
/// Maximum retained transcript bytes in [`AguiStreamSession`] (1 MiB).
pub const MAX_TRANSCRIPT_BYTES: usize = 1024 * 1024;
/// Maximum tracked concurrent/historical tool calls in [`AguiStreamSession`].
pub const MAX_TOOL_CALLS: usize = 256;
/// Maximum operations permitted in a single RFC 6902 JSON-Patch array.
pub const MAX_PATCH_OPS: usize = 1_024;
/// Maximum byte length of a single `TOOL_CALL_RESULT` content payload (`VUX-SPEC-14` §1.1.2).
pub const MAX_TOOL_RESULT_BYTES: usize = 65_536;
/// Maximum chat messages retained in `MESSAGES_SNAPSHOT` (`VUX-SPEC-14` §1.1.2).
pub const MAX_MESSAGES_SNAPSHOT: usize = 1_024;
/// Maximum concurrent active/completed workflow steps tracked per session.
pub const MAX_ACTIVE_STEPS: usize = 128;
/// Maximum distinct activity snapshots tracked per session.
pub const MAX_ACTIVITIES: usize = 256;
/// Maximum distinct reasoning traces tracked per session.
pub const MAX_REASONING_TRACES: usize = 256;
/// Maximum bytes accumulated per reasoning message ID.
pub const MAX_REASONING_BYTES_PER_MSG: usize = 65_536;

fn default_true_agui() -> bool {
    true
}

/// Errors emitted during AG-UI JSON-Patch or event ingestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AguiError {
    PatchPathNotFound(String),
    PatchTestFailed { path: String },
    InvalidPointer(String),
    InvalidEventPayload(String),
    A2ui(A2uiError),
}

impl core::fmt::Display for AguiError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::PatchPathNotFound(p) => write!(f, "RFC 6902 patch path not found: '{p}'"),
            Self::PatchTestFailed { path } => write!(f, "RFC 6902 test op failed at '{path}'"),
            Self::InvalidPointer(p) => write!(f, "invalid JSON pointer '{p}'"),
            Self::InvalidEventPayload(m) => write!(f, "invalid AG-UI payload: {m}"),
            Self::A2ui(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for AguiError {}

impl From<A2uiError> for AguiError {
    fn from(e: A2uiError) -> Self {
        Self::A2ui(e)
    }
}

/// Real RFC 6902 JSON-Patch operations (`add`, `remove`, `replace`, `move`, `copy`, `test`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum JsonPatchOp {
    Add { path: String, value: Value },
    Remove { path: String },
    Replace { path: String, value: Value },
    Move { from: String, path: String },
    Copy { from: String, path: String },
    Test { path: String, value: Value },
}

fn agui_check_budget(
    val: &Value,
    base_depth: usize,
    max_nodes: usize,
    max_bytes: usize,
    max_depth: usize,
) -> Result<(usize, usize), AguiError> {
    check_json_value_budget(val, base_depth, max_nodes, max_bytes, max_depth)
        .map_err(AguiError::InvalidEventPayload)
}

/// Computes `(replaced_nodes, replaced_bytes, added_key_bytes)` for an RFC 6902 `add` at `path_segs`.
fn add_budget_delta(
    staged: &Value,
    path_segs: &[String],
    cur_nodes: usize,
    cur_bytes: usize,
) -> (usize, usize, usize) {
    if path_segs.is_empty() {
        return (cur_nodes, cur_bytes, 0);
    }
    let parent = resolve_json_segments(staged, &path_segs[..path_segs.len() - 1]);
    let last = &path_segs[path_segs.len() - 1];
    if let Some(Value::Object(map)) = parent {
        if let Some(existing) = map.get(last) {
            let (rn, rb) = check_json_value_budget(
                existing,
                0,
                MAX_JSON_VALUE_NODES,
                MAX_JSON_VALUE_BYTES,
                MAX_JSON_VALUE_DEPTH,
            )
            .unwrap_or((0, 0));
            (rn, rb, 0)
        } else {
            (0, 0, last.len())
        }
    } else {
        (0, 0, 0)
    }
}

/// Applies a strict RFC 6902 JSON-Patch sequence **atomically** (clones before committing so failed
/// patches never leave half-mutated agent state, and enforces op/node/byte/depth budgets BEFORE cloning!).
pub fn apply_json_patch(target: &mut Value, ops: &[JsonPatchOp]) -> Result<(), AguiError> {
    if ops.len() > MAX_PATCH_OPS {
        return Err(AguiError::InvalidEventPayload(format!(
            "RFC 6902 patch op count {} exceeds MAX_PATCH_OPS ({MAX_PATCH_OPS})",
            ops.len()
        )));
    }
    let (mut cur_nodes, mut cur_bytes) = agui_check_budget(
        target,
        0,
        MAX_JSON_VALUE_NODES,
        MAX_JSON_VALUE_BYTES,
        MAX_JSON_VALUE_DEPTH,
    )?;
    let mut staged = target.clone();
    for op in ops {
        match op {
            JsonPatchOp::Add { path, value } => {
                let path_segs = parse_rfc6901_pointer(path)
                    .map_err(|_| AguiError::InvalidPointer(path.clone()))?;
                let (add_nodes, add_bytes) = agui_check_budget(
                    value,
                    path_segs.len(),
                    MAX_JSON_VALUE_NODES,
                    MAX_JSON_VALUE_BYTES,
                    MAX_JSON_VALUE_DEPTH,
                )?;
                let (rep_nodes, rep_bytes, add_key_bytes) =
                    add_budget_delta(&staged, &path_segs, cur_nodes, cur_bytes);
                let next_nodes = cur_nodes
                    .saturating_sub(rep_nodes)
                    .saturating_add(add_nodes);
                let next_bytes = cur_bytes
                    .saturating_sub(rep_bytes)
                    .saturating_add(add_bytes)
                    .saturating_add(add_key_bytes);
                if next_nodes > MAX_JSON_VALUE_NODES {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "RFC 6902 add exceeds MAX_JSON_VALUE_NODES ({MAX_JSON_VALUE_NODES})"
                    )));
                }
                if next_bytes > MAX_JSON_VALUE_BYTES {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "RFC 6902 add exceeds MAX_JSON_VALUE_BYTES ({MAX_JSON_VALUE_BYTES})"
                    )));
                }
                patch_add(&mut staged, path, value.clone())?;
                cur_nodes = next_nodes;
                cur_bytes = next_bytes;
            }
            JsonPatchOp::Replace { path, value } => {
                let path_segs = parse_rfc6901_pointer(path)
                    .map_err(|_| AguiError::InvalidPointer(path.clone()))?;
                let (add_nodes, add_bytes) = agui_check_budget(
                    value,
                    path_segs.len(),
                    MAX_JSON_VALUE_NODES,
                    MAX_JSON_VALUE_BYTES,
                    MAX_JSON_VALUE_DEPTH,
                )?;
                let (old_nodes, old_bytes) = resolve_json_segments(&staged, &path_segs)
                    .and_then(|v| {
                        check_json_value_budget(
                            v,
                            0,
                            MAX_JSON_VALUE_NODES,
                            MAX_JSON_VALUE_BYTES,
                            MAX_JSON_VALUE_DEPTH,
                        )
                        .ok()
                    })
                    .unwrap_or((0, 0));
                let next_nodes = cur_nodes
                    .saturating_sub(old_nodes)
                    .saturating_add(add_nodes);
                let next_bytes = cur_bytes
                    .saturating_sub(old_bytes)
                    .saturating_add(add_bytes);
                if next_nodes > MAX_JSON_VALUE_NODES {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "RFC 6902 replace exceeds MAX_JSON_VALUE_NODES ({MAX_JSON_VALUE_NODES})"
                    )));
                }
                if next_bytes > MAX_JSON_VALUE_BYTES {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "RFC 6902 replace exceeds MAX_JSON_VALUE_BYTES ({MAX_JSON_VALUE_BYTES})"
                    )));
                }
                patch_replace(&mut staged, path, value.clone())?;
                cur_nodes = next_nodes;
                cur_bytes = next_bytes;
            }
            JsonPatchOp::Remove { path } => {
                let path_segs = parse_rfc6901_pointer(path)
                    .map_err(|_| AguiError::InvalidPointer(path.clone()))?;
                let rem_key_bytes = if !path_segs.is_empty()
                    && matches!(
                        resolve_json_segments(&staged, &path_segs[..path_segs.len() - 1]),
                        Some(Value::Object(_))
                    )
                {
                    path_segs[path_segs.len() - 1].len()
                } else {
                    0
                };
                let removed = remove_json_pointer(&mut staged, path)?;
                let (rem_nodes, rem_bytes) = check_json_value_budget(
                    &removed,
                    0,
                    MAX_JSON_VALUE_NODES,
                    MAX_JSON_VALUE_BYTES,
                    MAX_JSON_VALUE_DEPTH,
                )
                .unwrap_or((0, 0));
                cur_nodes = cur_nodes.saturating_sub(rem_nodes);
                cur_bytes = cur_bytes.saturating_sub(rem_bytes.saturating_add(rem_key_bytes));
            }
            JsonPatchOp::Move { from, path } => {
                let from_segs = parse_rfc6901_pointer(from)
                    .map_err(|_| AguiError::InvalidPointer(from.clone()))?;
                let path_segs = parse_rfc6901_pointer(path)
                    .map_err(|_| AguiError::InvalidPointer(path.clone()))?;
                // RFC 6902 §4.4: `from` MUST NOT be a proper prefix of `path`
                if from_segs.len() < path_segs.len() && path_segs[..from_segs.len()] == from_segs[..]
                {
                    return Err(AguiError::InvalidPointer(format!(
                        "RFC 6902 move cannot relocate '{from}' into its own descendant '{path}'"
                    )));
                }
                if from_segs == path_segs {
                    if resolve_json_segments(&staged, &from_segs).is_none() {
                        return Err(AguiError::PatchPathNotFound(from.clone()));
                    }
                } else {
                    let src_ref = resolve_json_segments(&staged, &from_segs)
                        .ok_or_else(|| AguiError::PatchPathNotFound(from.clone()))?;
                    let (src_nodes, src_bytes) = agui_check_budget(
                        src_ref,
                        path_segs.len(),
                        MAX_JSON_VALUE_NODES,
                        MAX_JSON_VALUE_BYTES,
                        MAX_JSON_VALUE_DEPTH,
                    )?;
                    let from_key_bytes = if !from_segs.is_empty()
                        && matches!(
                            resolve_json_segments(&staged, &from_segs[..from_segs.len() - 1]),
                            Some(Value::Object(_))
                        )
                    {
                        from_segs[from_segs.len() - 1].len()
                    } else {
                        0
                    };
                    let moved = remove_json_pointer(&mut staged, from)?;
                    let mid_nodes = cur_nodes.saturating_sub(src_nodes);
                    let mid_bytes =
                        cur_bytes.saturating_sub(src_bytes.saturating_add(from_key_bytes));
                    let (rep_nodes, rep_bytes, add_key_bytes) =
                        add_budget_delta(&staged, &path_segs, mid_nodes, mid_bytes);
                    let next_nodes = mid_nodes
                        .saturating_sub(rep_nodes)
                        .saturating_add(src_nodes);
                    let next_bytes = mid_bytes
                        .saturating_sub(rep_bytes)
                        .saturating_add(src_bytes)
                        .saturating_add(add_key_bytes);
                    if next_nodes > MAX_JSON_VALUE_NODES {
                        return Err(AguiError::InvalidEventPayload(format!(
                            "RFC 6902 move exceeds MAX_JSON_VALUE_NODES ({MAX_JSON_VALUE_NODES})"
                        )));
                    }
                    if next_bytes > MAX_JSON_VALUE_BYTES {
                        return Err(AguiError::InvalidEventPayload(format!(
                            "RFC 6902 move exceeds MAX_JSON_VALUE_BYTES ({MAX_JSON_VALUE_BYTES})"
                        )));
                    }
                    patch_add(&mut staged, path, moved)?;
                    cur_nodes = next_nodes;
                    cur_bytes = next_bytes;
                }
            }
            JsonPatchOp::Copy { from, path } => {
                let from_segs = parse_rfc6901_pointer(from)
                    .map_err(|_| AguiError::InvalidPointer(from.clone()))?;
                let path_segs = parse_rfc6901_pointer(path)
                    .map_err(|_| AguiError::InvalidPointer(path.clone()))?;
                // Check node, byte & depth budgets by reference BEFORE cloning (defeats 2^N copy OOM bomb!)
                let src_ref = resolve_json_segments(&staged, &from_segs)
                    .ok_or_else(|| AguiError::PatchPathNotFound(from.clone()))?;
                let (rep_nodes, rep_bytes, add_key_bytes) =
                    add_budget_delta(&staged, &path_segs, cur_nodes, cur_bytes);
                let base_nodes = cur_nodes.saturating_sub(rep_nodes);
                let base_bytes = cur_bytes
                    .saturating_sub(rep_bytes)
                    .saturating_add(add_key_bytes);
                if base_bytes > MAX_JSON_VALUE_BYTES {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "RFC 6902 copy exceeds MAX_JSON_VALUE_BYTES ({MAX_JSON_VALUE_BYTES})"
                    )));
                }
                let (copy_nodes, copy_bytes) = agui_check_budget(
                    src_ref,
                    path_segs.len(),
                    MAX_JSON_VALUE_NODES.saturating_sub(base_nodes),
                    MAX_JSON_VALUE_BYTES.saturating_sub(base_bytes),
                    MAX_JSON_VALUE_DEPTH,
                )?;
                let copied = src_ref.clone();
                patch_add(&mut staged, path, copied)?;
                cur_nodes = base_nodes.saturating_add(copy_nodes);
                cur_bytes = base_bytes.saturating_add(copy_bytes);
            }
            JsonPatchOp::Test { path, value } => {
                let path_segs = parse_rfc6901_pointer(path)
                    .map_err(|_| AguiError::InvalidPointer(path.clone()))?;
                let cur = resolve_json_segments(&staged, &path_segs)
                    .ok_or_else(|| AguiError::PatchPathNotFound(path.clone()))?;
                if !rfc6902_value_eq(cur, value) {
                    return Err(AguiError::PatchTestFailed { path: path.clone() });
                }
            }
        }
    }
    *target = staged;
    Ok(())
}

/// RFC 6902 §4.1 `add`: does NOT auto-vivify missing intermediate parents, and INSERTS into arrays
/// (shifting existing elements right) rather than overwriting!
fn patch_add(root: &mut Value, pointer: &str, val: Value) -> Result<(), AguiError> {
    let segs = parse_rfc6901_pointer(pointer)
        .map_err(|_| AguiError::InvalidPointer(pointer.to_string()))?;
    if segs.is_empty() {
        *root = val;
        return Ok(());
    }
    let parent = navigate_parent_mut(root, &segs[..segs.len() - 1], pointer)?;
    let last = &segs[segs.len() - 1];
    match parent {
        Value::Object(map) => {
            map.insert(last.clone(), val);
            Ok(())
        }
        Value::Array(arr) => {
            if last == "-" {
                arr.push(val);
                return Ok(());
            }
            let i = parse_rfc6901_array_index(last)
                .ok_or_else(|| AguiError::InvalidPointer(pointer.to_string()))?;
            if i > arr.len() {
                return Err(AguiError::PatchPathNotFound(pointer.to_string()));
            }
            arr.insert(i, val);
            Ok(())
        }
        _ => Err(AguiError::PatchPathNotFound(pointer.to_string())),
    }
}

/// RFC 6902 §4.3 `replace`: target location MUST already exist (rejects `"-"` on arrays).
fn patch_replace(root: &mut Value, pointer: &str, val: Value) -> Result<(), AguiError> {
    let segs = parse_rfc6901_pointer(pointer)
        .map_err(|_| AguiError::InvalidPointer(pointer.to_string()))?;
    if segs.is_empty() {
        *root = val;
        return Ok(());
    }
    let parent = navigate_parent_mut(root, &segs[..segs.len() - 1], pointer)?;
    let last = &segs[segs.len() - 1];
    match parent {
        Value::Object(map) => {
            let slot = map
                .get_mut(last)
                .ok_or_else(|| AguiError::PatchPathNotFound(pointer.to_string()))?;
            *slot = val;
            Ok(())
        }
        Value::Array(arr) => {
            let i = parse_rfc6901_array_index(last)
                .ok_or_else(|| AguiError::InvalidPointer(pointer.to_string()))?;
            let slot = arr
                .get_mut(i)
                .ok_or_else(|| AguiError::PatchPathNotFound(pointer.to_string()))?;
            *slot = val;
            Ok(())
        }
        _ => Err(AguiError::PatchPathNotFound(pointer.to_string())),
    }
}

fn navigate_parent_mut<'a>(
    root: &'a mut Value,
    parent_segs: &[String],
    full_pointer: &str,
) -> Result<&'a mut Value, AguiError> {
    let mut cur = root;
    for seg in parent_segs {
        match cur {
            Value::Object(map) => {
                cur = map
                    .get_mut(seg)
                    .ok_or_else(|| AguiError::PatchPathNotFound(full_pointer.to_string()))?;
            }
            Value::Array(arr) => {
                let i = parse_rfc6901_array_index(seg)
                    .ok_or_else(|| AguiError::InvalidPointer(full_pointer.to_string()))?;
                cur = arr
                    .get_mut(i)
                    .ok_or_else(|| AguiError::PatchPathNotFound(full_pointer.to_string()))?;
            }
            _ => return Err(AguiError::PatchPathNotFound(full_pointer.to_string())),
        }
    }
    Ok(cur)
}

fn remove_json_pointer(root: &mut Value, pointer: &str) -> Result<Value, AguiError> {
    let segs = parse_rfc6901_pointer(pointer)
        .map_err(|_| AguiError::InvalidPointer(pointer.to_string()))?;
    if segs.is_empty() {
        return Err(AguiError::InvalidPointer(pointer.to_string()));
    }
    let parent = navigate_parent_mut(root, &segs[..segs.len() - 1], pointer)?;
    let last = &segs[segs.len() - 1];
    match parent {
        Value::Object(map) => map
            .remove(last)
            .ok_or_else(|| AguiError::PatchPathNotFound(pointer.to_string())),
        Value::Array(arr) => {
            let i = parse_rfc6901_array_index(last)
                .ok_or_else(|| AguiError::InvalidPointer(pointer.to_string()))?;
            if i >= arr.len() {
                return Err(AguiError::PatchPathNotFound(pointer.to_string()));
            }
            Ok(arr.remove(i))
        }
        _ => Err(AguiError::PatchPathNotFound(pointer.to_string())),
    }
}

/// Lossless exact equality between `i64` and `f64` (never rounds 53-bit+ integers into false equality).
fn i64_eq_f64(i: i64, f: f64) -> bool {
    // 2^63 = 9223372036854775808.0 is exact in f64; every integral f64 in [i64::MIN, 2^63)
    // converts back to its exact mathematical i64 value without precision loss.
    f.is_finite()
        && f.fract() == 0.0
        && f >= (i64::MIN as f64)
        && f < 9_223_372_036_854_775_808.0_f64
        && (f as i64) == i
}

/// Lossless exact equality between `u64` and `f64`.
fn u64_eq_f64(u: u64, f: f64) -> bool {
    // 2^64 = 18446744073709551616.0 is exact in f64.
    f.is_finite()
        && f.fract() == 0.0
        && (0.0..18_446_744_073_709_551_616.0_f64).contains(&f)
        && (f as u64) == u
}

/// RFC 6902 §4.6 JSON value equality (exact mathematical equality across i64/u64/f64: `1 == 1.0`, `0 == -0.0`,
/// while strictly distinguishing `9007199254740993 != 9007199254740992.0`).
fn rfc6902_value_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => {
            if x == y {
                return true;
            }
            if let (Some(xi), Some(yi)) = (x.as_i64(), y.as_i64()) {
                return xi == yi;
            }
            if let (Some(xu), Some(yu)) = (x.as_u64(), y.as_u64()) {
                return xu == yu;
            }
            if let (Some(xi), Some(yu)) = (x.as_i64(), y.as_u64()) {
                return xi >= 0 && (xi as u64) == yu;
            }
            if let (Some(xu), Some(yi)) = (x.as_u64(), y.as_i64()) {
                return yi >= 0 && xu == (yi as u64);
            }
            if let (Some(xi), Some(yf)) = (x.as_i64(), y.as_f64()) {
                return i64_eq_f64(xi, yf);
            }
            if let (Some(xf), Some(yi)) = (x.as_f64(), y.as_i64()) {
                return i64_eq_f64(yi, xf);
            }
            if let (Some(xu), Some(yf)) = (x.as_u64(), y.as_f64()) {
                return u64_eq_f64(xu, yf);
            }
            if let (Some(xf), Some(yu)) = (x.as_f64(), y.as_u64()) {
                return u64_eq_f64(yu, xf);
            }
            match (x.as_f64(), y.as_f64()) {
                (Some(xf), Some(yf)) => xf == yf,
                _ => false,
            }
        }
        (Value::Array(xa), Value::Array(ya)) => {
            xa.len() == ya.len() && xa.iter().zip(ya.iter()).all(|(x, y)| rfc6902_value_eq(x, y))
        }
        (Value::Object(xo), Value::Object(yo)) => {
            xo.len() == yo.len()
                && xo
                    .iter()
                    .all(|(k, v)| yo.get(k).is_some_and(|yv| rfc6902_value_eq(v, yv)))
        }
        _ => false,
    }
}

/// Outcome status attached to CopilotKit AG-UI 1.0 `RUN_FINISHED` events (`VUX-SPEC-14` §1.1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AguiRunOutcome {
    Success,
    Interrupt,
    Cancelled,
}

/// Human-in-the-loop (HITL) interrupt contract emitted by `RUN_FINISHED(outcome="interrupt")`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AguiInterruptPayload {
    pub interrupt_id: String,
    pub reason: String,
    #[serde(default)]
    pub payload: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_action: Option<String>,
}

/// Deterministic resume payload produced by [`AguiStreamSession::resume_run`] to continue an interrupted run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AguiResumeEnvelope {
    pub thread_id: Option<String>,
    pub run_id: Option<String>,
    pub interrupt_id: String,
    pub response: Value,
}

/// Canonical chat message record carried by AG-UI 1.0 `MESSAGES_SNAPSHOT`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AguiChatMessage {
    pub id: String,
    pub role: String,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Authoritative lifecycle state of an [`AguiStreamSession`] including HITL interrupt/resume.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum AguiRunState {
    #[default]
    Idle,
    Active,
    Completed {
        outcome: AguiRunOutcome,
    },
    Interrupted {
        interrupt: AguiInterruptPayload,
    },
    Failed {
        message: String,
    },
}

/// Core CopilotKit **AG-UI 1.0** streaming lifecycle, reasoning, activity, HITL & state-sync events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AguiEvent {
    #[serde(rename = "RUN_STARTED", rename_all = "camelCase")]
    RunStarted { thread_id: String, run_id: String },
    #[serde(rename = "RUN_FINISHED", rename_all = "camelCase")]
    RunFinished {
        thread_id: String,
        run_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<AguiRunOutcome>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interrupt: Option<AguiInterruptPayload>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<Value>,
    },
    #[serde(rename = "RUN_ERROR", rename_all = "camelCase")]
    RunError {
        message: String,
        #[serde(default)]
        code: Option<String>,
    },
    #[serde(rename = "STEP_STARTED", rename_all = "camelCase")]
    StepStarted { step_name: String },
    #[serde(rename = "STEP_FINISHED", rename_all = "camelCase")]
    StepFinished { step_name: String },
    #[serde(rename = "STATE_SNAPSHOT", rename_all = "camelCase")]
    StateSnapshot {
        #[serde(default)]
        surface_id: Option<String>,
        snapshot: Value,
    },
    #[serde(rename = "STATE_DELTA", rename_all = "camelCase")]
    StateDelta {
        #[serde(default)]
        surface_id: Option<String>,
        delta: Vec<JsonPatchOp>,
    },
    #[serde(rename = "TEXT_MESSAGE_CONTENT", rename_all = "camelCase")]
    TextMessageContent { message_id: String, delta: String },
    #[serde(rename = "TOOL_CALL_START", rename_all = "camelCase")]
    ToolCallStart {
        tool_call_id: String,
        tool_call_name: String,
    },
    #[serde(rename = "TOOL_CALL_ARGS", rename_all = "camelCase")]
    ToolCallArgs { tool_call_id: String, delta: String },
    #[serde(rename = "TOOL_CALL_END", rename_all = "camelCase")]
    ToolCallEnd { tool_call_id: String },
    #[serde(rename = "TOOL_CALL_RESULT", rename_all = "camelCase")]
    ToolCallResult {
        message_id: String,
        tool_call_id: String,
        content: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
    },
    #[serde(rename = "ACTIVITY_SNAPSHOT", rename_all = "camelCase")]
    ActivitySnapshot {
        message_id: String,
        activity_type: String,
        content: Value,
        #[serde(default = "default_true_agui")]
        replace: bool,
    },
    #[serde(rename = "ACTIVITY_DELTA", rename_all = "camelCase")]
    ActivityDelta {
        message_id: String,
        activity_type: String,
        patch: Vec<JsonPatchOp>,
    },
    #[serde(rename = "REASONING_START", rename_all = "camelCase")]
    ReasoningStart { message_id: String },
    #[serde(rename = "REASONING_MESSAGE_CONTENT", rename_all = "camelCase")]
    ReasoningMessageContent { message_id: String, delta: String },
    #[serde(rename = "REASONING_END", rename_all = "camelCase")]
    ReasoningEnd { message_id: String },
    #[serde(rename = "MESSAGES_SNAPSHOT", rename_all = "camelCase")]
    MessagesSnapshot { messages: Vec<AguiChatMessage> },
    #[serde(rename = "CUSTOM", rename_all = "camelCase")]
    Custom { name: String, value: Value },
}

/// Tracked AG-UI tool-call state (`TOOL_CALL_START` -> `TOOL_CALL_ARGS` -> `TOOL_CALL_END`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedToolCall {
    pub name: String,
    pub args_buf: String,
    pub args_truncated: bool,
    pub finished: bool,
}

/// Errors emitted by transactional verified AG-UI session commits.
#[derive(Debug, Clone)]
pub enum AguiTransactionError {
    Agui(AguiError),
    GateRejected {
        surface_id: String,
        failure: VerificationGateFailure,
    },
}

impl core::fmt::Display for AguiTransactionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Agui(e) => write!(f, "{e}"),
            Self::GateRejected { surface_id, failure } => {
                write!(f, "transaction rolled back: surface '{surface_id}' failed gate: {failure}")
            }
        }
    }
}

impl std::error::Error for AguiTransactionError {}

impl From<AguiError> for AguiTransactionError {
    fn from(e: AguiError) -> Self {
        Self::Agui(e)
    }
}

/// Atomic staging transaction over [`AguiStreamSession`] (`VUX-SPEC-12` P0.2 / `VUX-STRESS-01`).
///
/// Stages all `shared_state` and `A2uiSurfaceRegistry` updates off the live session; commits ONLY
/// after every touched live surface passes [`GenUiVerificationGate::verify_and_seal`].
pub struct AguiSessionTransaction {
    staged_shared_state: Value,
    staged_registry: A2uiSurfaceRegistry,
    staged_detached: BTreeSet<String>,
    staged_deleted: BTreeSet<String>,
    touched_surfaces: BTreeSet<String>,
    events_applied: usize,
    stale_deltas_ignored: usize,
}

impl AguiSessionTransaction {
    /// Stages an [`AguiEvent`] inside this isolated transaction without mutating the live session.
    pub fn apply_event(&mut self, event: AguiEvent) -> Result<(), AguiError> {
        match event {
            AguiEvent::StateSnapshot {
                surface_id,
                snapshot,
            } => {
                agui_check_budget(
                    &snapshot,
                    0,
                    MAX_JSON_VALUE_NODES,
                    MAX_JSON_VALUE_BYTES,
                    MAX_JSON_VALUE_DEPTH,
                )?;
                if let Some(sid) = surface_id.as_deref() {
                    if self.staged_deleted.contains(sid)
                        && !self.staged_registry.surfaces.contains_key(sid)
                    {
                        self.stale_deltas_ignored += 1;
                        return Ok(());
                    }
                    let surf = self
                        .staged_registry
                        .surfaces
                        .get_mut(sid)
                        .ok_or_else(|| AguiError::A2ui(A2uiError::UnknownSurface(sid.to_string())))?;
                    surf.data_model = snapshot;
                    surf.revision = surf.revision.saturating_add(1);
                    self.staged_detached.insert(sid.to_string());
                    self.touched_surfaces.insert(sid.to_string());
                } else {
                    self.staged_shared_state = snapshot.clone();
                    for (sid, surf) in &mut self.staged_registry.surfaces {
                        if !self.staged_detached.contains(sid) {
                            surf.data_model = snapshot.clone();
                            surf.revision = surf.revision.saturating_add(1);
                            self.touched_surfaces.insert(sid.clone());
                        }
                    }
                }
            }
            AguiEvent::StateDelta { surface_id, delta } => {
                if let Some(sid) = surface_id.as_deref() {
                    if self.staged_deleted.contains(sid)
                        && !self.staged_registry.surfaces.contains_key(sid)
                    {
                        self.stale_deltas_ignored += 1;
                        return Ok(());
                    }
                    let surf = self
                        .staged_registry
                        .surfaces
                        .get_mut(sid)
                        .ok_or_else(|| AguiError::A2ui(A2uiError::UnknownSurface(sid.to_string())))?;
                    apply_json_patch(&mut surf.data_model, &delta)?;
                    surf.revision = surf.revision.saturating_add(1);
                    self.staged_detached.insert(sid.to_string());
                    self.touched_surfaces.insert(sid.to_string());
                } else {
                    let mut next_shared = self.staged_shared_state.clone();
                    apply_json_patch(&mut next_shared, &delta)?;
                    let mut next_reg = self.staged_registry.clone();
                    let mut touched = Vec::new();
                    for (sid, surf) in &mut next_reg.surfaces {
                        if !self.staged_detached.contains(sid)
                            && apply_json_patch(&mut surf.data_model, &delta).is_ok()
                        {
                            surf.revision = surf.revision.saturating_add(1);
                            touched.push(sid.clone());
                        }
                    }
                    self.staged_shared_state = next_shared;
                    self.staged_registry = next_reg;
                    self.touched_surfaces.extend(touched);
                }
            }
            AguiEvent::Custom { name, value } if name.eq_ignore_ascii_case("a2ui") => {
                let messages = parse_custom_a2ui_messages(value)?;
                for msg in messages {
                    self.apply_a2ui_message(msg)?;
                }
            }
            _ => {}
        }
        self.events_applied += 1;
        Ok(())
    }

    /// Stages a direct [`A2uiMessage`] inside this transaction.
    pub fn apply_a2ui_message(&mut self, msg: A2uiMessage) -> Result<Option<String>, AguiError> {
        let is_create = matches!(msg, A2uiMessage::CreateSurface { .. });
        let is_update_dm = matches!(msg, A2uiMessage::UpdateDataModel { .. });
        let is_delete = matches!(msg, A2uiMessage::DeleteSurface { .. });
        let has_shared = !self.staged_shared_state.is_null()
            && self.staged_shared_state != Value::Object(serde_json::Map::new());
        let sid_opt = self.staged_registry.apply_message(msg)?;
        if let Some(ref sid) = sid_opt {
            if is_create {
                self.staged_detached.remove(sid);
                self.staged_deleted.remove(sid);
                if has_shared && let Some(surf) = self.staged_registry.surfaces.get_mut(sid) {
                    surf.data_model = self.staged_shared_state.clone();
                }
                self.touched_surfaces.insert(sid.clone());
            } else if is_update_dm {
                self.staged_detached.insert(sid.clone());
                self.touched_surfaces.insert(sid.clone());
            } else if is_delete {
                self.staged_detached.remove(sid);
                self.staged_deleted.insert(sid.clone());
                self.touched_surfaces.remove(sid);
            } else {
                self.touched_surfaces.insert(sid.clone());
            }
        }
        Ok(sid_opt)
    }

    /// Runs [`GenUiVerificationGate::verify_and_seal`] on EVERY touched live surface and commits
    /// the transaction atomically to `session` ONLY if all touched surfaces are approved.
    /// On any failure, `session` remains 100% untouched (zero partial mutations, zero rendered frames).
    pub fn verify_and_commit(
        self,
        session: &mut AguiStreamSession,
        gate: &mut GenUiVerificationGate,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Result<Vec<VerifiedSurfaceReceipt>, AguiTransactionError> {
        let mut newly_verified: BTreeMap<String, VerifiedUiSurface> = BTreeMap::new();
        let mut receipts = Vec::new();
        for sid in &self.touched_surfaces {
            let Some(surf) = self.staged_registry.surfaces.get(sid) else {
                continue;
            };
            let sealed = gate
                .verify_and_seal(surf, viewport_w, viewport_h)
                .map_err(|failure| AguiTransactionError::GateRejected {
                    surface_id: sid.clone(),
                    failure,
                })?;
            receipts.push(sealed.receipt().clone());
            newly_verified.insert(sid.clone(), sealed);
        }

        // All touched surfaces passed gate verification -> commit atomically!
        session.shared_state = self.staged_shared_state;
        session.registry = self.staged_registry;
        session.detached_surfaces = self.staged_detached;
        session.deleted_surfaces = self.staged_deleted;
        session.events_processed += self.events_applied;
        session.stale_deltas_ignored += self.stale_deltas_ignored;
        for sid in &session.deleted_surfaces {
            session.verified_surfaces.remove(sid);
        }
        for (sid, sealed) in newly_verified {
            session.verified_surfaces.insert(sid, sealed);
        }
        Ok(receipts)
    }
}

fn parse_custom_a2ui_messages(value: Value) -> Result<Vec<A2uiMessage>, AguiError> {
    parse_a2ui_value_or_envelope(value).map_err(AguiError::A2ui)
}

/// Streaming AG-UI + A2UI session with **WHATWG SSE + NDJSON partial-stream tolerance**:
/// incomplete/truncated SSE (`data: ...\n\n`) or NDJSON chunks (including raw UTF-8 byte streams
/// split mid-character) remain safely buffered without panicking, OOMing, or corrupting valid state!
///
/// The internal `registry` is encapsulated (`VUX-STRESS-01`) so external callers cannot induce
/// split-brain state or bypass [`VerifiedUiSurface`] invalidation.
#[derive(Default)]
pub struct AguiStreamSession {
    pub active_run_id: Option<String>,
    pub active_thread_id: Option<String>,
    pub running: bool,
    pub run_state: AguiRunState,
    pub last_run_result: Option<Value>,
    pub last_error: Option<(Option<String>, String)>,
    pub shared_state: Value,
    registry: A2uiSurfaceRegistry,
    verified_surfaces: BTreeMap<String, VerifiedUiSurface>,
    pub transcript: String,
    pub transcript_truncated: bool,
    pub tool_calls: BTreeMap<String, TrackedToolCall>,
    pub tool_results: BTreeMap<String, String>,
    pub activities: BTreeMap<String, Value>,
    pub activity_types: BTreeMap<String, String>,
    pub reasoning_traces: BTreeMap<String, String>,
    pub finished_reasoning: BTreeSet<String>,
    pub active_steps: Vec<String>,
    pub completed_steps: Vec<String>,
    pub messages: Vec<AguiChatMessage>,
    pub events_processed: usize,
    pub ignored_incomplete_chunks: usize,
    pub stale_deltas_ignored: usize,
    pub unknown_event_types_ignored: usize,
    pending_utf8: Vec<u8>,
    pending_line_buf: String,
    sse_data_lines: Vec<String>,
    sse_data_bytes: usize,
    discarding_oversized_sse_event: bool,
    seen_first_chunk: bool,
    /// Surfaces whose `data_model` was mutated independently (via surface-scoped snapshot/delta or `updateDataModel`).
    detached_surfaces: BTreeSet<String>,
    /// Recently deleted surface IDs so stale post-`DeleteSurface` `STATE_DELTA`s skip without halting SSE streams.
    deleted_surfaces: BTreeSet<String>,
    /// Previously resumed HITL interrupt IDs (prevents duplicate/replayed resumes).
    consumed_interrupt_ids: BTreeSet<String>,
}

impl AguiStreamSession {
    pub fn new() -> Self {
        Self {
            shared_state: Value::Object(serde_json::Map::new()),
            ..Self::default()
        }
    }

    /// Read-only view of the encapsulated A2UI surface registry (prevents external split-brain!).
    pub fn registry(&self) -> &A2uiSurfaceRegistry {
        &self.registry
    }

    /// Read-only lookup of a single surface by ID.
    pub fn surface(&self, surface_id: &str) -> Option<&A2uiSurface> {
        self.registry.surface(surface_id)
    }

    /// Resumes an interrupted AG-UI 1.0 HITL run strictly matching `interrupt_id`.
    /// Rejects mismatched `interrupt_id`, non-interrupted sessions, or double-resume without
    /// mutating session state (`VUX-SPEC-14` §1.1.2).
    pub fn resume_run(
        &mut self,
        interrupt_id: &str,
        response: Value,
    ) -> Result<AguiResumeEnvelope, AguiError> {
        if interrupt_id.trim().is_empty() {
            return Err(AguiError::InvalidEventPayload(String::from(
                "resume_run requires non-empty interrupt_id",
            )));
        }
        agui_check_budget(
            &response,
            0,
            MAX_JSON_VALUE_NODES,
            MAX_JSON_VALUE_BYTES,
            MAX_JSON_VALUE_DEPTH,
        )?;
        if self.consumed_interrupt_ids.contains(interrupt_id) {
            return Err(AguiError::InvalidEventPayload(format!(
                "interrupt '{interrupt_id}' has already been resumed (double-resume prohibited)"
            )));
        }
        match &self.run_state {
            AguiRunState::Interrupted { interrupt } => {
                if interrupt.interrupt_id != interrupt_id {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "mismatched interrupt_id '{interrupt_id}' (expected '{}')",
                        interrupt.interrupt_id
                    )));
                }
            }
            other => {
                return Err(AguiError::InvalidEventPayload(format!(
                    "cannot resume_run when run_state is {other:?} (expected Interrupted)"
                )));
            }
        }
        self.consumed_interrupt_ids.insert(interrupt_id.to_string());
        self.run_state = AguiRunState::Active;
        self.running = true;
        Ok(AguiResumeEnvelope {
            thread_id: self.active_thread_id.clone(),
            run_id: self.active_run_id.clone(),
            interrupt_id: interrupt_id.to_string(),
            response,
        })
    }

    /// Applies an [`A2uiMessage`] through the session boundary, keeping `detached_surfaces`,
    /// `deleted_surfaces`, and [`VerifiedUiSurface`] invalidation 100% consistent.
    pub fn apply_a2ui_message(&mut self, msg: A2uiMessage) -> Result<Option<String>, AguiError> {
        let is_create = matches!(msg, A2uiMessage::CreateSurface { .. });
        let is_update_dm = matches!(msg, A2uiMessage::UpdateDataModel { .. });
        let is_delete = matches!(msg, A2uiMessage::DeleteSurface { .. });
        let has_shared = !self.shared_state.is_null()
            && self.shared_state != Value::Object(serde_json::Map::new());
        let sid_opt = self.registry.apply_message(msg)?;
        if let Some(ref sid) = sid_opt {
            self.verified_surfaces.remove(sid);
            if is_create {
                self.detached_surfaces.remove(sid);
                self.deleted_surfaces.remove(sid);
                if has_shared && let Some(surf) = self.registry.surfaces.get_mut(sid) {
                    surf.data_model = self.shared_state.clone();
                }
            } else if is_update_dm {
                self.detached_surfaces.insert(sid.clone());
            } else if is_delete {
                self.detached_surfaces.remove(sid);
                self.deleted_surfaces.insert(sid.clone());
            }
        }
        Ok(sid_opt)
    }

    /// Returns the currently sealed [`VerifiedUiSurface`] for `surface_id` iff it is still valid
    /// for the live surface's current revision and requested `(viewport_w, viewport_h)`.
    pub fn verified_surface(
        &self,
        surface_id: &str,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<&VerifiedUiSurface> {
        let surf = self.registry.surface(surface_id)?;
        let verified = self.verified_surfaces.get(surface_id)?;
        verified
            .is_valid_for(surf, viewport_w, viewport_h)
            .then_some(verified)
    }

    /// Runs [`GenUiVerificationGate::verify_and_seal`] on `surface_id` and stores the sealed handle.
    /// Rejects without storing anything if the surface violates any equation gate invariant!
    pub fn verify_surface(
        &mut self,
        surface_id: &str,
        gate: &mut GenUiVerificationGate,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Result<&VerifiedUiSurface, AguiTransactionError> {
        let surf = self
            .registry
            .surface(surface_id)
            .ok_or_else(|| AguiError::A2ui(A2uiError::UnknownSurface(surface_id.to_string())))?;
        let sealed = gate
            .verify_and_seal(surf, viewport_w, viewport_h)
            .map_err(|failure| AguiTransactionError::GateRejected {
                surface_id: surface_id.to_string(),
                failure,
            })?;
        self.verified_surfaces
            .insert(surface_id.to_string(), sealed);
        Ok(self.verified_surfaces.get(surface_id).expect("inserted"))
    }

    /// Begins an atomic [`AguiSessionTransaction`] cloned from the current committed state.
    pub fn begin_transaction(&self) -> AguiSessionTransaction {
        AguiSessionTransaction {
            staged_shared_state: self.shared_state.clone(),
            staged_registry: self.registry.clone(),
            staged_detached: self.detached_surfaces.clone(),
            staged_deleted: self.deleted_surfaces.clone(),
            touched_surfaces: BTreeSet::new(),
            events_applied: 0,
            stale_deltas_ignored: 0,
        }
    }

    /// Convenience wrapper executing a single [`AguiEvent`] inside an atomic [`AguiSessionTransaction`],
    /// rolling back completely if either JSON-Patch or [`GenUiVerificationGate`] fails.
    pub fn apply_verified_event(
        &mut self,
        event: AguiEvent,
        gate: &mut GenUiVerificationGate,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Result<Vec<VerifiedSurfaceReceipt>, AguiTransactionError> {
        let mut tx = self.begin_transaction();
        tx.apply_event(event)?;
        tx.verify_and_commit(self, gate, viewport_w, viewport_h)
    }

    /// Feeds raw transport bytes (e.g. HTTP chunked / TCP frames possibly split mid-UTF-8 codepoint!)
    /// following WHATWG Encoding/SSE streaming UTF-8 rules (buffers incomplete trailing bytes and
    /// substitutes malformed interior sequences with U+FFFD).
    pub fn push_sse_bytes(&mut self, bytes: &[u8]) -> Result<usize, AguiError> {
        if bytes.is_empty() {
            return Ok(0);
        }
        let total_raw = self
            .pending_line_buf
            .len()
            .saturating_add(self.sse_data_bytes)
            .saturating_add(self.pending_utf8.len())
            .saturating_add(bytes.len());
        if total_raw > MAX_PENDING_BUF_BYTES {
            return Err(AguiError::InvalidEventPayload(format!(
                "SSE pending buffer exceeds MAX_PENDING_BUF_BYTES ({MAX_PENDING_BUF_BYTES})"
            )));
        }
        let mut combined = Vec::with_capacity(self.pending_utf8.len() + bytes.len());
        combined.extend_from_slice(&self.pending_utf8);
        combined.extend_from_slice(bytes);

        let mut decoded = String::with_capacity(combined.len());
        let mut next_pending_utf8: Vec<u8> = Vec::new();
        let mut slice: &[u8] = &combined;
        while !slice.is_empty() {
            match std::str::from_utf8(slice) {
                Ok(valid) => {
                    decoded.push_str(valid);
                    break;
                }
                Err(err) => {
                    let valid_up_to = err.valid_up_to();
                    if valid_up_to > 0
                        && let Ok(prefix) = std::str::from_utf8(&slice[..valid_up_to])
                    {
                        decoded.push_str(prefix);
                    }
                    match err.error_len() {
                        Some(bad_len) => {
                            decoded.push('\u{FFFD}');
                            slice = &slice[valid_up_to + bad_len..];
                        }
                        None => {
                            // Incomplete trailing UTF-8 sequence (1..=3 bytes): hold for next chunk!
                            next_pending_utf8.extend_from_slice(&slice[valid_up_to..]);
                            break;
                        }
                    }
                }
            }
        }
        // Check expanded decoded length (U+FFFD is 3 bytes for 1 invalid byte) BEFORE mutating self.pending_utf8!
        let decoded_after_bom = if !self.seen_first_chunk {
            decoded.strip_prefix('\u{FEFF}').unwrap_or(&decoded).len()
        } else {
            decoded.len()
        };
        if self
            .pending_line_buf
            .len()
            .saturating_add(self.sse_data_bytes)
            .saturating_add(next_pending_utf8.len())
            .saturating_add(decoded_after_bom)
            > MAX_PENDING_BUF_BYTES
        {
            return Err(AguiError::InvalidEventPayload(format!(
                "SSE pending buffer exceeds MAX_PENDING_BUF_BYTES ({MAX_PENDING_BUF_BYTES})"
            )));
        }
        self.pending_utf8 = next_pending_utf8;
        if decoded.is_empty() {
            return Ok(0);
        }
        self.push_chunk(&decoded)
    }

    /// Feeds an arbitrary UTF-8 chunk (WHATWG SSE multi-line `data:` frames with `\r\n`/`\n`/`\r`,
    /// or NDJSON lines, possibly split mid-token across network packets!) and processes all
    /// complete AG-UI events cleanly in O(N) time without dropping subsequent events on error.
    pub fn push_chunk(&mut self, chunk: &str) -> Result<usize, AguiError> {
        if !chunk.is_empty() {
            let slice = if !self.seen_first_chunk {
                chunk.strip_prefix('\u{FEFF}').unwrap_or(chunk)
            } else {
                chunk
            };
            if self
                .pending_line_buf
                .len()
                .saturating_add(self.sse_data_bytes)
                .saturating_add(slice.len())
                > MAX_PENDING_BUF_BYTES
            {
                return Err(AguiError::InvalidEventPayload(format!(
                    "SSE pending buffer exceeds MAX_PENDING_BUF_BYTES ({MAX_PENDING_BUF_BYTES})"
                )));
            }
            self.seen_first_chunk = true;
            self.pending_line_buf.push_str(slice);
        } else if self.pending_line_buf.is_empty() {
            return Ok(0);
        }
        self.drain_complete_lines(false)
    }

    fn drain_complete_lines(&mut self, flush_trailing_cr: bool) -> Result<usize, AguiError> {
        // Extract complete lines along with their end offsets in `pending_line_buf` so if an error
        // occurs while dispatching Event 1, only consumed bytes up to Event 1 are drained and Event 2 survives!
        let mut line_spans: Vec<(usize, usize, usize)> = Vec::new();
        {
            let bytes = self.pending_line_buf.as_bytes();
            let mut start = 0usize;
            let mut i = 0usize;
            while i < bytes.len() {
                if bytes[i] == b'\n' {
                    line_spans.push((start, i, i + 1));
                    i += 1;
                    start = i;
                } else if bytes[i] == b'\r' {
                    if i + 1 < bytes.len() {
                        let next_start = if bytes[i + 1] == b'\n' { i + 2 } else { i + 1 };
                        line_spans.push((start, i, next_start));
                        i = next_start;
                        start = i;
                    } else if flush_trailing_cr {
                        line_spans.push((start, i, i + 1));
                        i += 1;
                        start = i;
                    } else {
                        // Trailing '\r' at end of chunk: keep buffered in case '\n' arrives next!
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        }

        let total_pending_len = self.pending_line_buf.len();
        let extracted: Vec<(String, usize)> = line_spans
            .into_iter()
            .map(|(s, e, next_start)| (self.pending_line_buf[s..e].to_string(), next_start))
            .collect();

        let mut consumed_bytes = 0usize;
        let mut applied_now = 0usize;
        let mut err_out: Option<AguiError> = None;

        for (line, next_start) in extracted {
            let unconsumed_pending = total_pending_len.saturating_sub(next_start);
            let trimmed = line.trim();
            if !line.is_empty() && !line.starts_with(':') && trimmed.starts_with('{') {
                // Flush any preceding SSE event BEFORE advancing `consumed_bytes` past this NDJSON line,
                // so Event 2 (this NDJSON line) survives intact in `pending_line_buf` if Event 1 errors!
                if self.discarding_oversized_sse_event {
                    self.discarding_oversized_sse_event = false;
                    self.sse_data_lines.clear();
                    self.sse_data_bytes = 0;
                } else if !self.sse_data_lines.is_empty() {
                    match self.flush_sse_event() {
                        Ok(n) => applied_now += n,
                        Err(e) => {
                            err_out = Some(e);
                            break;
                        }
                    }
                }
                consumed_bytes = next_start;
                match self.dispatch_payload(trimmed) {
                    Ok(n) => applied_now += n,
                    Err(e) => {
                        err_out = Some(e);
                        break;
                    }
                }
                continue;
            }
            consumed_bytes = next_start;
            match self.process_line(&line, unconsumed_pending) {
                Ok(n) => applied_now += n,
                Err(e) => {
                    err_out = Some(e);
                    break;
                }
            }
        }

        if consumed_bytes > 0 {
            self.pending_line_buf.drain(..consumed_bytes);
            if self.pending_line_buf.is_empty() && self.pending_line_buf.capacity() > 65_536 {
                self.pending_line_buf.shrink_to_fit();
            }
        }

        if let Some(e) = err_out {
            return Err(e);
        }
        Ok(applied_now)
    }

    fn process_line(&mut self, line: &str, unconsumed_pending: usize) -> Result<usize, AguiError> {
        if line.is_empty() {
            if self.discarding_oversized_sse_event {
                self.discarding_oversized_sse_event = false;
                self.sse_data_lines.clear();
                self.sse_data_bytes = 0;
                return Ok(0);
            }
            return self.flush_sse_event();
        }
        if line.starts_with(':') {
            return Ok(0);
        }
        let trimmed = line.trim();
        // NDJSON fallback strictly when line starts with a JSON object `{`
        if trimmed.starts_with('{') {
            let mut applied = if self.discarding_oversized_sse_event {
                self.discarding_oversized_sse_event = false;
                self.sse_data_lines.clear();
                self.sse_data_bytes = 0;
                0
            } else {
                self.flush_sse_event()?
            };
            applied += self.dispatch_payload(trimmed)?;
            return Ok(applied);
        }
        // Strict WHATWG SSE §9.2.6 field parsing (`field: value` or bare `field`)
        let (field, val) = match line.split_once(':') {
            Some((f, rest)) => (f, rest.strip_prefix(' ').unwrap_or(rest)),
            None => (line, ""),
        };
        if field == "data" {
            if self.discarding_oversized_sse_event {
                return Ok(0);
            }
            if self.sse_data_lines.len() >= MAX_SSE_DATA_LINES {
                self.sse_data_lines.clear();
                self.sse_data_bytes = 0;
                self.discarding_oversized_sse_event = true;
                return Err(AguiError::InvalidEventPayload(format!(
                    "SSE event exceeds MAX_SSE_DATA_LINES ({MAX_SSE_DATA_LINES})"
                )));
            }
            let added_bytes = val.len().saturating_add(1);
            if unconsumed_pending
                .saturating_add(self.sse_data_bytes)
                .saturating_add(added_bytes)
                > MAX_PENDING_BUF_BYTES
            {
                self.sse_data_lines.clear();
                self.sse_data_bytes = 0;
                self.discarding_oversized_sse_event = true;
                return Err(AguiError::InvalidEventPayload(format!(
                    "SSE accumulated data buffer exceeds MAX_PENDING_BUF_BYTES ({MAX_PENDING_BUF_BYTES})"
                )));
            }
            self.sse_data_bytes = self.sse_data_bytes.saturating_add(added_bytes);
            self.sse_data_lines.push(val.to_string());
        }
        // Per WHATWG SSE §9.2.6, `event`, `id`, `retry`, and unknown fields are ignored without flushing.
        Ok(0)
    }

    fn flush_sse_event(&mut self) -> Result<usize, AguiError> {
        if self.sse_data_lines.is_empty() {
            return Ok(0);
        }
        let payload = self.sse_data_lines.join("\n");
        self.sse_data_lines.clear();
        self.sse_data_bytes = 0;
        self.dispatch_payload(payload.trim())
    }

    /// Flushes any trailing incomplete UTF-8 bytes, unterminated buffered line (including trailing `\r`),
    /// and accumulated multi-line SSE `data:` payload on stream EOF.
    pub fn finish_stream(&mut self) -> Result<usize, AguiError> {
        let mut applied = 0usize;
        // Drain any complete multi-line (including trailing `\r`-terminated) events FIRST so
        // pending buffer space is reclaimed before flushing any EOF incomplete UTF-8 sequence!
        if !self.pending_line_buf.is_empty() {
            applied += self.drain_complete_lines(true)?;
        }
        let had_incomplete_utf8 = !self.pending_utf8.is_empty();
        if !self.pending_line_buf.is_empty() || had_incomplete_utf8 {
            if !self.pending_line_buf.is_empty() {
                let trimmed_tail = self.pending_line_buf.trim();
                if !self.pending_line_buf.starts_with(':')
                    && trimmed_tail.starts_with('{')
                    && (!self.sse_data_lines.is_empty() || self.discarding_oversized_sse_event)
                {
                    if self.discarding_oversized_sse_event {
                        self.discarding_oversized_sse_event = false;
                        self.sse_data_lines.clear();
                        self.sse_data_bytes = 0;
                    } else {
                        applied += self.flush_sse_event()?;
                    }
                }
            }
            let mut tail = std::mem::take(&mut self.pending_line_buf);
            if had_incomplete_utf8 {
                self.pending_utf8.clear();
                tail.push('\u{FFFD}');
            }
            applied += self.process_line(&tail, 0)?;
        }
        if self.discarding_oversized_sse_event {
            self.discarding_oversized_sse_event = false;
            self.sse_data_lines.clear();
            self.sse_data_bytes = 0;
        } else {
            applied += self.flush_sse_event()?;
        }
        Ok(applied)
    }

    fn dispatch_payload(&mut self, payload: &str) -> Result<usize, AguiError> {
        if payload.is_empty() || payload == "[DONE]" {
            return Ok(0);
        }
        match serde_json::from_str::<AguiEvent>(payload) {
            Ok(ev) => {
                self.apply_event(ev)?;
                Ok(1)
            }
            Err(_) => {
                // Distinguish complete JSON objects with an unrecognized AG-UI `"type"` variant
                // from truncated / malformed partial frames (`VUX-STRESS-01`).
                if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(payload)
                    && map.get("type").and_then(Value::as_str).is_some()
                {
                    self.unknown_event_types_ignored += 1;
                    return Ok(0);
                }
                // Partial / corrupted line frame: do NOT crash or wipe last valid surface!
                self.ignored_incomplete_chunks += 1;
                Ok(0)
            }
        }
    }

    /// Returns the number of incomplete trailing bytes currently buffered awaiting more tokens.
    pub fn buffered_partial_bytes(&self) -> usize {
        self.pending_utf8.len() + self.pending_line_buf.len() + self.sse_data_bytes
    }

    /// Applies one parsed AG-UI event directly to the shared state & A2UI surface registry.
    pub fn apply_event(&mut self, event: AguiEvent) -> Result<(), AguiError> {
        match event {
            AguiEvent::RunStarted { thread_id, run_id } => {
                self.active_thread_id = Some(thread_id);
                self.active_run_id = Some(run_id);
                self.last_error = None;
                self.last_run_result = None;
                self.running = true;
                self.run_state = AguiRunState::Active;
            }
            AguiEvent::RunFinished {
                thread_id,
                run_id,
                outcome,
                interrupt,
                result,
            } => {
                let resolved_outcome = outcome.unwrap_or(AguiRunOutcome::Success);
                if resolved_outcome == AguiRunOutcome::Interrupt {
                    let Some(intr) = interrupt else {
                        return Err(AguiError::InvalidEventPayload(String::from(
                            "RUN_FINISHED with outcome='interrupt' requires an interrupt payload",
                        )));
                    };
                    if intr.interrupt_id.trim().is_empty() {
                        return Err(AguiError::InvalidEventPayload(String::from(
                            "RUN_FINISHED interrupt payload requires non-empty interruptId",
                        )));
                    }
                    if self.consumed_interrupt_ids.contains(&intr.interrupt_id) {
                        return Err(AguiError::InvalidEventPayload(format!(
                            "interruptId '{}' was already consumed in this session",
                            intr.interrupt_id
                        )));
                    }
                    agui_check_budget(
                        &intr.payload,
                        0,
                        MAX_JSON_VALUE_NODES,
                        MAX_JSON_VALUE_BYTES,
                        MAX_JSON_VALUE_DEPTH,
                    )?;
                    self.active_thread_id = Some(thread_id);
                    self.active_run_id = Some(run_id);
                    self.running = false;
                    self.run_state = AguiRunState::Interrupted { interrupt: intr };
                } else {
                    if let Some(ref res_val) = result {
                        agui_check_budget(
                            res_val,
                            0,
                            MAX_JSON_VALUE_NODES,
                            MAX_JSON_VALUE_BYTES,
                            MAX_JSON_VALUE_DEPTH,
                        )?;
                    }
                    self.active_thread_id = Some(thread_id);
                    self.active_run_id = Some(run_id);
                    self.running = false;
                    self.last_run_result = result;
                    self.run_state = AguiRunState::Completed {
                        outcome: resolved_outcome,
                    };
                }
            }
            AguiEvent::RunError { message, code } => {
                self.running = false;
                self.run_state = AguiRunState::Failed {
                    message: message.clone(),
                };
                self.last_error = Some((code, message));
            }
            AguiEvent::StepStarted { step_name } => {
                if step_name.trim().is_empty() {
                    return Err(AguiError::InvalidEventPayload(String::from(
                        "STEP_STARTED requires non-empty stepName",
                    )));
                }
                if !self.active_steps.contains(&step_name) {
                    if self.active_steps.len() >= MAX_ACTIVE_STEPS {
                        return Err(AguiError::InvalidEventPayload(format!(
                            "active_steps exceeds MAX_ACTIVE_STEPS ({MAX_ACTIVE_STEPS})"
                        )));
                    }
                    self.active_steps.push(step_name);
                }
            }
            AguiEvent::StepFinished { step_name } => {
                self.active_steps.retain(|s| s != &step_name);
                if self.completed_steps.len() < MAX_ACTIVE_STEPS {
                    self.completed_steps.push(step_name);
                }
            }
            AguiEvent::StateSnapshot {
                surface_id,
                snapshot,
            } => {
                agui_check_budget(
                    &snapshot,
                    0,
                    MAX_JSON_VALUE_NODES,
                    MAX_JSON_VALUE_BYTES,
                    MAX_JSON_VALUE_DEPTH,
                )?;
                if let Some(sid) = surface_id.as_deref() {
                    if self.deleted_surfaces.contains(sid)
                        && !self.registry.surfaces.contains_key(sid)
                    {
                        self.stale_deltas_ignored += 1;
                    } else {
                        let surf = self.registry.surfaces.get_mut(sid).ok_or_else(|| {
                            AguiError::A2ui(A2uiError::UnknownSurface(sid.to_string()))
                        })?;
                        surf.data_model = snapshot;
                        surf.revision = surf.revision.saturating_add(1);
                        self.detached_surfaces.insert(sid.to_string());
                        self.verified_surfaces.remove(sid);
                    }
                } else {
                    self.shared_state = snapshot.clone();
                    for (sid, surf) in &mut self.registry.surfaces {
                        if !self.detached_surfaces.contains(sid) {
                            surf.data_model = snapshot.clone();
                            surf.revision = surf.revision.saturating_add(1);
                            self.verified_surfaces.remove(sid);
                        }
                    }
                }
            }
            AguiEvent::StateDelta { surface_id, delta } => {
                if let Some(sid) = surface_id.as_deref() {
                    if self.deleted_surfaces.contains(sid)
                        && !self.registry.surfaces.contains_key(sid)
                    {
                        // Stale post-deleteSurface STATE_DELTA: skip safely without halting trailing SSE frames!
                        self.stale_deltas_ignored += 1;
                    } else {
                        let surf = self.registry.surfaces.get_mut(sid).ok_or_else(|| {
                            AguiError::A2ui(A2uiError::UnknownSurface(sid.to_string()))
                        })?;
                        apply_json_patch(&mut surf.data_model, &delta)?;
                        surf.revision = surf.revision.saturating_add(1);
                        self.detached_surfaces.insert(sid.to_string());
                        self.verified_surfaces.remove(sid);
                    }
                } else {
                    apply_json_patch(&mut self.shared_state, &delta)?;
                    // Patch non-detached surfaces atomically via RFC 6902 instead of blindly overwriting!
                    for (sid, surf) in &mut self.registry.surfaces {
                        if !self.detached_surfaces.contains(sid)
                            && apply_json_patch(&mut surf.data_model, &delta).is_ok()
                        {
                            surf.revision = surf.revision.saturating_add(1);
                            self.verified_surfaces.remove(sid);
                        }
                    }
                }
            }
            AguiEvent::TextMessageContent { delta, .. } => {
                if !self.transcript_truncated {
                    if self.transcript.len() < MAX_TRANSCRIPT_BYTES {
                        let rem = MAX_TRANSCRIPT_BYTES - self.transcript.len();
                        if delta.len() <= rem {
                            self.transcript.push_str(&delta);
                        } else {
                            let mut end = rem;
                            while end > 0 && !delta.is_char_boundary(end) {
                                end -= 1;
                            }
                            self.transcript.push_str(&delta[..end]);
                            self.transcript_truncated = true;
                        }
                    } else if !delta.is_empty() {
                        self.transcript_truncated = true;
                    }
                }
            }
            AguiEvent::ToolCallStart {
                tool_call_id,
                tool_call_name,
            } => {
                if self.tool_calls.len() < MAX_TOOL_CALLS || self.tool_calls.contains_key(&tool_call_id)
                {
                    self.tool_calls.insert(
                        tool_call_id,
                        TrackedToolCall {
                            name: tool_call_name,
                            args_buf: String::new(),
                            args_truncated: false,
                            finished: false,
                        },
                    );
                }
            }
            AguiEvent::ToolCallArgs {
                tool_call_id,
                delta,
            } => {
                if let Some(tc) = self.tool_calls.get_mut(&tool_call_id)
                    && !tc.args_truncated
                {
                    if tc.args_buf.len().saturating_add(delta.len()) <= 65_536 {
                        tc.args_buf.push_str(&delta);
                    } else {
                        tc.args_truncated = true;
                    }
                }
            }
            AguiEvent::ToolCallEnd { tool_call_id } => {
                if let Some(tc) = self.tool_calls.get_mut(&tool_call_id) {
                    tc.finished = true;
                }
            }
            AguiEvent::ToolCallResult {
                message_id: _,
                tool_call_id,
                content,
                role: _,
            } => {
                if tool_call_id.trim().is_empty() {
                    return Err(AguiError::InvalidEventPayload(String::from(
                        "TOOL_CALL_RESULT requires non-empty toolCallId",
                    )));
                }
                if content.len() > MAX_TOOL_RESULT_BYTES {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "TOOL_CALL_RESULT content ({} B) exceeds MAX_TOOL_RESULT_BYTES ({MAX_TOOL_RESULT_BYTES})",
                        content.len()
                    )));
                }
                if self.tool_results.len() >= MAX_TOOL_CALLS
                    && !self.tool_results.contains_key(&tool_call_id)
                {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "tool_results exceeds MAX_TOOL_CALLS ({MAX_TOOL_CALLS})"
                    )));
                }
                if let Some(tc) = self.tool_calls.get_mut(&tool_call_id) {
                    tc.finished = true;
                }
                self.tool_results.insert(tool_call_id, content);
            }
            AguiEvent::ActivitySnapshot {
                message_id,
                activity_type,
                content,
                replace,
            } => {
                if message_id.trim().is_empty() || activity_type.trim().is_empty() {
                    return Err(AguiError::InvalidEventPayload(String::from(
                        "ACTIVITY_SNAPSHOT requires non-empty messageId and activityType",
                    )));
                }
                agui_check_budget(
                    &content,
                    0,
                    MAX_JSON_VALUE_NODES,
                    MAX_JSON_VALUE_BYTES,
                    MAX_JSON_VALUE_DEPTH,
                )?;
                let exists = self.activities.contains_key(&message_id);
                if !exists && self.activities.len() >= MAX_ACTIVITIES {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "activities exceeds MAX_ACTIVITIES ({MAX_ACTIVITIES})"
                    )));
                }
                if replace || !exists {
                    self.activities.insert(message_id.clone(), content);
                    self.activity_types.insert(message_id, activity_type);
                }
            }
            AguiEvent::ActivityDelta {
                message_id,
                activity_type,
                patch,
            } => {
                let Some(existing) = self.activities.get_mut(&message_id) else {
                    return Err(AguiError::PatchPathNotFound(format!(
                        "ACTIVITY_DELTA target messageId '{message_id}' not found"
                    )));
                };
                apply_json_patch(existing, &patch)?;
                if !activity_type.trim().is_empty() {
                    self.activity_types.insert(message_id, activity_type);
                }
            }
            AguiEvent::ReasoningStart { message_id } => {
                if message_id.trim().is_empty() {
                    return Err(AguiError::InvalidEventPayload(String::from(
                        "REASONING_START requires non-empty messageId",
                    )));
                }
                if !self.reasoning_traces.contains_key(&message_id) {
                    if self.reasoning_traces.len() >= MAX_REASONING_TRACES {
                        return Err(AguiError::InvalidEventPayload(format!(
                            "reasoning_traces exceeds MAX_REASONING_TRACES ({MAX_REASONING_TRACES})"
                        )));
                    }
                    self.reasoning_traces.insert(message_id.clone(), String::new());
                }
                self.finished_reasoning.remove(&message_id);
            }
            AguiEvent::ReasoningMessageContent { message_id, delta } => {
                if message_id.trim().is_empty() {
                    return Err(AguiError::InvalidEventPayload(String::from(
                        "REASONING_MESSAGE_CONTENT requires non-empty messageId",
                    )));
                }
                if !self.reasoning_traces.contains_key(&message_id)
                    && self.reasoning_traces.len() >= MAX_REASONING_TRACES
                {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "reasoning_traces exceeds MAX_REASONING_TRACES ({MAX_REASONING_TRACES})"
                    )));
                }
                let buf = self.reasoning_traces.entry(message_id).or_default();
                if buf.len().saturating_add(delta.len()) > MAX_REASONING_BYTES_PER_MSG {
                    let rem = MAX_REASONING_BYTES_PER_MSG.saturating_sub(buf.len());
                    let mut end = rem.min(delta.len());
                    while end > 0 && !delta.is_char_boundary(end) {
                        end -= 1;
                    }
                    buf.push_str(&delta[..end]);
                } else {
                    buf.push_str(&delta);
                }
            }
            AguiEvent::ReasoningEnd { message_id } => {
                self.finished_reasoning.insert(message_id);
            }
            AguiEvent::MessagesSnapshot { messages } => {
                if messages.len() > MAX_MESSAGES_SNAPSHOT {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "MESSAGES_SNAPSHOT count ({}) exceeds MAX_MESSAGES_SNAPSHOT ({MAX_MESSAGES_SNAPSHOT})",
                        messages.len()
                    )));
                }
                let total_bytes: usize = messages
                    .iter()
                    .map(|m| m.id.len() + m.role.len() + m.content.len())
                    .sum();
                if total_bytes > MAX_JSON_VALUE_BYTES {
                    return Err(AguiError::InvalidEventPayload(format!(
                        "MESSAGES_SNAPSHOT byte total ({total_bytes}) exceeds MAX_JSON_VALUE_BYTES ({MAX_JSON_VALUE_BYTES})"
                    )));
                }
                self.messages = messages;
            }
            AguiEvent::Custom { name, value } => {
                if name.eq_ignore_ascii_case("a2ui") {
                    let messages = parse_custom_a2ui_messages(value)?;

                    // Apply atomically onto staged registry + detached/deleted sets, hydrating from
                    // shared_state strictly AT `CreateSurface` BEFORE subsequent envelope messages!
                    let mut staged_reg = self.registry.clone();
                    let mut staged_detached = self.detached_surfaces.clone();
                    let mut staged_deleted = self.deleted_surfaces.clone();
                    let mut invalidated: Vec<String> = Vec::new();
                    let has_shared = !self.shared_state.is_null()
                        && self.shared_state != Value::Object(serde_json::Map::new());
                    for msg in messages {
                        let is_create = matches!(msg, A2uiMessage::CreateSurface { .. });
                        let is_update_dm = matches!(msg, A2uiMessage::UpdateDataModel { .. });
                        let is_delete = matches!(msg, A2uiMessage::DeleteSurface { .. });
                        if let Some(sid) = staged_reg.apply_message(msg)? {
                            invalidated.push(sid.clone());
                            if is_create {
                                staged_detached.remove(&sid);
                                staged_deleted.remove(&sid);
                                if has_shared
                                    && let Some(surf) = staged_reg.surfaces.get_mut(&sid)
                                {
                                    surf.data_model = self.shared_state.clone();
                                }
                            } else if is_update_dm {
                                staged_detached.insert(sid);
                            } else if is_delete {
                                staged_detached.remove(&sid);
                                staged_deleted.insert(sid);
                            }
                        }
                    }
                    self.registry = staged_reg;
                    self.detached_surfaces = staged_detached;
                    self.deleted_surfaces = staged_deleted;
                    for sid in invalidated {
                        self.verified_surfaces.remove(&sid);
                    }
                }
            }
        }
        self.events_processed += 1;
        Ok(())
    }
}
