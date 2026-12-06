//! CopilotKit **AG-UI** Streaming Event Protocol, Real RFC 6902 JSON-Patch Engine,
//! and Partial-Stream Tolerant Frame Parser (`VUX-SPEC-09` ADR-21).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::a2ui::{
    A2uiError, A2uiMessage, A2uiSurfaceRegistry, resolve_json_pointer, set_json_pointer,
    unescape_pointer_segment,
};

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

/// Applies an RFC 6902 JSON-Patch sequence atomically (clones before committing so failed patches
/// never leave half-mutated agent state!).
pub fn apply_json_patch(target: &mut Value, ops: &[JsonPatchOp]) -> Result<(), AguiError> {
    let mut staged = target.clone();
    for op in ops {
        match op {
            JsonPatchOp::Add { path, value } => {
                set_json_pointer(&mut staged, path, value.clone())
                    .map_err(|_| AguiError::InvalidPointer(path.clone()))?;
            }
            JsonPatchOp::Replace { path, value } => {
                if resolve_json_pointer(&staged, path).is_none() {
                    return Err(AguiError::PatchPathNotFound(path.clone()));
                }
                set_json_pointer(&mut staged, path, value.clone())
                    .map_err(|_| AguiError::InvalidPointer(path.clone()))?;
            }
            JsonPatchOp::Remove { path } => {
                let _ = remove_json_pointer(&mut staged, path)?;
            }
            JsonPatchOp::Move { from, path } => {
                let moved = remove_json_pointer(&mut staged, from)?;
                set_json_pointer(&mut staged, path, moved)
                    .map_err(|_| AguiError::InvalidPointer(path.clone()))?;
            }
            JsonPatchOp::Copy { from, path } => {
                let copied = resolve_json_pointer(&staged, from)
                    .cloned()
                    .ok_or_else(|| AguiError::PatchPathNotFound(from.clone()))?;
                set_json_pointer(&mut staged, path, copied)
                    .map_err(|_| AguiError::InvalidPointer(path.clone()))?;
            }
            JsonPatchOp::Test { path, value } => {
                let cur = resolve_json_pointer(&staged, path)
                    .ok_or_else(|| AguiError::PatchPathNotFound(path.clone()))?;
                if cur != value {
                    return Err(AguiError::PatchTestFailed { path: path.clone() });
                }
            }
        }
    }
    *target = staged;
    Ok(())
}

fn remove_json_pointer(root: &mut Value, pointer: &str) -> Result<Value, AguiError> {
    if !pointer.starts_with('/') {
        return Err(AguiError::InvalidPointer(pointer.to_string()));
    }
    let segs: Vec<String> = pointer[1..]
        .split('/')
        .map(unescape_pointer_segment)
        .collect();
    if segs.is_empty() {
        return Err(AguiError::InvalidPointer(pointer.to_string()));
    }
    let mut cur = root;
    for seg in &segs[..segs.len() - 1] {
        match cur {
            Value::Object(map) => {
                cur = map
                    .get_mut(seg)
                    .ok_or_else(|| AguiError::PatchPathNotFound(pointer.to_string()))?;
            }
            Value::Array(arr) => {
                let i: usize = seg
                    .parse()
                    .map_err(|_| AguiError::InvalidPointer(pointer.to_string()))?;
                cur = arr
                    .get_mut(i)
                    .ok_or_else(|| AguiError::PatchPathNotFound(pointer.to_string()))?;
            }
            _ => return Err(AguiError::PatchPathNotFound(pointer.to_string())),
        }
    }
    let last = segs.last().unwrap();
    match cur {
        Value::Object(map) => map
            .remove(last)
            .ok_or_else(|| AguiError::PatchPathNotFound(pointer.to_string())),
        Value::Array(arr) => {
            let i: usize = last
                .parse()
                .map_err(|_| AguiError::InvalidPointer(pointer.to_string()))?;
            if i >= arr.len() {
                return Err(AguiError::PatchPathNotFound(pointer.to_string()));
            }
            Ok(arr.remove(i))
        }
        _ => Err(AguiError::PatchPathNotFound(pointer.to_string())),
    }
}

/// Core CopilotKit **AG-UI** streaming lifecycle & state-sync events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AguiEvent {
    #[serde(rename = "RUN_STARTED", rename_all = "camelCase")]
    RunStarted { thread_id: String, run_id: String },
    #[serde(rename = "RUN_FINISHED", rename_all = "camelCase")]
    RunFinished { thread_id: String, run_id: String },
    #[serde(rename = "RUN_ERROR", rename_all = "camelCase")]
    RunError {
        message: String,
        #[serde(default)]
        code: Option<String>,
    },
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
    #[serde(rename = "CUSTOM", rename_all = "camelCase")]
    Custom { name: String, value: Value },
}

