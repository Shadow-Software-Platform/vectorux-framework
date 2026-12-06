#![forbid(unsafe_code)]
//! Zero-Dependency JSON-RPC 2.0 VSCode Language Server Protocol (LSP) for VectorUX DSL
//! (`vux dsl lsp`, `VUX-SPEC-08` FR-DSL-12, `DIR-02`).
//!
//! Speaks standard `Content-Length: <N>\r\n\r\n<JSON>` framing over `stdin`/`stdout` with:
//! - Strictly zero third-party crates (`std` + `vux-dsl` only).
//! - `#![forbid(unsafe_code)]`.
//! - Live `textDocument/publishDiagnostics` (with clear message + Tip).
//! - VSCode-grade `textDocument/completion` (`insertTextFormat: 2` snippets, fuzzy rank, docs).
//! - Immediate `textDocument/signatureHelp` (parameter docs + active parameter + Tip).
//! - `textDocument/hover` documentation.
//! - Machine-applicable `textDocument/codeAction` QuickFixes (`kind: "quickfix"`).

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Write};

use vux_dsl::{
    DslSeverity, HighlightKind, NodeDecl, Span, compile_dsl, complete_dsl, hover_at, lex_dsl,
    parse_dsl, signature_help,
};

use crate::codec_io::JsonVal;

// ============================================================================
// Minimal Zero-Dependency RFC 8259 JSON Parser (for LSP JSON-RPC 2.0 frames)
// ============================================================================

#[derive(Debug, Clone)]
enum JVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JVal>),
    Obj(BTreeMap<String, JVal>),
}

impl JVal {
    fn as_str(&self) -> Option<&str> {
        match self {
            JVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_u64(&self) -> Option<u64> {
        match self {
            JVal::Num(n) if n.is_finite() && *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[JVal]> {
        match self {
            JVal::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> Option<&JVal> {
        match self {
            JVal::Obj(m) => m.get(key),
            _ => None,
        }
    }

    fn to_codec_val(&self) -> JsonVal {
        match self {
            JVal::Null => JsonVal::Null,
            JVal::Bool(b) => JsonVal::Bool(*b),
            JVal::Num(n) => {
                if n.fract() == 0.0 && *n >= (i64::MIN as f64) && *n <= (i64::MAX as f64) {
                    JsonVal::Int(*n as i64)
                } else {
                    JsonVal::Float(*n)
                }
            }
            JVal::Str(s) => JsonVal::Str(s.clone()),
            JVal::Arr(a) => JsonVal::Arr(a.iter().map(JVal::to_codec_val).collect()),
            JVal::Obj(m) => {
                let mut out = BTreeMap::new();
                for (k, v) in m {
                    out.insert(k.clone(), v.to_codec_val());
                }
                JsonVal::Obj(out)
            }
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
            depth: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }

    fn parse_val(&mut self) -> Result<JVal, String> {
        if self.depth > 64 {
            return Err("JSON nesting depth exceeded".into());
        }
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return Err("unexpected end of JSON".into());
        }
        match self.bytes[self.pos] {
            b'"' => self.parse_str().map(JVal::Str),
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b't' => self.expect_lit(b"true", JVal::Bool(true)),
            b'f' => self.expect_lit(b"false", JVal::Bool(false)),
            b'n' => self.expect_lit(b"null", JVal::Null),
            b'-' | b'0'..=b'9' => self.parse_num(),
            other => Err(format!("unexpected JSON byte 0x{:02x} at {}", other, self.pos)),
        }
    }

    fn expect_lit(&mut self, lit: &[u8], val: JVal) -> Result<JVal, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid JSON literal at {}", self.pos))
        }
    }

    fn parse_str(&mut self) -> Result<String, String> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err("expected '\"'".into());
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    if self.pos >= self.bytes.len() {
                        return Err("unterminated JSON escape".into());
                    }
                    let esc = self.bytes[self.pos];
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code)
                                && self.bytes[self.pos..].starts_with(b"\\u")
                            {
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if (0xDC00..=0xDFFF).contains(&low) {
                                    let cp = 0x10000
                                        + (((code as u32 - 0xD800) << 10)
                                            | (low as u32 - 0xDC00));
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                    }
                                }
                            } else if let Some(ch) = char::from_u32(code as u32) {
                                out.push(ch);
                            }
                        }
                        _ => return Err(format!("invalid escape '\\{}'", esc as char)),
                    }
                }
                _ if b < 0x20 => {
                    return Err(format!("unescaped control byte 0x{:02X} in JSON string", b));
                }
                _ if b < 0x80 => out.push(b as char),
                _ => {
                    // O(1) single multi-byte UTF-8 sequence decode (never scans to EOF -> eliminates O(N^2) DoS)
                    let start = self.pos - 1;
                    let width = if (b & 0xE0) == 0xC0 {
                        2
                    } else if (b & 0xF0) == 0xE0 {
                        3
                    } else if (b & 0xF8) == 0xF0 {
                        4
                    } else {
                        return Err(String::from("invalid UTF-8 leading byte in JSON string"));
                    };
                    if start + width > self.bytes.len() {
                        return Err(String::from("truncated UTF-8 sequence in JSON string"));
                    }
                    let s = std::str::from_utf8(&self.bytes[start..start + width])
                        .map_err(|_| String::from("invalid UTF-8 in JSON string"))?;
                    let ch = s.chars().next().ok_or_else(|| String::from("empty UTF-8"))?;
                    out.push(ch);
                    self.pos = start + width;
                }
            }
        }
        Err("unterminated JSON string".into())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("truncated \\uXXXX escape".into());
        }
        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| String::from("non-ASCII hex"))?;
        self.pos += 4;
        u16::from_str_radix(hex, 16).map_err(|_| format!("invalid hex '{}'", hex))
    }

    fn parse_num(&mut self) -> Result<JVal, String> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len()
            && matches!(
                self.bytes[self.pos],
                b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-'
            )
        {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| String::from("invalid number"))?;
        let n: f64 = s.parse().map_err(|_| format!("invalid JSON number '{}'", s))?;
        if !n.is_finite() {
            return Err(format!("non-finite JSON number '{}'", s));
        }
        Ok(JVal::Num(n))
    }

    fn parse_arr(&mut self) -> Result<JVal, String> {
        self.depth += 1;
        self.pos += 1; // '['
        let mut out = Vec::new();
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(JVal::Arr(out));
        }
        loop {
            out.push(self.parse_val()?);
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(&b',') => self.pos += 1,
                Some(&b']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(JVal::Arr(out));
                }
                _ => return Err("expected ',' or ']' in JSON array".into()),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JVal, String> {
        self.depth += 1;
        self.pos += 1; // '{'
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(JVal::Obj(map));
        }
        loop {
            self.skip_ws();
            let k = self.parse_str()?;
            self.skip_ws();
            if self.bytes.get(self.pos) != Some(&b':') {
                return Err("expected ':' in JSON object".into());
            }
            self.pos += 1;
            let v = self.parse_val()?;
            map.insert(k, v);
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(&b',') => self.pos += 1,
                Some(&b'}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(JVal::Obj(map));
                }
                _ => return Err("expected ',' or '}' in JSON object".into()),
            }
        }
    }
}

