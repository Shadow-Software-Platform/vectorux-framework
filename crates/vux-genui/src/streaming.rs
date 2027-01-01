//! Token-Level Progressive GenUI Streaming (`VUX-SPEC-14` §1.1.4):
//! - [`auto_close_partial_json`]: bounded deterministic partial-JSON auto-closer for mid-stream
//!   LLM tool arguments & SpecStream objects (zero panics, bounded depth/bytes).
//! - [`SpecStreamDecoder`]: UTF-8 chunk-safe progressive RFC 6902 JSONL & A2UI wire stream decoder
//!   emitting gated intermediate checkpoints (`SpecStreamEvent::PatchLine`, `WireMessage`,
//!   `PartialSnapshot`).
//! - [`CompactVuxGenUiCodec`] & [`CompactStreamParser`]: token-compact line-oriented VUX GenUI
//!   wire syntax lowering directly to canonical [`A2uiMessage`]s at `<= 55%` of canonical JSON
//!   byte length while passing the exact same [`GenUiVerificationGate`].

use std::collections::BTreeMap;

use serde_json::Value;

use crate::a2ui::{
    A2uiCatalogKind, A2uiComponent, A2uiError, A2uiMessage, A2uiSurface, A2uiTextValue, A2uiTheme,
    parse_a2ui_value_or_envelope,
};
use crate::agui::{AguiEvent, AguiStreamSession, AguiTransactionError, JsonPatchOp};
use crate::gate::{GenUiVerificationGate, VerifiedSurfaceReceipt};

/// Maximum input byte length accepted by [`auto_close_partial_json`] (1 MiB).
pub const MAX_PARTIAL_JSON_BYTES: usize = 1024 * 1024;
/// Maximum container nesting depth accepted by [`auto_close_partial_json`].
pub const MAX_PARTIAL_JSON_DEPTH: usize = 64;
/// Maximum pending bytes buffered inside [`SpecStreamDecoder`] or [`CompactStreamParser`] (1 MiB).
pub const MAX_SPEC_STREAM_BUF_BYTES: usize = 1024 * 1024;
/// Maximum lines accepted by a single [`CompactVuxGenUiCodec`] payload.
pub const MAX_COMPACT_LINES: usize = 2_048;

/// Event emitted by [`SpecStreamDecoder`] as UTF-8 chunks arrive token-by-token.
#[derive(Debug, Clone, PartialEq)]
pub enum SpecStreamEvent {
    /// Complete RFC 6902 JSONL patch line (`{"op":"add"|"replace"|"remove"|...}`).
    PatchLine(JsonPatchOp),
    /// Complete A2UI v1.0 wire or legacy message line.
    WireMessage(A2uiMessage),
    /// Auto-closed valid intermediate JSON snapshot parsed from an incomplete in-flight object.
    PartialSnapshot(Value),
}

/// Deterministically closes an incomplete/truncated JSON object or array prefix so progressive
/// GenUI renders safely mid-token without panicking or OOMing.
///
/// Enforces strict byte (`<= 1 MiB`) and depth (`<= 64`) caps. Returns `None` if input exceeds
/// caps, is empty/whitespace, or cannot form a valid JSON value even after closing.
pub fn auto_close_partial_json(partial: &str) -> Option<Value> {
    if partial.len() > MAX_PARTIAL_JSON_BYTES {
        return None;
    }
    let trimmed = partial.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Some(v);
    }

    // Attempt closure on the trimmed prefix, progressively stripping up to 2 incomplete trailing
    // key/value fragments in an open object (e.g. `{"a":1,"incomp` or `{"a":1,"k":`).
    let mut candidate = trimmed.to_string();
    for _ in 0..4 {
        if let Some(closed) = close_json_once(&candidate)
            && let Ok(v) = serde_json::from_str::<Value>(&closed)
        {
            return Some(v);
        }
        let Some(shorter) = strip_last_incomplete_member(&candidate) else {
            break;
        };
        if shorter.len() >= candidate.len() {
            break;
        }
        candidate = shorter;
    }
    None
}