/// Streaming AG-UI + A2UI session with **partial-stream tolerance**:
/// incomplete/truncated SSE (`data: {...}\n\n`) or NDJSON chunks remain safely buffered without
/// panicking or corrupting the last valid agent state & A2UI surfaces!
#[derive(Debug, Clone, Default)]
pub struct AguiStreamSession {
    pub active_run_id: Option<String>,
    pub active_thread_id: Option<String>,
    pub running: bool,
    pub shared_state: Value,
    pub registry: A2uiSurfaceRegistry,
    pub transcript: String,
    pub events_processed: usize,
    pub ignored_incomplete_chunks: usize,
    pending_line_buf: String,
}

impl AguiStreamSession {
    pub fn new() -> Self {
        Self {
            shared_state: Value::Object(serde_json::Map::new()),
            ..Self::default()
        }
    }

    /// Feeds an arbitrary chunk (SSE `data: ...` or NDJSON lines, possibly split mid-token across
    /// network packets!) and processes all complete AG-UI events cleanly.
    pub fn push_chunk(&mut self, chunk: &str) -> Result<usize, AguiError> {
        self.pending_line_buf.push_str(chunk);
        let mut applied_now = 0usize;

        while let Some(nl_idx) = self.pending_line_buf.find('\n') {
            let line = self.pending_line_buf[..nl_idx].trim().to_string();
            self.pending_line_buf.drain(..=nl_idx);
            if line.is_empty() || line.starts_with(':') || line.starts_with("event:") {
                continue;
            }
            let payload = line.strip_prefix("data:").map(str::trim).unwrap_or(&line);
            if payload.is_empty() || payload == "[DONE]" {
                continue;
            }
            match serde_json::from_str::<AguiEvent>(payload) {
                Ok(ev) => {
                    self.apply_event(ev)?;
                    applied_now += 1;
                }
                Err(_) => {
                    // Partial / corrupted line frame: do NOT crash or wipe last valid surface!
                    self.ignored_incomplete_chunks += 1;
                }
            }
        }
        Ok(applied_now)
    }

    /// Returns the number of incomplete trailing bytes currently buffered awaiting more tokens.
    pub fn buffered_partial_bytes(&self) -> usize {
        self.pending_line_buf.len()
    }

    /// Applies one parsed AG-UI event directly to the shared state & A2UI surface registry.
    pub fn apply_event(&mut self, event: AguiEvent) -> Result<(), AguiError> {
        match event {
            AguiEvent::RunStarted { thread_id, run_id } => {
                self.active_thread_id = Some(thread_id);
                self.active_run_id = Some(run_id);
                self.running = true;
            }
            AguiEvent::RunFinished { .. } => {
                self.running = false;
            }
            AguiEvent::RunError { .. } => {
                self.running = false;
            }
            AguiEvent::StateSnapshot { surface_id, snapshot } => {
                self.shared_state = snapshot.clone();
                self.sync_data_model(surface_id.as_deref(), &snapshot);
            }
            AguiEvent::StateDelta { surface_id, delta } => {
                apply_json_patch(&mut self.shared_state, &delta)?;
                let synced = self.shared_state.clone();
                self.sync_data_model(surface_id.as_deref(), &synced);
            }
            AguiEvent::TextMessageContent { delta, .. } => {
                self.transcript.push_str(&delta);
            }
            AguiEvent::ToolCallStart { .. }
            | AguiEvent::ToolCallArgs { .. }
            | AguiEvent::ToolCallEnd { .. } => {}
            AguiEvent::Custom { name, value } => {
                if name.eq_ignore_ascii_case("a2ui") {
                    if let Ok(msg) = serde_json::from_value::<A2uiMessage>(value.clone()) {
                        let touched = self.registry.apply_message(msg)?;
                        if let Some(sid) = touched
                            && !self.shared_state.is_null()
                            && self.shared_state != Value::Object(serde_json::Map::new())
                            && let Some(surf) = self.registry.surfaces.get_mut(&sid)
                            && surf.data_model == Value::Object(serde_json::Map::new())
                        {
                            surf.data_model = self.shared_state.clone();
                        }
                    } else if let Ok(env) =
                        serde_json::from_value::<crate::a2ui::A2uiEnvelope>(value)
                    {
                        for m in env.messages {
                            let _ = self.registry.apply_message(m)?;
                        }
                    } else {
                        return Err(AguiError::InvalidEventPayload(String::from(
                            "CUSTOM a2ui value is neither an A2uiMessage nor an A2uiEnvelope",
                        )));
                    }
                }
            }
        }
        self.events_processed += 1;
        Ok(())
    }

    fn sync_data_model(&mut self, surface_id: Option<&str>, snapshot: &Value) {
        if let Some(sid) = surface_id {
            if let Some(surf) = self.registry.surfaces.get_mut(sid) {
                surf.data_model = snapshot.clone();
                surf.revision += 1;
            }
        } else {
            for surf in self.registry.surfaces.values_mut() {
                surf.data_model = snapshot.clone();
                surf.revision += 1;
            }
        }
    }
}