fn parse_json(src: &str) -> Result<JVal, String> {
    let mut p = JsonParser::new(src);
    let val = p.parse_val()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err("trailing characters after JSON value".into());
    }
    Ok(val)
}

// ============================================================================
// LSP Framing & Conversion Helpers
// ============================================================================

const MAX_LSP_MESSAGE_BYTES: usize = 4 * 1024 * 1024;
const MAX_LSP_HEADER_LINE_BYTES: u64 = 8 * 1024;
const MAX_LSP_HEADER_COUNT: usize = 32;

fn read_lsp_message<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    let mut content_length: Option<usize> = None;
    let mut saw_any_header = false;
    let mut header_count = 0usize;
    let mut header_line = String::new();
    loop {
        header_line.clear();
        let n = io::Read::take(&mut *reader, MAX_LSP_HEADER_LINE_BYTES + 1)
            .read_line(&mut header_line)?;
        if n as u64 > MAX_LSP_HEADER_LINE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "LSP header line exceeds 8 KiB cap",
            ));
        }
        if n == 0 {
            if !saw_any_header {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated LSP header before body",
            ));
        }
        let trimmed = header_line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if !saw_any_header {
                continue;
            }
            break;
        }
        header_count += 1;
        if header_count > MAX_LSP_HEADER_COUNT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "LSP header count exceeds 32 cap",
            ));
        }
        saw_any_header = true;
        if let Some((k, v)) = trimmed.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            let parsed = v.trim().parse::<usize>().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("malformed LSP Content-Length header: {:?}", v.trim()),
                )
            })?;
            if let Some(prev) = content_length
                && prev != parsed
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "conflicting duplicate LSP Content-Length headers",
                ));
            }
            content_length = Some(parsed);
        }
    }
    let len = match content_length {
        Some(l) if l <= MAX_LSP_MESSAGE_BYTES => l,
        Some(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "LSP Content-Length exceeds 4 MiB cap",
            ));
        }
        None => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "missing required LSP Content-Length header",
            ));
        }
    };
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    String::from_utf8(buf)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn write_lsp_message<W: Write>(writer: &mut W, val: &JsonVal) -> Result<(), String> {
    let body = val
        .to_canonical_json()
        .map_err(|e| format!("JSON encode error: {:?}", e))?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer
        .write_all(header.as_bytes())
        .and_then(|_| writer.write_all(body.as_bytes()))
        .and_then(|_| writer.flush())
        .map_err(|e| format!("stdout write error: {}", e))
}

/// Converts a UTF-8 byte offset in `src` to 0-based LSP `(line, utf16_character)` per LSP 3.17.
fn byte_offset_to_lsp_utf16_pos(src: &str, byte_offset: usize) -> (u32, u32) {
    let clamped = byte_offset.min(src.len());
    let mut line = 0u32;
    let mut utf16_col = 0u32;
    for (idx, ch) in src.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line = line.saturating_add(1);
            utf16_col = 0;
        } else {
            utf16_col = utf16_col.saturating_add(ch.len_utf16() as u32);
        }
    }
    (line, utf16_col)
}

/// Converts 0-based LSP `(line, utf16_character)` to exact UTF-8 byte offset in `src`.
fn lsp_utf16_pos_to_byte_offset(src: &str, target_line0: u32, target_utf16_col: u32) -> usize {
    let mut line = 0u32;
    let mut utf16_col = 0u32;
    for (idx, ch) in src.char_indices() {
        if line == target_line0 && utf16_col >= target_utf16_col {
            return idx;
        }
        if line > target_line0 {
            return idx;
        }
        if ch == '\n' {
            if line == target_line0 {
                return idx;
            }
            line = line.saturating_add(1);
            utf16_col = 0;
        } else {
            utf16_col = utf16_col.saturating_add(ch.len_utf16() as u32);
        }
    }
    src.len()
}