fn close_json_once(input: &str) -> Option<String> {
    let mut out = String::with_capacity(input.len() + 64);
    let mut stack: Vec<char> = Vec::new();
    let mut in_string = false;
    let mut escape = false;
    let mut unicode_escape_rem: usize = 0;
    let mut last_escape_start: Option<usize> = None;

    for ch in input.chars() {
        if in_string {
            if unicode_escape_rem > 0 {
                if ch.is_ascii_hexdigit() {
                    out.push(ch);
                    unicode_escape_rem -= 1;
                    if unicode_escape_rem == 0 {
                        last_escape_start = None;
                    }
                    continue;
                } else {
                    // Malformed partial unicode escape -> truncate back to before `\u`
                    if let Some(pos) = last_escape_start.take() {
                        out.truncate(pos);
                    }
                    unicode_escape_rem = 0;
                    break;
                }
            }
            if escape {
                escape = false;
                if ch == 'u' {
                    out.push(ch);
                    unicode_escape_rem = 4;
                    continue;
                }
                if matches!(ch, '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') {
                    out.push(ch);
                    last_escape_start = None;
                } else {
                    if let Some(pos) = last_escape_start.take() {
                        out.truncate(pos);
                    }
                    break;
                }
                continue;
            }
            if ch == '\\' {
                last_escape_start = Some(out.len());
                escape = true;
                out.push(ch);
                continue;
            }
            if ch == '"' {
                in_string = false;
                out.push(ch);
                continue;
            }
            if (ch as u32) < 0x20 {
                // Control character inside truncated string -> end string cleanly
                break;
            }
            out.push(ch);
        } else {
            match ch {
                '"' => {
                    in_string = true;
                    out.push(ch);
                }
                '{' => {
                    if stack.len() >= MAX_PARTIAL_JSON_DEPTH {
                        return None;
                    }
                    stack.push('}');
                    out.push(ch);
                }
                '[' => {
                    if stack.len() >= MAX_PARTIAL_JSON_DEPTH {
                        return None;
                    }
                    stack.push(']');
                    out.push(ch);
                }
                '}' | ']' => {
                    let expected = stack.pop()?;
                    if expected != ch {
                        return None;
                    }
                    out.push(ch);
                }
                _ => out.push(ch),
            }
        }
    }

    if in_string {
        // Strip incomplete trailing escape (`\` or `\uXX`) before closing string quote
        if (escape || unicode_escape_rem > 0)
            && let Some(pos) = last_escape_start
        {
            out.truncate(pos);
        }
        out.push('"');
    } else {
        // Normalize incomplete trailing token outside strings
        let trimmed_len = out.trim_end().len();
        out.truncate(trimmed_len);
        complete_or_trim_trailing_primitive(&mut out);
    }

    while out.ends_with(',') {
        out.pop();
        let trimmed_len = out.trim_end().len();
        out.truncate(trimmed_len);
    }
    if out.ends_with(':') {
        out.push_str("null");
    }

    while let Some(closer) = stack.pop() {
        out.push(closer);
    }
    Some(out)
}

fn complete_or_trim_trailing_primitive(out: &mut String) {
    // Identify trailing bare identifier / number fragment
    let bytes = out.as_bytes();
    let mut start = bytes.len();
    while start > 0 {
        let b = bytes[start - 1];
        if matches!(
            b,
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'+' | b'.'
        ) {
            start -= 1;
        } else {
            break;
        }
    }
    if start == bytes.len() {
        return;
    }
    let tail = &out[start..];
    if "true".starts_with(tail) && tail != "true" {
        out.truncate(start);
        out.push_str("true");
    } else if "false".starts_with(tail) && tail != "false" {
        out.truncate(start);
        out.push_str("false");
    } else if "null".starts_with(tail) && tail != "null" {
        out.truncate(start);
        out.push_str("null");
    } else if tail == "-" || tail.ends_with('.') || tail.ends_with('e') || tail.ends_with('E')
        || tail.ends_with('+') || (tail.len() > 1 && tail.ends_with('-'))
    {
        // Incomplete numeric exponent/decimal -> strip dangling suffix or replace bare '-' with 0
        let mut trimmed = tail;
        while trimmed.ends_with(['.', 'e', 'E', '+', '-']) {
            trimmed = &trimmed[..trimmed.len() - 1];
        }
        let replacement = if trimmed.is_empty() {
            String::from("0")
        } else {
            trimmed.to_string()
        };
        out.truncate(start);
        out.push_str(&replacement);
    }
}

/// Strips the final incomplete key/value fragment inside the innermost open `{...}` or `[...]`
/// back to the preceding `,` or opening delimiter.
fn strip_last_incomplete_member(input: &str) -> Option<String> {
    let mut in_string = false;
    let mut escape = false;
    let mut depth_positions: Vec<(char, usize)> = Vec::new();
    let mut last_top_sep: Option<usize> = None;

    for (idx, ch) in input.char_indices() {
        if in_string {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => {
                depth_positions.push((ch, idx));
                last_top_sep = None;
            }
            '}' | ']' => {
                depth_positions.pop();
                last_top_sep = None;
            }
            ',' => {
                last_top_sep = Some(idx);
            }
            _ => {}
        }
    }

    if let Some(comma_idx) = last_top_sep {
        return Some(input[..comma_idx].to_string());
    }
    if let Some((_, open_idx)) = depth_positions.last() {
        let cut = open_idx + 1;
        if cut < input.len() {
            return Some(input[..cut].to_string());
        }
    }
    None
}

/// Progressive token-level stream decoder supporting RFC 6902 JSONL patches, A2UI v1.0 wire
/// lines, and auto-closed partial JSON snapshots across arbitrary split UTF-8 byte chunks.
#[derive(Debug, Default)]
pub struct SpecStreamDecoder {
    pending_utf8: Vec<u8>,
    line_buf: String,
    pub completed_patches: usize,
    pub completed_messages: usize,
    pub partial_snapshots_emitted: usize,
}