fn bytes_to_lsp_range(src: &str, byte_start: usize, byte_end: usize) -> JsonVal {
    let (sl, sc) = byte_offset_to_lsp_utf16_pos(src, byte_start);
    let (el, ec) = byte_offset_to_lsp_utf16_pos(src, byte_end.max(byte_start));
    let mut start_o = JsonVal::obj();
    start_o.insert("line".into(), JsonVal::Uint(sl as u64));
    start_o.insert("character".into(), JsonVal::Uint(sc as u64));
    let mut end_o = JsonVal::obj();
    end_o.insert("line".into(), JsonVal::Uint(el as u64));
    end_o.insert("character".into(), JsonVal::Uint(ec as u64));
    let mut r = JsonVal::obj();
    r.insert("start".into(), JsonVal::from_obj(start_o));
    r.insert("end".into(), JsonVal::from_obj(end_o));
    JsonVal::from_obj(r)
}

fn lsp_pos_to_offset(src: &str, params: &JVal) -> usize {
    let line0 = params
        .get("position")
        .and_then(|p| p.get("line"))
        .and_then(JVal::as_u64)
        .unwrap_or(0) as u32;
    let char0 = params
        .get("position")
        .and_then(|p| p.get("character"))
        .and_then(JVal::as_u64)
        .unwrap_or(0) as u32;
    lsp_utf16_pos_to_byte_offset(src, line0, char0)
}

fn build_diagnostics_notification(uri: &str, src: &str) -> JsonVal {
    let bundle = compile_dsl(src);
    let mut diags = Vec::with_capacity(bundle.diagnostics.len());
    for d in &bundle.diagnostics {
        let sev = match d.severity {
            DslSeverity::Error => 1u64,
            DslSeverity::Warning => 2u64,
            DslSeverity::Info => 3u64,
            DslSeverity::Hint => 4u64,
        };
        let mut msg = format!("{}\nTip: {}", d.message, d.tip);
        if let Some(ref fix) = d.suggested_fix {
            msg.push_str(&format!("\nSuggested Fix: {}", fix.title));
        }
        let mut obj = JsonVal::obj();
        obj.insert(
            "range".into(),
            bytes_to_lsp_range(src, d.span.byte_start, d.span.byte_end),
        );
        obj.insert("severity".into(), JsonVal::Uint(sev));
        obj.insert("code".into(), JsonVal::str_val(&d.code));
        obj.insert("source".into(), JsonVal::str_val("vectorux-dsl"));
        obj.insert("message".into(), JsonVal::str_val(msg));
        diags.push(JsonVal::from_obj(obj));
    }
    let mut params = JsonVal::obj();
    params.insert("uri".into(), JsonVal::str_val(uri));
    params.insert("diagnostics".into(), JsonVal::Arr(diags));

    let mut notif = JsonVal::obj();
    notif.insert("jsonrpc".into(), JsonVal::str_val("2.0"));
    notif.insert(
        "method".into(),
        JsonVal::str_val("textDocument/publishDiagnostics"),
    );
    notif.insert("params".into(), JsonVal::from_obj(params));
    JsonVal::from_obj(notif)
}

fn build_response(id: &JVal, result: JsonVal) -> JsonVal {
    let mut obj = JsonVal::obj();
    obj.insert("jsonrpc".into(), JsonVal::str_val("2.0"));
    obj.insert("id".into(), id.to_codec_val());
    obj.insert("result".into(), result);
    JsonVal::from_obj(obj)
}

fn build_error_response(id: Option<&JVal>, code: i64, message: &str) -> JsonVal {
    let mut err_obj = JsonVal::obj();
    err_obj.insert("code".into(), JsonVal::Int(code));
    err_obj.insert("message".into(), JsonVal::str_val(message));
    let mut obj = JsonVal::obj();
    obj.insert("jsonrpc".into(), JsonVal::str_val("2.0"));
    obj.insert(
        "id".into(),
        id.map(JVal::to_codec_val).unwrap_or(JsonVal::Null),
    );
    obj.insert("error".into(), JsonVal::from_obj(err_obj));
    JsonVal::from_obj(obj)
}

// ============================================================================
// Main Stdio LSP Loop
// ============================================================================

/// Runs the zero-dependency JSON-RPC 2.0 VectorUX DSL Language Server over stdio.
pub fn run_stdio_lsp() -> Result<u8, String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    run_lsp_loop(&mut reader, &mut writer)
}

/// Generic testable LSP loop operating on arbitrary `BufRead` / `Write` streams.
pub fn run_lsp_loop<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
) -> Result<u8, String> {
    let mut docs: BTreeMap<String, String> = BTreeMap::new();
    let mut shutdown_requested = false;

    while let Some(raw) = read_lsp_message(reader).map_err(|e| format!("LSP read error: {}", e))? {
        let msg = match parse_json(&raw) {
            Ok(v) => v,
            Err(e) => {
                write_lsp_message(
                    writer,
                    &build_error_response(None, -32700, &format!("Parse error: {}", e)),
                )?;
                continue;
            }
        };
        let method = msg.get("method").and_then(JVal::as_str).unwrap_or("");
        let id = msg.get("id");
        let params = msg.get("params");

        match method {
            "initialize" => {
                let mut comp_opt = JsonVal::obj();
                comp_opt.insert(
                    "triggerCharacters".into(),
                    JsonVal::Arr(
                        [".", ":", "$", "(", " ", "#", "@"]
                            .into_iter()
                            .map(JsonVal::str_val)
                            .collect(),
                    ),
                );
                let mut sig_opt = JsonVal::obj();
                sig_opt.insert(
                    "triggerCharacters".into(),
                    JsonVal::Arr(["(", ","].into_iter().map(JsonVal::str_val).collect()),
                );
                let mut sem_legend = JsonVal::obj();
                sem_legend.insert(
                    "tokenTypes".into(),
                    JsonVal::Arr(
                        [
                            "keyword",
                            "type",
                            "property",
                            "string",
                            "number",
                            "enumMember",
                            "variable",
                            "class",
                            "comment",
                            "operator",
                            "event",
                            "function",
                        ]
                        .into_iter()
                        .map(JsonVal::str_val)
                        .collect(),
                    ),
                );
                sem_legend.insert("tokenModifiers".into(), JsonVal::Arr(Vec::new()));
                let mut sem_opt = JsonVal::obj();
                sem_opt.insert("legend".into(), JsonVal::from_obj(sem_legend));
                sem_opt.insert("full".into(), JsonVal::Bool(true));

                let mut caps = JsonVal::obj();
                caps.insert("textDocumentSync".into(), JsonVal::Uint(1)); // Full sync
                caps.insert("completionProvider".into(), JsonVal::from_obj(comp_opt));
                caps.insert("signatureHelpProvider".into(), JsonVal::from_obj(sig_opt));
                caps.insert("hoverProvider".into(), JsonVal::Bool(true));
                caps.insert("codeActionProvider".into(), JsonVal::Bool(true));
                caps.insert("definitionProvider".into(), JsonVal::Bool(true));
                caps.insert("referencesProvider".into(), JsonVal::Bool(true));
                caps.insert("documentSymbolProvider".into(), JsonVal::Bool(true));
                caps.insert("documentFormattingProvider".into(), JsonVal::Bool(true));
                caps.insert("semanticTokensProvider".into(), JsonVal::from_obj(sem_opt));

                let mut info = JsonVal::obj();
                info.insert("name".into(), JsonVal::str_val("vectorux-dsl-lsp"));
                info.insert("version".into(), JsonVal::str_val("2.0.0"));

                let mut res = JsonVal::obj();
                res.insert("capabilities".into(), JsonVal::from_obj(caps));
                res.insert("serverInfo".into(), JsonVal::from_obj(info));

                if let Some(req_id) = id {
                    write_lsp_message(writer, &build_response(req_id, JsonVal::from_obj(res)))?;
                }
            }
            "initialized" => {}
            "shutdown" => {
                shutdown_requested = true;
                if let Some(req_id) = id {
                    write_lsp_message(writer, &build_response(req_id, JsonVal::Null))?;
                }
            }
            "exit" => {
                return Ok(if shutdown_requested { 0 } else { 1 });
            }
            "textDocument/didOpen" => {
                if let Some(td) = params.and_then(|p| p.get("textDocument"))
                    && let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(JVal::as_str),
                        td.get("text").and_then(JVal::as_str),
                    )
                {
                    docs.insert(uri.to_string(), text.to_string());
                    let notif = build_diagnostics_notification(uri, text);
                    write_lsp_message(writer, &notif)?;
                }
            }
            "textDocument/didChange" => {
                if let Some(p) = params
                    && let Some(uri) = p
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(JVal::as_str)
                    && let Some(changes) = p.get("contentChanges").and_then(JVal::as_arr)
                    && let Some(last_text) =
                        changes.last().and_then(|c| c.get("text")).and_then(JVal::as_str)
                {
                    docs.insert(uri.to_string(), last_text.to_string());
                    let notif = build_diagnostics_notification(uri, last_text);
                    write_lsp_message(writer, &notif)?;
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(JVal::as_str)
                {
                    docs.remove(uri);
                }
            }
            "textDocument/completion" => {
                if let Some(req_id) = id {
                    let mut items_arr = Vec::new();
                    if let Some(p) = params
                        && let Some(uri) = p
                            .get("textDocument")
                            .and_then(|td| td.get("uri"))
                            .and_then(JVal::as_str)
                        && let Some(src) = docs.get(uri)
                    {
                        let offset = lsp_pos_to_offset(src, p);
                        let res = complete_dsl(src, offset);
                        let replace_range =
                            bytes_to_lsp_range(src, res.replace_start, res.replace_end);
                        for (idx, it) in res.items.iter().enumerate() {
                            let mut doc_obj = JsonVal::obj();
                            doc_obj.insert("kind".into(), JsonVal::str_val("markdown"));
                            doc_obj.insert(
                                "value".into(),
                                JsonVal::str_val(format!(
                                    "{}\n\n**Tip:** {}",
                                    it.documentation, it.tip
                                )),
                            );

                            let mut te = JsonVal::obj();
                            te.insert("range".into(), replace_range.clone());
                            te.insert("newText".into(), JsonVal::str_val(&it.insert_text));

                            let mut item = JsonVal::obj();
                            item.insert("label".into(), JsonVal::str_val(&it.label));
                            item.insert("kind".into(), JsonVal::Uint(it.kind.lsp_kind() as u64));
                            item.insert("detail".into(), JsonVal::str_val(&it.detail));
                            item.insert("documentation".into(), JsonVal::from_obj(doc_obj));
                            item.insert("insertText".into(), JsonVal::str_val(&it.insert_text));
                            item.insert(
                                "insertTextFormat".into(),
                                JsonVal::Uint(if it.is_snippet { 2 } else { 1 }),
                            );
                            item.insert(
                                "sortText".into(),
                                JsonVal::str_val(format!("{:04}_{}", idx, it.label)),
                            );
                            item.insert("textEdit".into(), JsonVal::from_obj(te));
                            items_arr.push(JsonVal::from_obj(item));
                        }
                    }
                    let mut list = JsonVal::obj();
                    list.insert("isIncomplete".into(), JsonVal::Bool(false));
                    list.insert("items".into(), JsonVal::Arr(items_arr));
                    write_lsp_message(writer, &build_response(req_id, JsonVal::from_obj(list)))?;
                }
            }
            "textDocument/signatureHelp" => {
                if let Some(req_id) = id {
                    let result = if let Some(p) = params
                        && let Some(uri) = p
                            .get("textDocument")
                            .and_then(|td| td.get("uri"))
                            .and_then(JVal::as_str)
                        && let Some(src) = docs.get(uri)
                    {
                        let offset = lsp_pos_to_offset(src, p);
                        if let Some(sh) = signature_help(src, offset) {
                            let param_arr: Vec<JsonVal> = sh
                                .parameters
                                .iter()
                                .map(|pm| {
                                    let mut po = JsonVal::obj();
                                    po.insert(
                                        "label".into(),
                                        JsonVal::str_val(format!("{}: {}", pm.name, pm.type_sig)),
                                    );
                                    po.insert(
                                        "documentation".into(),
                                        JsonVal::str_val(format!(
                                            "{} (default: {})",
                                            pm.description, pm.default_val
                                        )),
                                    );
                                    JsonVal::from_obj(po)
                                })
                                .collect();
                            let mut sig = JsonVal::obj();
                            sig.insert("label".into(), JsonVal::str_val(&sh.label));
                            sig.insert(
                                "documentation".into(),
                                JsonVal::str_val(format!("{}\nTip: {}", sh.documentation, sh.tip)),
                            );
                            sig.insert("parameters".into(), JsonVal::Arr(param_arr));

                            let mut out = JsonVal::obj();
                            out.insert("signatures".into(), JsonVal::Arr(vec![JsonVal::from_obj(sig)]));
                            out.insert("activeSignature".into(), JsonVal::Uint(0));
                            out.insert(
                                "activeParameter".into(),
                                JsonVal::Uint(sh.active_parameter as u64),
                            );
                            JsonVal::from_obj(out)
                        } else {
                            JsonVal::Null
                        }
                    } else {
                        JsonVal::Null
                    };
                    write_lsp_message(writer, &build_response(req_id, result))?;
                }
            }
            "textDocument/hover" => {
                if let Some(req_id) = id {
                    let result = if let Some(p) = params
                        && let Some(uri) = p
                            .get("textDocument")
                            .and_then(|td| td.get("uri"))
                            .and_then(JVal::as_str)
                        && let Some(src) = docs.get(uri)
                    {
                        let offset = lsp_pos_to_offset(src, p);
                        if let Some(hv) = hover_at(src, offset) {
                            let mut contents = JsonVal::obj();
                            contents.insert("kind".into(), JsonVal::str_val("markdown"));
                            contents.insert(
                                "value".into(),
                                JsonVal::str_val(format!(
                                    "**{}** `{}`\n\n{}\n\n**Tip:** {}",
                                    hv.title, hv.signature, hv.description, hv.tip
                                )),
                            );
                            let mut out = JsonVal::obj();
                            out.insert("contents".into(), JsonVal::from_obj(contents));
                            JsonVal::from_obj(out)
                        } else {
                            JsonVal::Null
                        }
                    } else {
                        JsonVal::Null
                    };
                    write_lsp_message(writer, &build_response(req_id, result))?;
                }
            }
            "textDocument/codeAction" => {
                if let Some(req_id) = id {
                    let mut actions = Vec::new();
                    if let Some(p) = params
                        && let Some(uri) = p
                            .get("textDocument")
                            .and_then(|td| td.get("uri"))
                            .and_then(JVal::as_str)
                        && let Some(src) = docs.get(uri)
                    {
                        let bundle = compile_dsl(src);
                        let req_start_line = p
                            .get("range")
                            .and_then(|r| r.get("start"))
                            .and_then(|s| s.get("line"))
                            .and_then(JVal::as_u64)
                            .unwrap_or(0) as u32;
                        let req_end_line = p
                            .get("range")
                            .and_then(|r| r.get("end"))
                            .and_then(|s| s.get("line"))
                            .and_then(JVal::as_u64)
                            .unwrap_or(u32::MAX as u64) as u32;

                        for d in &bundle.diagnostics {
                            let (d_line0, _) = byte_offset_to_lsp_utf16_pos(src, d.span.byte_start);
                            if d_line0 < req_start_line || d_line0 > req_end_line {
                                continue;
                            }
                            if let Some(ref fix) = d.suggested_fix {
                                let edits: Vec<JsonVal> = fix
                                    .edits
                                    .iter()
                                    .map(|e| {
                                        let mut eo = JsonVal::obj();
                                        eo.insert(
                                            "range".into(),
                                            bytes_to_lsp_range(src, e.byte_start, e.byte_end),
                                        );
                                        eo.insert("newText".into(), JsonVal::str_val(&e.replacement));
                                        JsonVal::from_obj(eo)
                                    })
                                    .collect();
                                let mut changes = JsonVal::obj();
                                changes.insert(uri.to_string(), JsonVal::Arr(edits));
                                let mut edit = JsonVal::obj();
                                edit.insert("changes".into(), JsonVal::from_obj(changes));

                                let mut act = JsonVal::obj();
                                act.insert("title".into(), JsonVal::str_val(&fix.title));
                                act.insert("kind".into(), JsonVal::str_val("quickfix"));
                                act.insert("isPreferred".into(), JsonVal::Bool(true));
                                act.insert("edit".into(), JsonVal::from_obj(edit));
                                actions.push(JsonVal::from_obj(act));
                            }
                        }
                    }
                    write_lsp_message(writer, &build_response(req_id, JsonVal::Arr(actions)))?;
                }
            }
            "textDocument/definition" => {
                if let Some(req_id) = id {
                    let result = if let Some(p) = params {
                        let uri = p
                            .get("textDocument")
                            .and_then(|t| t.get("uri"))
                            .and_then(JVal::as_str)
                            .unwrap_or("");
                        if let Some(src) = docs.get(uri) {
                            let off = lsp_pos_to_offset(src, p);
                            find_definition_location(uri, src, off)
                                .unwrap_or(JsonVal::Null)
                        } else {
                            JsonVal::Null
                        }
                    } else {
                        JsonVal::Null
                    };
                    write_lsp_message(writer, &build_response(req_id, result))?;
                }
            }
            "textDocument/references" => {
                if let Some(req_id) = id {
                    let mut locs = Vec::new();
                    if let Some(p) = params {
                        let uri = p
                            .get("textDocument")
                            .and_then(|t| t.get("uri"))
                            .and_then(JVal::as_str)
                            .unwrap_or("");
                        if let Some(src) = docs.get(uri) {
                            let off = lsp_pos_to_offset(src, p);
                            locs = find_reference_locations(uri, src, off);
                        }
                    }
                    write_lsp_message(writer, &build_response(req_id, JsonVal::Arr(locs)))?;
                }
            }
            "textDocument/documentSymbol" => {
                if let Some(req_id) = id {
                    let mut syms = Vec::new();
                    if let Some(p) = params {
                        let uri = p
                            .get("textDocument")
                            .and_then(|t| t.get("uri"))
                            .and_then(JVal::as_str)
                            .unwrap_or("");
                        if let Some(src) = docs.get(uri) {
                            syms = build_document_symbols(src);
                        }
                    }
                    write_lsp_message(writer, &build_response(req_id, JsonVal::Arr(syms)))?;
                }
            }
            "textDocument/formatting" => {
                if let Some(req_id) = id {
                    let mut edits = Vec::new();
                    if let Some(p) = params {
                        let uri = p
                            .get("textDocument")
                            .and_then(|t| t.get("uri"))
                            .and_then(JVal::as_str)
                            .unwrap_or("");
                        if let Some(src) = docs.get(uri) {
                            let formatted = format_vux_dsl(src);
                            if formatted != *src {
                                let mut edit = JsonVal::obj();
                                edit.insert(
                                    "range".into(),
                                    bytes_to_lsp_range(src, 0, src.len()),
                                );
                                edit.insert("newText".into(), JsonVal::str_val(formatted));
                                edits.push(JsonVal::from_obj(edit));
                            }
                        }
                    }
                    write_lsp_message(writer, &build_response(req_id, JsonVal::Arr(edits)))?;
                }
            }
            "textDocument/semanticTokens/full" => {
                if let Some(req_id) = id {
                    let data = if let Some(p) = params {
                        let uri = p
                            .get("textDocument")
                            .and_then(|t| t.get("uri"))
                            .and_then(JVal::as_str)
                            .unwrap_or("");
                        if let Some(src) = docs.get(uri) {
                            encode_semantic_tokens(src)
                        } else {
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    };
                    let mut res = JsonVal::obj();
                    res.insert(
                        "data".into(),
                        JsonVal::Arr(data.into_iter().map(|n| JsonVal::Uint(n as u64)).collect()),
                    );
                    write_lsp_message(writer, &build_response(req_id, JsonVal::from_obj(res)))?;
                }
            }
            other => {
                if let Some(req_id) = id {
                    write_lsp_message(
                        writer,
                        &build_error_response(
                            Some(req_id),
                            -32601,
                            &format!("Method not found: {}", other),
                        ),
                    )?;
                }
            }
        }
    }

    Ok(0)
}

// ============================================================================
// LSP 3.17 Navigation, Outline, Formatting & Semantic Tokens Engines
// ============================================================================

fn ident_under_offset(src: &str, byte_offset: usize) -> Option<String> {
    let bytes = src.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let pos = byte_offset.min(bytes.len().saturating_sub(1));
    let is_sym = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.');
    let mut start = pos;
    while start > 0 && is_sym(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = pos;
    while end < bytes.len() && is_sym(bytes[end]) {
        end += 1;
    }
    if start < end {
        Some(src[start..end].trim_matches('.').to_string())
    } else {
        None
    }
}

fn lsp_location(uri: &str, src: &str, span: Span) -> JsonVal {
    let mut o = JsonVal::obj();
    o.insert("uri".into(), JsonVal::str_val(uri));
    o.insert(
        "range".into(),
        bytes_to_lsp_range(src, span.byte_start, span.byte_end),
    );
    JsonVal::from_obj(o)
}

fn find_node_def_span(nodes: &[NodeDecl], target: &str) -> Option<Span> {
    for n in nodes {
        if n.id.as_deref() == Some(target) {
            return Some(n.span);
        }
        if let Some(sp) = find_node_def_span(&n.children, target) {
            return Some(sp);
        }
    }
    None
}

fn find_definition_location(uri: &str, src: &str, byte_offset: usize) -> Option<JsonVal> {
    let raw_sym = ident_under_offset(src, byte_offset)?;
    let sym = raw_sym.trim_start_matches(['$', '#']);
    let short = sym.rsplit('.').next().unwrap_or(sym);
    let parsed = parse_dsl(src);

    for tb in &parsed.doc.tokens {
        if tb.name == sym {
            return Some(lsp_location(uri, src, tb.span));
        }
        for entry in &tb.entries {
            if entry.key == sym || entry.key == short || format!("{}.{}", tb.name, entry.key) == sym
            {
                return Some(lsp_location(uri, src, entry.key_span));
            }
        }
    }
    for th in &parsed.doc.themes {
        if th.name == sym {
            return Some(lsp_location(uri, src, th.span));
        }
    }
    for comp in &parsed.doc.components {
        if comp.name == sym {
            return Some(lsp_location(uri, src, comp.span));
        }
    }
    for sc in &parsed.doc.screens {
        if sc.id == sym {
            return Some(lsp_location(uri, src, sc.span));
        }
        if let Some(sp) = find_node_def_span(&sc.children, sym) {
            return Some(lsp_location(uri, src, sp));
        }
    }
    for nav in &parsed.doc.navigations {
        if nav.id == sym {
            return Some(lsp_location(uri, src, nav.span));
        }
        for vp in &nav.viewports {
            if vp.id == sym {
                return Some(lsp_location(uri, src, vp.span));
            }
        }
    }
    None
}

fn find_reference_locations(uri: &str, src: &str, byte_offset: usize) -> Vec<JsonVal> {
    let Some(raw_sym) = ident_under_offset(src, byte_offset) else {
        return Vec::new();
    };
    let needle = raw_sym.trim_start_matches(['$', '#']);
    let short = needle.rsplit('.').next().unwrap_or(needle);
    if short.is_empty() {
        return Vec::new();
    }
    let lex = lex_dsl(src);
    let mut locs = Vec::new();
    for tok in &lex.tokens {
        let stripped = tok.raw.trim_start_matches(['$', '#', '.']);
        if stripped == needle || stripped == short {
            locs.push(lsp_location(uri, src, tok.span));
        }
    }
    locs
}

fn make_doc_symbol(
    name: &str,
    kind: u64,
    src: &str,
    span: Span,
    children: Vec<JsonVal>,
) -> JsonVal {
    let range = bytes_to_lsp_range(src, span.byte_start, span.byte_end);
    let mut o = JsonVal::obj();
    o.insert("name".into(), JsonVal::str_val(name));
    o.insert("kind".into(), JsonVal::Uint(kind));
    o.insert("range".into(), range.clone());
    o.insert("selectionRange".into(), range);
    if !children.is_empty() {
        o.insert("children".into(), JsonVal::Arr(children));
    }
    JsonVal::from_obj(o)
}

fn collect_node_symbols(nodes: &[NodeDecl], src: &str) -> Vec<JsonVal> {
    let mut out = Vec::new();
    for n in nodes {
        let label = match &n.id {
            Some(id) => format!("{} #{}", n.kind, id),
            None => n.kind.clone(),
        };
        let kids = collect_node_symbols(&n.children, src);
        out.push(make_doc_symbol(&label, 13, src, n.span, kids)); // SymbolKind::Variable (13)
    }
    out
}

fn build_document_symbols(src: &str) -> Vec<JsonVal> {
    let parsed = parse_dsl(src);
    let mut syms = Vec::new();
    for tb in &parsed.doc.tokens {
        let kids: Vec<JsonVal> = tb
            .entries
            .iter()
            .map(|e| make_doc_symbol(&e.key, 14, src, e.key_span, Vec::new())) // Constant (14)
            .collect();
        syms.push(make_doc_symbol(
            &format!("tokens {}", tb.name),
            2, // Module
            src,
            tb.span,
            kids,
        ));
    }
    for th in &parsed.doc.themes {
        syms.push(make_doc_symbol(&format!("theme {}", th.name), 5, src, th.span, Vec::new()));
    }
    for c in &parsed.doc.components {
        let kids = collect_node_symbols(&c.children, src);
        syms.push(make_doc_symbol(&format!("component {}", c.name), 5, src, c.span, kids));
    }
    for sc in &parsed.doc.screens {
        let kids = collect_node_symbols(&sc.children, src);
        syms.push(make_doc_symbol(&format!("screen {}", sc.id), 5, src, sc.span, kids));
    }
    for nav in &parsed.doc.navigations {
        let kids: Vec<JsonVal> = nav
            .viewports
            .iter()
            .map(|vp| make_doc_symbol(&format!("viewport {}", vp.id), 10, src, vp.span, Vec::new()))
            .collect();
        syms.push(make_doc_symbol(&format!("navigation {}", nav.id), 3, src, nav.span, kids));
    }
    for j in &parsed.doc.journeys {
        syms.push(make_doc_symbol(&format!("journey {}", j.name), 12, src, j.span, Vec::new()));
    }
    syms
}

/// Deterministic 2-space canonical formatter for `.vux` / `.vuxdsl` source files.
pub fn format_vux_dsl(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut indent: usize = 0;
    for raw_line in src.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            continue;
        }
        let leading_closes = trimmed.chars().take_while(|&c| c == '}').count();
        indent = indent.saturating_sub(leading_closes);
        for _ in 0..indent {
            out.push_str("  ");
        }
        out.push_str(trimmed);
        out.push('\n');

        // Count braces outside string literals and line comments
        let mut in_str = false;
        let mut esc = false;
        let bytes = trimmed.as_bytes();
        let mut opens = 0usize;
        let mut closes = 0usize;
        let mut i = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            if in_str {
                if esc {
                    esc = false;
                } else if b == b'\\' {
                    esc = true;
                } else if b == b'"' {
                    in_str = false;
                }
            } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                break;
            } else if b == b'"' {
                in_str = true;
            } else if b == b'{' {
                opens += 1;
            } else if b == b'}' {
                closes += 1;
            }
            i += 1;
        }
        let trailing_closes = closes.saturating_sub(leading_closes);
        indent = indent.saturating_add(opens).saturating_sub(trailing_closes);
    }
    out
}