impl SpecStreamDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds raw transport bytes possibly split mid-UTF-8 codepoint (e.g. 7-byte chunks).
    pub fn push_bytes(&mut self, bytes: &[u8]) -> Result<Vec<SpecStreamEvent>, A2uiError> {
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        if self
            .pending_utf8
            .len()
            .saturating_add(self.line_buf.len())
            .saturating_add(bytes.len())
            > MAX_SPEC_STREAM_BUF_BYTES
        {
            return Err(A2uiError::ResourceLimitExceeded(format!(
                "SpecStreamDecoder buffer exceeds MAX_SPEC_STREAM_BUF_BYTES ({MAX_SPEC_STREAM_BUF_BYTES})"
            )));
        }
        let mut combined = Vec::with_capacity(self.pending_utf8.len() + bytes.len());
        combined.extend_from_slice(&self.pending_utf8);
        combined.extend_from_slice(bytes);

        let mut decoded = String::with_capacity(combined.len());
        let mut next_pending = Vec::new();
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
                            next_pending.extend_from_slice(&slice[valid_up_to..]);
                            break;
                        }
                    }
                }
            }
        }
        self.pending_utf8 = next_pending;
        if decoded.is_empty() {
            return Ok(Vec::new());
        }
        self.push_chunk(&decoded)
    }

    /// Feeds a UTF-8 token chunk, emitting [`SpecStreamEvent::PatchLine`] /
    /// [`SpecStreamEvent::WireMessage`] for every completed line and
    /// [`SpecStreamEvent::PartialSnapshot`] when an in-flight partial JSON line auto-closes.
    pub fn push_chunk(&mut self, chunk: &str) -> Result<Vec<SpecStreamEvent>, A2uiError> {
        if self.line_buf.len().saturating_add(chunk.len()) > MAX_SPEC_STREAM_BUF_BYTES {
            return Err(A2uiError::ResourceLimitExceeded(format!(
                "SpecStreamDecoder buffer exceeds MAX_SPEC_STREAM_BUF_BYTES ({MAX_SPEC_STREAM_BUF_BYTES})"
            )));
        }
        self.line_buf.push_str(chunk);

        let mut events = Vec::new();
        while let Some(nl_pos) = self.line_buf.find('\n') {
            let raw_line = self.line_buf[..nl_pos].trim_end_matches('\r').trim().to_string();
            self.line_buf.drain(..=nl_pos);
            if raw_line.is_empty() {
                continue;
            }
            self.decode_complete_line(&raw_line, &mut events)?;
        }

        let partial = self.line_buf.trim_start();
        if (partial.starts_with('{') || partial.starts_with('['))
            && let Some(snap) = auto_close_partial_json(partial)
        {
            self.partial_snapshots_emitted += 1;
            events.push(SpecStreamEvent::PartialSnapshot(snap));
        }
        Ok(events)
    }

    /// Flushes any trailing buffered line on EOF.
    pub fn finish(&mut self) -> Result<Vec<SpecStreamEvent>, A2uiError> {
        if !self.pending_utf8.is_empty() {
            self.pending_utf8.clear();
            self.line_buf.push('\u{FFFD}');
        }
        let tail = std::mem::take(&mut self.line_buf);
        let trimmed = tail.trim();
        let mut events = Vec::new();
        if !trimmed.is_empty() {
            self.decode_complete_line(trimmed, &mut events)?;
        }
        Ok(events)
    }

    fn decode_complete_line(
        &mut self,
        line: &str,
        out: &mut Vec<SpecStreamEvent>,
    ) -> Result<(), A2uiError> {
        let val: Value =
            serde_json::from_str(line).map_err(|e| A2uiError::JsonParseError(e.to_string()))?;
        if let Value::Object(ref map) = val
            && map.contains_key("op")
            && map.contains_key("path")
        {
            let patch: JsonPatchOp = serde_json::from_value(val)
                .map_err(|e| A2uiError::JsonParseError(e.to_string()))?;
            self.completed_patches += 1;
            out.push(SpecStreamEvent::PatchLine(patch));
            return Ok(());
        }
        let msgs = parse_a2ui_value_or_envelope(val)?;
        for m in msgs {
            self.completed_messages += 1;
            out.push(SpecStreamEvent::WireMessage(m));
        }
        Ok(())
    }

    /// Applies a single `SpecStream` RFC 6902 patch transactionally to `surface_id` through
    /// [`GenUiVerificationGate::verify_and_seal`], rolling back completely if any equation fails!
    pub fn apply_patch_to_surface_gated(
        session: &mut AguiStreamSession,
        surface_id: &str,
        patch: JsonPatchOp,
        gate: &mut GenUiVerificationGate,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Result<VerifiedSurfaceReceipt, AguiTransactionError> {
        let receipts = session.apply_verified_event(
            AguiEvent::StateDelta {
                surface_id: Some(surface_id.to_string()),
                delta: vec![patch],
            },
            gate,
            viewport_w,
            viewport_h,
        )?;
        receipts
            .into_iter()
            .next()
            .ok_or_else(|| {
                AguiTransactionError::Agui(crate::agui::AguiError::A2ui(
                    A2uiError::UnknownSurface(surface_id.to_string()),
                ))
            })
    }
}

/// Token-compact line-oriented VUX GenUI wire codec (`VUX-SPEC-14` §1.1.4).
///
/// Lowers compact declarative lines directly to canonical [`A2uiMessage`]s (passing through the
/// exact same [`GenUiVerificationGate`]) while reducing wire byte length by `>= 45%` compared to
/// canonical JSON A2UI payloads.
pub struct CompactVuxGenUiCodec;