/// Encodes `vux_dsl::lex_dsl` highlight spans into LSP 3.17 delta-encoded semantic token arrays.
fn encode_semantic_tokens(src: &str) -> Vec<u32> {
    let lex = lex_dsl(src);
    let mut out = Vec::with_capacity(lex.highlights.len() * 5);
    let mut prev_line = 0u32;
    let mut prev_start = 0u32;

    for sp in &lex.highlights {
        let token_type = match sp.kind {
            HighlightKind::Keyword => 0,
            HighlightKind::Construct => 1,
            HighlightKind::Property => 2,
            HighlightKind::StringLit => 3,
            HighlightKind::NumberLit => 4,
            HighlightKind::ColorLit => 5,
            HighlightKind::TokenRef => 6,
            HighlightKind::Selector => 7,
            HighlightKind::Comment => 8,
            HighlightKind::Operator => 9,
            HighlightKind::EventName => 10,
            HighlightKind::Assertion => 11,
            HighlightKind::Plain => continue,
        };
        if sp.byte_end <= sp.byte_start || sp.byte_end > src.len() {
            continue;
        }
        let slice = &src[sp.byte_start..sp.byte_end];
        // LSP semantic tokens are single-line; skip multi-line spans cleanly
        if slice.contains('\n') {
            continue;
        }
        let (line, start_char) = byte_offset_to_lsp_utf16_pos(src, sp.byte_start);
        let len_utf16 = slice.encode_utf16().count() as u32;
        if len_utf16 == 0 {
            continue;
        }
        let delta_line = line.saturating_sub(prev_line);
        let delta_start = if delta_line == 0 {
            start_char.saturating_sub(prev_start)
        } else {
            start_char
        };
        out.push(delta_line);
        out.push(delta_start);
        out.push(len_utf16);
        out.push(token_type);
        out.push(0); // modifiers bitmask
        prev_line = line;
        prev_start = start_char;
    }
    out
}