impl CompactVuxGenUiCodec {
    /// Parses compact line-oriented VUX GenUI syntax into canonical `Vec<A2uiMessage>`.
    pub fn parse(src: &str) -> Result<Vec<A2uiMessage>, A2uiError> {
        let mut surface_id: Option<String> = None;
        let mut root_id: Option<String> = None;
        let mut catalog_id = String::from("vectorux.standard.v1");
        let mut components: Vec<A2uiComponent> = Vec::new();
        let mut comp_index: BTreeMap<String, usize> = BTreeMap::new();
        let mut child_links: Vec<(String, String)> = Vec::new();
        let mut data_updates: Vec<(String, Value)> = Vec::new();

        let mut line_count = 0usize;
        for (line_no, raw_line) in src.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            line_count += 1;
            if line_count > MAX_COMPACT_LINES {
                return Err(A2uiError::ResourceLimitExceeded(format!(
                    "compact GenUI stream exceeds MAX_COMPACT_LINES ({MAX_COMPACT_LINES})"
                )));
            }

            // Handle `data <pointer> <json>` before generic tokenization so JSON values stay intact
            if let Some(rest) = line.strip_prefix("data ") {
                let rest = rest.trim();
                let Some((raw_ptr, json_str)) = rest.split_once(char::is_whitespace) else {
                    return Err(A2uiError::InvalidProtocolMessage(format!(
                        "line {}: expected `data <pointer> <json_value>`",
                        line_no + 1
                    )));
                };
                let ptr = if raw_ptr == "\"\"" || raw_ptr == "$" {
                    ""
                } else {
                    raw_ptr
                };
                let val: Value = serde_json::from_str(json_str.trim()).map_err(|e| {
                    A2uiError::JsonParseError(format!("line {}: {e}", line_no + 1))
                })?;
                data_updates.push((ptr.to_string(), val));
                continue;
            }

            // Split optional trailing `-> <parent_id>` link outside quotes
            let (body_part, parent_opt) = split_arrow_parent(line);
            let tokens = tokenize_compact_line(body_part).map_err(|e| {
                A2uiError::InvalidProtocolMessage(format!("line {}: {e}", line_no + 1))
            })?;
            if tokens.is_empty() {
                continue;
            }

            let op = tokens[0].as_str();
            if op == "surface" {
                if tokens.len() < 3 {
                    return Err(A2uiError::InvalidProtocolMessage(format!(
                        "line {}: expected `surface <id> root=<root_id> [catalog=<id>]`",
                        line_no + 1
                    )));
                }
                surface_id = Some(tokens[1].clone());
                for kv in &tokens[2..] {
                    if let Some(v) = kv.strip_prefix("root=") {
                        root_id = Some(v.to_string());
                    } else if let Some(v) = kv.strip_prefix("catalog=") {
                        catalog_id = v.to_string();
                    }
                }
                continue;
            }

            if tokens.len() < 2 {
                return Err(A2uiError::InvalidProtocolMessage(format!(
                    "line {}: component '{op}' missing id",
                    line_no + 1
                )));
            }
            let id = tokens[1].clone();
            let rest = &tokens[2..];

            let comp = match op {
                "col" => {
                    let mut gap = 12.0f32;
                    let mut padding = None;
                    for kv in rest {
                        if let Some(v) = kv.strip_prefix("gap=") {
                            gap = parse_f32_kv(v, line_no + 1)?;
                        } else if let Some(v) = kv.strip_prefix("pad=") {
                            padding = Some(parse_f32_kv(v, line_no + 1)?);
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Column {
                            children: Vec::new(),
                            gap,
                            padding,
                        },
                    )
                }
                "row" => {
                    let mut gap = 12.0f32;
                    let mut justify = None;
                    let mut align = None;
                    let mut wrap = false;
                    for kv in rest {
                        if let Some(v) = kv.strip_prefix("gap=") {
                            gap = parse_f32_kv(v, line_no + 1)?;
                        } else if let Some(v) = kv.strip_prefix("justify=") {
                            justify = Some(v.to_string());
                        } else if let Some(v) = kv.strip_prefix("align=") {
                            align = Some(v.to_string());
                        } else if let Some(v) = kv.strip_prefix("wrap=") {
                            wrap = v == "true";
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Row {
                            children: Vec::new(),
                            gap,
                            justify,
                            align,
                            wrap,
                        },
                    )
                }
                "card" => {
                    let mut gap = 10.0f32;
                    let mut padding = Some(14.0f32);
                    for kv in rest {
                        if let Some(v) = kv.strip_prefix("gap=") {
                            gap = parse_f32_kv(v, line_no + 1)?;
                        } else if let Some(v) = kv.strip_prefix("pad=") {
                            padding = Some(parse_f32_kv(v, line_no + 1)?);
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Card {
                            children: Vec::new(),
                            gap,
                            padding,
                        },
                    )
                }
                "grid" => {
                    let mut columns = 2u16;
                    let mut gap = 12.0f32;
                    for kv in rest {
                        if let Some(v) = kv.strip_prefix("cols=") {
                            columns = v.parse::<u16>().map_err(|_| {
                                A2uiError::InvalidProtocolMessage(format!(
                                    "line {}: invalid cols='{v}'",
                                    line_no + 1
                                ))
                            })?;
                        } else if let Some(v) = kv.strip_prefix("gap=") {
                            gap = parse_f32_kv(v, line_no + 1)?;
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Grid {
                            children: Vec::new(),
                            columns,
                            gap,
                        },
                    )
                }
                "scroll" => {
                    let mut gap = 10.0f32;
                    let mut height = None;
                    let mut padding = None;
                    for kv in rest {
                        if let Some(v) = kv.strip_prefix("gap=") {
                            gap = parse_f32_kv(v, line_no + 1)?;
                        } else if let Some(v) = kv.strip_prefix("h=") {
                            height = Some(parse_f32_kv(v, line_no + 1)?);
                        } else if let Some(v) = kv.strip_prefix("pad=") {
                            padding = Some(parse_f32_kv(v, line_no + 1)?);
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::ScrollView {
                            children: Vec::new(),
                            gap,
                            height,
                            padding,
                        },
                    )
                }
                "text" => {
                    let text_s = rest.first().cloned().unwrap_or_default();
                    let mut variant = None;
                    for kv in rest.iter().skip(1) {
                        if let Some(v) = kv.strip_prefix("variant=") {
                            variant = Some(v.to_string());
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Text {
                            text: parse_compact_text(&text_s),
                            variant,
                            color: None,
                        },
                    )
                }
                "badge" => {
                    let label_s = rest.first().cloned().unwrap_or_default();
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Badge {
                            label: parse_compact_text(&label_s),
                            background: None,
                            color: None,
                        },
                    )
                }
                "btn" => {
                    let label_s = rest.first().cloned().unwrap_or_default();
                    let mut action = String::new();
                    let mut width = None;
                    let mut height = None;
                    for kv in rest.iter().skip(1) {
                        if let Some(v) = kv.strip_prefix("action=") {
                            action = v.to_string();
                        } else if let Some(v) = kv.strip_prefix("w=") {
                            width = Some(parse_f32_kv(v, line_no + 1)?);
                        } else if let Some(v) = kv.strip_prefix("h=") {
                            height = Some(parse_f32_kv(v, line_no + 1)?);
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Button {
                            label: parse_compact_text(&label_s),
                            action,
                            background: None,
                            color: None,
                            width,
                            height,
                        },
                    )
                }
                "check" | "switch" => {
                    let label_s = rest.first().cloned().unwrap_or_default();
                    let mut checked = false;
                    let mut checked_path = None;
                    for kv in rest.iter().skip(1) {
                        if let Some(v) = kv.strip_prefix("checked=") {
                            checked = v == "true";
                        } else if let Some(v) = kv.strip_prefix("path=") {
                            checked_path = Some(v.to_string());
                        }
                    }
                    let kind = if op == "check" {
                        A2uiCatalogKind::CheckBox {
                            label: parse_compact_text(&label_s),
                            checked,
                            checked_path,
                        }
                    } else {
                        A2uiCatalogKind::Switch {
                            label: parse_compact_text(&label_s),
                            checked,
                            checked_path,
                        }
                    };
                    A2uiComponent::new(id.clone(), kind)
                }
                "input" => {
                    let placeholder = rest.first().cloned().unwrap_or_default();
                    let mut value = None;
                    for kv in rest.iter().skip(1) {
                        if let Some(v) = kv.strip_prefix("value=") {
                            value = Some(parse_compact_text(v));
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::TextField { value, placeholder },
                    )
                }
                "slider" => {
                    let label_s = rest.first().cloned().unwrap_or_default();
                    let mut value = 0.0f64;
                    let mut min = 0.0f64;
                    let mut max = 100.0f64;
                    let mut value_path = None;
                    for kv in rest.iter().skip(1) {
                        if let Some(v) = kv.strip_prefix("val=") {
                            value = parse_f64_kv(v, line_no + 1)?;
                        } else if let Some(v) = kv.strip_prefix("min=") {
                            min = parse_f64_kv(v, line_no + 1)?;
                        } else if let Some(v) = kv.strip_prefix("max=") {
                            max = parse_f64_kv(v, line_no + 1)?;
                        } else if let Some(v) = kv.strip_prefix("path=") {
                            value_path = Some(v.to_string());
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Slider {
                            label: parse_compact_text(&label_s),
                            value,
                            value_path,
                            min,
                            max,
                        },
                    )
                }
                "progress" => {
                    let mut value = 0.0f64;
                    let mut max = 100.0f64;
                    let mut value_path = None;
                    for kv in rest {
                        if let Some(v) = kv.strip_prefix("val=") {
                            value = parse_f64_kv(v, line_no + 1)?;
                        } else if let Some(v) = kv.strip_prefix("max=") {
                            max = parse_f64_kv(v, line_no + 1)?;
                        } else if let Some(v) = kv.strip_prefix("path=") {
                            value_path = Some(v.to_string());
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Progress {
                            value,
                            value_path,
                            max,
                        },
                    )
                }
                "divider" => A2uiComponent::new(id.clone(), A2uiCatalogKind::Divider),
                "tabs" => {
                    let raw_tabs = rest.first().cloned().unwrap_or_default();
                    let tabs: Vec<A2uiTextValue> = raw_tabs
                        .split('|')
                        .filter(|s| !s.is_empty())
                        .map(parse_compact_text)
                        .collect();
                    let mut active = 0usize;
                    let mut active_path = None;
                    for kv in rest.iter().skip(1) {
                        if let Some(v) = kv.strip_prefix("active=") {
                            active = v.parse::<usize>().unwrap_or(0);
                        } else if let Some(v) = kv.strip_prefix("path=") {
                            active_path = Some(v.to_string());
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Tabs {
                            tabs,
                            active,
                            active_path,
                        },
                    )
                }
                "select" => {
                    let label_s = rest.first().cloned().unwrap_or_default();
                    let raw_opts = rest.get(1).cloned().unwrap_or_default();
                    let options: Vec<String> = raw_opts
                        .split('|')
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    let mut selected = None;
                    let mut selected_path = None;
                    let mut placeholder = String::from("Select...");
                    for kv in rest.iter().skip(2) {
                        if let Some(v) = kv.strip_prefix("sel=") {
                            selected = v.parse::<usize>().ok();
                        } else if let Some(v) = kv.strip_prefix("path=") {
                            selected_path = Some(v.to_string());
                        } else if let Some(v) = kv.strip_prefix("placeholder=") {
                            placeholder = v.to_string();
                        }
                    }
                    A2uiComponent::new(
                        id.clone(),
                        A2uiCatalogKind::Select {
                            label: parse_compact_text(&label_s),
                            options,
                            selected,
                            selected_path,
                            placeholder,
                        },
                    )
                }
                other => {
                    return Err(A2uiError::InvalidProtocolMessage(format!(
                        "line {}: unknown compact GenUI directive '{other}'",
                        line_no + 1
                    )));
                }
            };

            if let Some(parent_id) = parent_opt {
                child_links.push((parent_id.to_string(), id.clone()));
            }
            if let Some(&existing_idx) = comp_index.get(&id) {
                components[existing_idx] = comp;
            } else {
                comp_index.insert(id, components.len());
                components.push(comp);
            }
        }

        let sid = surface_id.ok_or_else(|| {
            A2uiError::InvalidProtocolMessage(String::from(
                "compact GenUI payload missing `surface <id> root=<root>` header",
            ))
        })?;
        let rid = root_id.ok_or_else(|| {
            A2uiError::InvalidProtocolMessage(String::from(
                "compact GenUI `surface` header missing `root=<root>`",
            ))
        })?;

        // Wire `-> parent` child links deterministically in declaration order
        for (parent_id, child_id) in child_links {
            let Some(&pidx) = comp_index.get(&parent_id) else {
                return Err(A2uiError::UnknownComponent {
                    surface_id: sid,
                    component_id: parent_id,
                });
            };
            match &mut components[pidx].kind {
                A2uiCatalogKind::Column { children, .. }
                | A2uiCatalogKind::Row { children, .. }
                | A2uiCatalogKind::Card { children, .. }
                | A2uiCatalogKind::Grid { children, .. }
                | A2uiCatalogKind::ScrollView { children, .. }
                | A2uiCatalogKind::Modal { children, .. } => {
                    if !children.contains(&child_id) {
                        children.push(child_id);
                    }
                }
                _ => {
                    return Err(A2uiError::InvalidComponentProperty {
                        surface_id: sid,
                        component_id: parent_id,
                        detail: String::from("compact `-> parent` target is not a container"),
                    });
                }
            }
        }

        let mut msgs = Vec::with_capacity(2 + data_updates.len());
        msgs.push(A2uiMessage::CreateSurface {
            surface_id: sid.clone(),
            catalog_id,
            root_id: rid,
            theme: A2uiTheme::default(),
        });
        if !components.is_empty() {
            msgs.push(A2uiMessage::UpdateComponents {
                surface_id: sid.clone(),
                components,
            });
        }
        for (path, value) in data_updates {
            msgs.push(A2uiMessage::UpdateDataModel {
                surface_id: sid.clone(),
                path,
                value,
            });
        }
        Ok(msgs)
    }

    /// Encodes a surface back to canonical compact wire text for round-trip inspection.
    pub fn encode(surface: &A2uiSurface) -> Result<String, A2uiError> {
        let mut out = format!(
            "surface {} root={} catalog={}\n",
            surface.surface_id, surface.root_id, surface.catalog_id
        );
        let mut visited = std::collections::BTreeSet::new();
        encode_component_rec(surface, &surface.root_id, None, &mut visited, &mut out)?;
        if !surface.data_model.is_null()
            && surface.data_model != Value::Object(serde_json::Map::new())
        {
            out.push_str(&format!("data \"\" {}\n", surface.data_model));
        }
        Ok(out)
    }
}

fn encode_component_rec(
    surface: &A2uiSurface,
    comp_id: &str,
    parent_id: Option<&str>,
    visited: &mut std::collections::BTreeSet<String>,
    out: &mut String,
) -> Result<(), A2uiError> {
    if !visited.insert(comp_id.to_string()) {
        return Ok(());
    }
    let Some(comp) = surface.components.get(comp_id) else {
        return Err(A2uiError::UnknownComponent {
            surface_id: surface.surface_id.clone(),
            component_id: comp_id.to_string(),
        });
    };
    let arrow = parent_id
        .map(|p| format!(" -> {p}"))
        .unwrap_or_default();
    let mut children: &[String] = &[];
    match &comp.kind {
        A2uiCatalogKind::Column {
            children: ch,
            gap,
            padding,
        } => {
            children = ch;
            let pad_s = padding.map(|p| format!(" pad={p}")).unwrap_or_default();
            out.push_str(&format!("col {} gap={gap}{pad_s}{arrow}\n", comp.id));
        }
        A2uiCatalogKind::Row {
            children: ch,
            gap,
            justify,
            align,
            wrap,
        } => {
            children = ch;
            let js = justify
                .as_deref()
                .map(|j| format!(" justify={j}"))
                .unwrap_or_default();
            let als = align
                .as_deref()
                .map(|a| format!(" align={a}"))
                .unwrap_or_default();
            let ws = if *wrap { " wrap=true" } else { "" };
            out.push_str(&format!("row {} gap={gap}{js}{als}{ws}{arrow}\n", comp.id));
        }
        A2uiCatalogKind::Card {
            children: ch,
            gap,
            padding,
        } => {
            children = ch;
            let pad_s = padding.map(|p| format!(" pad={p}")).unwrap_or_default();
            out.push_str(&format!("card {} gap={gap}{pad_s}{arrow}\n", comp.id));
        }
        A2uiCatalogKind::Grid {
            children: ch,
            columns,
            gap,
        } => {
            children = ch;
            out.push_str(&format!(
                "grid {} cols={columns} gap={gap}{arrow}\n",
                comp.id
            ));
        }
        A2uiCatalogKind::ScrollView {
            children: ch,
            gap,
            height,
            padding,
        } => {
            children = ch;
            let hs = height.map(|h| format!(" h={h}")).unwrap_or_default();
            let ps = padding.map(|p| format!(" pad={p}")).unwrap_or_default();
            out.push_str(&format!("scroll {} gap={gap}{hs}{ps}{arrow}\n", comp.id));
        }
        A2uiCatalogKind::Text { text, variant, .. } => {
            let vs = variant
                .as_deref()
                .map(|v| format!(" variant={v}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "text {} {}{vs}{arrow}\n",
                comp.id,
                quote_compact_text(text)
            ));
        }
        A2uiCatalogKind::Badge { label, .. } => {
            out.push_str(&format!(
                "badge {} {}{arrow}\n",
                comp.id,
                quote_compact_text(label)
            ));
        }
        A2uiCatalogKind::Button {
            label,
            action,
            width,
            height,
            ..
        } => {
            let ws = width.map(|w| format!(" w={w}")).unwrap_or_default();
            let hs = height.map(|h| format!(" h={h}")).unwrap_or_default();
            out.push_str(&format!(
                "btn {} {} action={action}{ws}{hs}{arrow}\n",
                comp.id,
                quote_compact_text(label)
            ));
        }
        A2uiCatalogKind::CheckBox {
            label,
            checked,
            checked_path,
        } => {
            let ps = checked_path
                .as_deref()
                .map(|p| format!(" path={p}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "check {} {} checked={checked}{ps}{arrow}\n",
                comp.id,
                quote_compact_text(label)
            ));
        }
        A2uiCatalogKind::Switch {
            label,
            checked,
            checked_path,
        } => {
            let ps = checked_path
                .as_deref()
                .map(|p| format!(" path={p}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "switch {} {} checked={checked}{ps}{arrow}\n",
                comp.id,
                quote_compact_text(label)
            ));
        }
        A2uiCatalogKind::TextField { value, placeholder } => {
            let vs = value
                .as_ref()
                .map(|v| format!(" value={}", quote_compact_text(v)))
                .unwrap_or_default();
            out.push_str(&format!(
                "input {} {}{vs}{arrow}\n",
                comp.id,
                quote_str(placeholder)
            ));
        }
        A2uiCatalogKind::Slider {
            label,
            value,
            value_path,
            min,
            max,
        } => {
            let ps = value_path
                .as_deref()
                .map(|p| format!(" path={p}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "slider {} {} val={value} min={min} max={max}{ps}{arrow}\n",
                comp.id,
                quote_compact_text(label)
            ));
        }
        A2uiCatalogKind::Progress {
            value,
            value_path,
            max,
        } => {
            let ps = value_path
                .as_deref()
                .map(|p| format!(" path={p}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "progress {} val={value} max={max}{ps}{arrow}\n",
                comp.id
            ));
        }
        A2uiCatalogKind::Divider => {
            out.push_str(&format!("divider {}{arrow}\n", comp.id));
        }
        A2uiCatalogKind::Tabs {
            tabs,
            active,
            active_path,
        } => {
            let joined: Vec<String> = tabs
                .iter()
                .map(|t| match t {
                    A2uiTextValue::Literal(s) => s.clone(),
                    A2uiTextValue::Bound { path } => format!("@{path}"),
                    _ => String::from("Tab"),
                })
                .collect();
            let ps = active_path
                .as_deref()
                .map(|p| format!(" path={p}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "tabs {} {} active={active}{ps}{arrow}\n",
                comp.id,
                quote_str(&joined.join("|"))
            ));
        }
        A2uiCatalogKind::Select {
            label,
            options,
            selected,
            selected_path,
            ..
        } => {
            let ss = selected.map(|s| format!(" sel={s}")).unwrap_or_default();
            let ps = selected_path
                .as_deref()
                .map(|p| format!(" path={p}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "select {} {} {}{ss}{ps}{arrow}\n",
                comp.id,
                quote_compact_text(label),
                quote_str(&options.join("|"))
            ));
        }
        _ => {
            return Err(A2uiError::InvalidComponentProperty {
                surface_id: surface.surface_id.clone(),
                component_id: comp.id.clone(),
                detail: String::from("component kind not supported in compact text encoding"),
            });
        }
    }
    for ch in children {
        encode_component_rec(surface, ch, Some(&comp.id), visited, out)?;
    }
    Ok(())
}

/// Chunk-safe progressive parser for [`CompactVuxGenUiCodec`] streams (e.g. 7-byte UTF-8 chunks).
/// Every newly completed line emits an incrementally valid `Vec<A2uiMessage>` snapshot once the
/// `surface` header and root component have arrived.
#[derive(Debug, Default)]
pub struct CompactStreamParser {
    pending_utf8: Vec<u8>,
    partial_line: String,
    committed_src: String,
    pub lines_committed: usize,
}

impl CompactStreamParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_bytes(&mut self, bytes: &[u8]) -> Result<Option<Vec<A2uiMessage>>, A2uiError> {
        if bytes.is_empty() {
            return Ok(None);
        }
        if self
            .pending_utf8
            .len()
            .saturating_add(self.partial_line.len())
            .saturating_add(self.committed_src.len())
            .saturating_add(bytes.len())
            > MAX_SPEC_STREAM_BUF_BYTES
        {
            return Err(A2uiError::ResourceLimitExceeded(format!(
                "CompactStreamParser buffer exceeds MAX_SPEC_STREAM_BUF_BYTES ({MAX_SPEC_STREAM_BUF_BYTES})"
            )));
        }
        let mut combined = Vec::with_capacity(self.pending_utf8.len() + bytes.len());
        combined.extend_from_slice(&self.pending_utf8);
        combined.extend_from_slice(bytes);

        let mut decoded = String::with_capacity(combined.len());
        let mut next_pending = Vec::new();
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
                            next_pending.extend_from_slice(&slice[valid_up_to..]);
                            break;
                        }
                    }
                }
            }
        }
        self.pending_utf8 = next_pending;
        self.partial_line.push_str(&decoded);

        let mut added_line = false;
        while let Some(nl_pos) = self.partial_line.find('\n') {
            let line = self.partial_line[..nl_pos].trim_end_matches('\r').to_string();
            self.partial_line.drain(..=nl_pos);
            if !line.trim().is_empty() && !line.trim_start().starts_with('#') {
                self.committed_src.push_str(&line);
                self.committed_src.push('\n');
                self.lines_committed += 1;
                added_line = true;
            }
        }
        if added_line && self.lines_committed >= 2 {
            Ok(Some(CompactVuxGenUiCodec::parse(&self.committed_src)?))
        } else {
            Ok(None)
        }
    }

    pub fn finish(&mut self) -> Result<Vec<A2uiMessage>, A2uiError> {
        if !self.pending_utf8.is_empty() {
            self.pending_utf8.clear();
            self.partial_line.push('\u{FFFD}');
        }
        let tail = std::mem::take(&mut self.partial_line);
        if !tail.trim().is_empty() && !tail.trim_start().starts_with('#') {
            self.committed_src.push_str(tail.trim());
            self.committed_src.push('\n');
            self.lines_committed += 1;
        }
        CompactVuxGenUiCodec::parse(&self.committed_src)
    }
}

fn parse_compact_text(raw: &str) -> A2uiTextValue {
    if let Some(ptr) = raw.strip_prefix('@')
        && ptr.starts_with('/')
    {
        return A2uiTextValue::Bound {
            path: ptr.to_string(),
        };
    }
    A2uiTextValue::Literal(raw.to_string())
}

fn quote_compact_text(tv: &A2uiTextValue) -> String {
    match tv {
        A2uiTextValue::Literal(s) => quote_str(s),
        A2uiTextValue::Bound { path } => quote_str(&format!("@{path}")),
        A2uiTextValue::Index { .. } => quote_str("@index"),
        A2uiTextValue::Call { .. } => quote_str("@call"),
    }
}

fn quote_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn parse_f32_kv(s: &str, line_no: usize) -> Result<f32, A2uiError> {
    s.parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| {
            A2uiError::InvalidProtocolMessage(format!("line {line_no}: invalid float '{s}'"))
        })
}

fn parse_f64_kv(s: &str, line_no: usize) -> Result<f64, A2uiError> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| {
            A2uiError::InvalidProtocolMessage(format!("line {line_no}: invalid number '{s}'"))
        })
}