#[cfg(test)]
mod adversarial_pass_lsp_tests {
    use super::*;
    use std::io::Cursor;

    fn frame(body: &str) -> String {
        format!("Content-Length: {}\r\n\r\n{}", body.len(), body)
    }

    #[test]
    fn v2_lsp_definition_references_symbols_formatting_semantic_tokens() {
        let src = "tokens app {\nprimary: #3b82f6\n}\nscreen Main {\nbutton #cta \"Go\" {\nfill: $primary\n}\n}\n";
        let open_body = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///app.vux","languageId":"vuxdsl","version":1,"text":{}}}}}}}"#,
            JsonVal::str_val(src).to_canonical_json().unwrap()
        );
        let reqs = format!(
            "{}{}{}{}{}{}{}{}{}",
            frame(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#),
            frame(&open_body),
            // Go-to-definition on `$primary` at line 5, col 8 -> jumps to line 1 (`primary: #3b82f6`)
            frame(r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///app.vux"},"position":{"line":5,"character":8}}}"#),
            // Find references on `primary` -> finds both declaration & `$primary` usage
            frame(r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/references","params":{"textDocument":{"uri":"file:///app.vux"},"position":{"line":5,"character":8}}}"#),
            // Document symbols -> `tokens app`, `screen Main`, `button #cta`
            frame(r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///app.vux"}}}"#),
            // Formatting -> indents unindented blocks with 2 spaces
            frame(r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///app.vux"}}}"#),
            // Semantic tokens -> non-empty 5-tuples
            frame(r#"{"jsonrpc":"2.0","id":6,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":"file:///app.vux"}}}"#),
            frame(r#"{"jsonrpc":"2.0","id":7,"method":"shutdown"}"#),
            frame(r#"{"jsonrpc":"2.0","method":"exit"}"#),
        );
        let mut reader = Cursor::new(reqs.into_bytes());
        let mut out = Vec::new();
        let rc = run_lsp_loop(&mut reader, &mut out).expect("lsp loop");
        assert_eq!(rc, 0);
        let text = String::from_utf8(out).expect("utf8");
        assert!(text.contains("\"definitionProvider\":true"));
        assert!(text.contains("\"referencesProvider\":true"));
        assert!(text.contains("\"documentSymbolProvider\":true"));
        assert!(text.contains("\"documentFormattingProvider\":true"));
        assert!(text.contains("\"semanticTokensProvider\""));
        assert!(text.contains("\"tokens app\"") && text.contains("\"screen Main\""));
        assert!(text.contains("  primary: #3b82f6"), "formatting must indent blocks: {text}");
        assert!(text.contains("\"data\":["), "semantic tokens must emit data array: {text}");
    }

    #[test]
    fn adv2_50_lsp_unknown_method_minus32601_and_parse_error_minus32700() {
        let reqs = format!(
            "{}{}{}{}",
            frame("{not valid json"),
            frame(r#"{"jsonrpc":"2.0","id":7,"method":"vectorux/nonexistent"}"#),
            frame(r#"{"jsonrpc":"2.0","id":8,"method":"shutdown"}"#),
            frame(r#"{"jsonrpc":"2.0","method":"exit"}"#),
        );
        let mut reader = Cursor::new(reqs.into_bytes());
        let mut out = Vec::new();
        let rc = run_lsp_loop(&mut reader, &mut out).expect("lsp loop");
        assert_eq!(rc, 0);
        let text = String::from_utf8(out).expect("utf8 lsp out");
        assert!(
            text.contains("-32700"),
            "invalid JSON must return JSON-RPC 2.0 -32700 Parse Error, got: {text}"
        );
        assert!(
            text.contains("-32601") && text.contains("\"error\""),
            "unknown method must return JSON-RPC 2.0 -32601 Method Not Found, got: {text}"
        );
    }

    #[test]
    fn adv2_50_lsp_malformed_or_missing_content_length_returns_err() {
        for bad in [
            "X-Other: 1\r\n\r\n{}",
            "Content-Length: -5\r\n\r\n",
            "Content-Length: abc\r\n\r\n",
        ] {
            let mut reader = Cursor::new(bad.as_bytes().to_vec());
            let res = read_lsp_message(&mut reader);
            assert!(
                res.is_err(),
                "malformed/missing Content-Length `{bad:?}` must return Err, got {res:?}"
            );
        }
    }
}