fn split_arrow_parent(line: &str) -> (&str, Option<&str>) {
    let mut in_quote = false;
    let mut escape = false;
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut arrow_pos = None;
    while i < bytes.len() {
        let b = bytes[i];
        if in_quote {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_quote = false;
            }
        } else if b == b'"' {
            in_quote = true;
        } else if b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'>' {
            arrow_pos = Some(i);
        }
        i += 1;
    }
    if let Some(pos) = arrow_pos {
        let body = line[..pos].trim_end();
        let parent = line[pos + 2..].trim();
        if !parent.is_empty() {
            return (body, Some(parent));
        }
    }
    (line, None)
}

fn tokenize_compact_line(line: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    let mut escape = false;
    let mut had_token = false;

    for ch in line.chars() {
        if in_quote {
            if escape {
                escape = false;
                match ch {
                    'n' => cur.push('\n'),
                    't' => cur.push('\t'),
                    '"' => cur.push('"'),
                    '\\' => cur.push('\\'),
                    other => cur.push(other),
                }
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_quote = false;
            } else {
                cur.push(ch);
            }
        } else if ch == '"' {
            in_quote = true;
            had_token = true;
        } else if ch.is_whitespace() {
            if had_token || !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
                had_token = false;
            }
        } else {
            cur.push(ch);
            had_token = true;
        }
    }
    if in_quote {
        return Err(String::from("unterminated quoted string"));
    }
    if had_token || !cur.is_empty() {
        tokens.push(cur);
    }
    Ok(tokens)
}
