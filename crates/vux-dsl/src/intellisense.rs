//! VSCode-Grade IntelliSense Engine: Fuzzy Autocomplete with Tabstops, Immediate Parameter
//! Documentation (`SignatureHelp`), Hover Info, and QuickFix Actions (`VUX-SPEC-08` FR-DSL-11..12).
//!
//! Zero external crates, `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`.
//! Powers BOTH:
//! 1. The 100% Pure-Vector Zero-HTML/CSS WebGL2 Live DSL IDE (`studio_ide.rs` in `wasm32`)
//! 2. The zero-dependency standard JSON-RPC 2.0 VSCode LSP server (`vux dsl lsp`)!

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use vux_render::{all_artifacts, all_atomics, all_templates, all_themes};

use crate::compiler::{CompiledDslBundle, compile_dsl};
use crate::diagnostics::push_json_escaped;
use crate::parser::parse_dsl;

/// LSP-aligned completion item categories (rendered as color-coded badges in Pure-Vector IDE).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CompletionKind {
    Keyword = 14,
    Construct = 7,
    Primitive = 22,
    Widget = 6,
    Property = 10,
    Value = 12,
    Token = 21,
    Event = 23,
    Snippet = 15,
    Component = 5,
    Viewport = 9,
    Assertion = 3,
}

impl CompletionKind {
    #[inline]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Keyword => "KW",
            Self::Construct => "CT",
            Self::Primitive => "3D",
            Self::Widget => "UI",
            Self::Property => "PR",
            Self::Value => "VL",
            Self::Token => "$T",
            Self::Event => "EV",
            Self::Snippet => "SN",
            Self::Component => "CP",
            Self::Viewport => "VP",
            Self::Assertion => "VM",
        }
    }

    #[inline]
    pub const fn lsp_kind(self) -> u8 {
        self as u8
    }
}

/// One VSCode-grade completion candidate with fuzzy match highlight positions & snippet tabstops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub kind: CompletionKind,
    pub detail: String,
    pub documentation: String,
    pub tip: String,
    /// Snippet-capable insertion text (`$1`, `${1:default}`, `$0`).
    pub insert_text: String,
    pub is_snippet: bool,
    pub score: i32,
    /// Character indices inside `label` that matched the user's fuzzy prefix (for bold/accent highlight!).
    pub match_indices: Vec<usize>,
}

impl CompletionItem {
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push_str("{\"label\":\"");
        push_json_escaped(&mut out, &self.label);
        out.push_str(&format!(
            "\",\"kind\":{},\"badge\":\"{}\",\"detail\":\"",
            self.kind.lsp_kind(),
            self.kind.badge()
        ));
        push_json_escaped(&mut out, &self.detail);
        out.push_str("\",\"documentation\":\"");
        push_json_escaped(&mut out, &self.documentation);
        out.push_str("\",\"tip\":\"");
        push_json_escaped(&mut out, &self.tip);
        out.push_str("\",\"insert_text\":\"");
        push_json_escaped(&mut out, &self.insert_text);
        out.push_str(&format!(
            "\",\"is_snippet\":{},\"score\":{},\"match_indices\":[",
            self.is_snippet, self.score
        ));
        for (i, idx) in self.match_indices.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&idx.to_string());
        }
        out.push_str("]}");
        out
    }
}

/// Parameter documentation entry inside `SignatureHelp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamDoc {
    pub name: String,
    pub type_sig: String,
    pub default_val: String,
    pub description: String,
}

/// Immediate parameter documentation popup (`textDocument/signatureHelp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureHelp {
    pub label: String,
    pub documentation: String,
    pub tip: String,
    pub active_parameter: usize,
    pub parameters: Vec<ParamDoc>,
}

impl SignatureHelp {
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push_str("{\"label\":\"");
        push_json_escaped(&mut out, &self.label);
        out.push_str("\",\"documentation\":\"");
        push_json_escaped(&mut out, &self.documentation);
        out.push_str("\",\"tip\":\"");
        push_json_escaped(&mut out, &self.tip);
        out.push_str(&format!(
            "\",\"active_parameter\":{},\"parameters\":[",
            self.active_parameter
        ));
        for (i, p) in self.parameters.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"name\":\"");
            push_json_escaped(&mut out, &p.name);
            out.push_str("\",\"type_sig\":\"");
            push_json_escaped(&mut out, &p.type_sig);
            out.push_str("\",\"default_val\":\"");
            push_json_escaped(&mut out, &p.default_val);
            out.push_str("\",\"description\":\"");
            push_json_escaped(&mut out, &p.description);
            out.push_str("\"}");
        }
        out.push_str("]}");
        out
    }
}

/// Hover documentation returned when hovering over any construct, property, token, or function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverDoc {
    pub title: String,
    pub signature: String,
    pub description: String,
    pub tip: String,
}

/// Complete autocomplete response containing the prefix replacement span & ranked candidates.
#[derive(Debug, Clone)]
pub struct CompletionResult {
    pub replace_start: usize,
    pub replace_end: usize,
    pub prefix: String,
    pub context_label: &'static str,
    pub items: Vec<CompletionItem>,
}

/// VSCode-style fuzzy subsequence scorer (`score_fuzzy`).
/// Awards bonuses for exact prefix, case matches, camelCase/snake_case word boundaries,
/// and contiguous character streaks; returns `(score, matched_char_indices)`.
pub fn score_fuzzy(query: &str, candidate: &str) -> Option<(i32, Vec<usize>)> {
    if query.is_empty() {
        return Some((100, Vec::new()));
    }
    let q_chars: Vec<char> = query.chars().collect();
    let c_chars: Vec<char> = candidate.chars().collect();
    if q_chars.len() > c_chars.len() {
        return None;
    }

    let mut qi = 0usize;
    let mut score = 0i32;
    let mut prev_match: Option<usize> = None;
    let mut indices = Vec::with_capacity(q_chars.len());

    for (ci, &ch) in c_chars.iter().enumerate() {
        if qi >= q_chars.len() {
            break;
        }
        let qch = q_chars[qi];
        if ch.eq_ignore_ascii_case(&qch) {
            indices.push(ci);
            score += 10;
            if ch == qch {
                score += 4;
            }
            if ci == 0 {
                score += 30;
            }
            if let Some(prev) = prev_match {
                if ci == prev + 1 {
                    score += 18;
                } else {
                    score -= ((ci - prev) as i32).min(12);
                }
            }
            // Word boundary bonus (`_`, `-`, `.`, or camelCase)
            if ci > 0 {
                let prev_ch = c_chars[ci - 1];
                if matches!(prev_ch, '_' | '-' | '.' | ' ')
                    || (prev_ch.is_ascii_lowercase() && ch.is_ascii_uppercase())
                {
                    score += 20;
                }
            }
            prev_match = Some(ci);
            qi += 1;
        }
    }

    if qi == q_chars.len() {
        if candidate.eq_ignore_ascii_case(query) {
            score += 80;
        } else if candidate
            .to_ascii_lowercase()
            .starts_with(&query.to_ascii_lowercase())
        {
            score += 45;
        }
        score -= (c_chars.len().saturating_sub(q_chars.len()) as i32).min(20);
        Some((score, indices))
    } else {
        None
    }
}

/// Expands a TextMate/VSCode snippet (`${1:default}`, `$1`, `$0`) into clean inserted text
/// plus ordered byte-range tabstops `Vec<(start_rel, end_rel)>`!
pub fn expand_snippet(snippet: &str) -> (String, Vec<(usize, usize)>) {
    let mut out = String::new();
    let mut stops: Vec<(u32, usize, usize)> = Vec::new();
    let bytes = snippet.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        if bytes[i] == b'$' && i + 1 < len {
            if bytes[i + 1] == b'{' {
                // `${n:placeholder}`
                let mut j = i + 2;
                let mut num = 0u32;
                while j < len && bytes[j].is_ascii_digit() {
                    num = num
                        .saturating_mul(10)
                        .saturating_add((bytes[j] - b'0') as u32);
                    j += 1;
                }
                if j < len && bytes[j] == b':' {
                    j += 1;
                    let ph_start = j;
                    while j < len && bytes[j] != b'}' {
                        j += 1;
                    }
                    let ph = &snippet[ph_start..j];
                    let rel_start = out.len();
                    out.push_str(ph);
                    let rel_end = out.len();
                    stops.push((num, rel_start, rel_end));
                    i = (j + 1).min(len);
                    continue;
                }
            } else if bytes[i + 1].is_ascii_digit() {
                let num = (bytes[i + 1] - b'0') as u32;
                let rel = out.len();
                stops.push((num, rel, rel));
                i += 2;
                continue;
            }
        }
        let ch = snippet[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    // Order tabstops: 1, 2, 3..., then 0 last (exact VSCode convention!)
    stops.sort_by_key(|&(n, s, _)| (if n == 0 { u32::MAX } else { n }, s));
    let ranges = stops.into_iter().map(|(_, s, e)| (s, e)).collect();
    (out, ranges)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CursorContext {
    TopLevel,
    TokenRef,
    EventName,
    NavTarget,
    PropValue(String),
    CatalogCall(String),
    JourneyBody,
    NavBody,
    ContextMenuBody,
    NodeBody,
}

#[inline]
fn clamp_utf8(source: &str, byte_idx: usize) -> usize {
    let mut c = byte_idx.min(source.len());
    while c > 0 && !source.is_char_boundary(c) {
        c -= 1;
    }
    c
}

fn find_word_span(source: &str, cursor: usize) -> (usize, usize, String) {
    let clamped = clamp_utf8(source, cursor);
    let mut start = clamped;
    while start > 0 {
        let prev = source[..start].chars().next_back().unwrap_or(' ');
        if prev.is_ascii_alphanumeric() || matches!(prev, '_' | '-' | '$' | '#' | '.') {
            start -= prev.len_utf8();
        } else {
            break;
        }
    }
    (start, clamped, String::from(&source[start..clamped]))
}

fn classify_cursor_context(source: &str, cursor: usize) -> CursorContext {
    let cur = clamp_utf8(source, cursor);
    let before = &source[..cur];
    let (word_start, _, prefix) = find_word_span(source, cur);
    if prefix.starts_with('$') {
        return CursorContext::TokenRef;
    }

    let before_word = before[..word_start].trim_end();

    // Check `atomic("...`, `artifact("...`, `template("...`
    for fn_name in ["atomic", "artifact", "template"] {
        if let Some(pos) = before.rfind(fn_name) {
            let tail = &before[pos + fn_name.len()..];
            if tail.starts_with('(') && !tail.contains(')') {
                return CursorContext::CatalogCall(String::from(fn_name));
            }
        }
    }

    // Check `-> ` navigation target
    if before_word.ends_with("->") {
        return CursorContext::NavTarget;
    }
    if let Some(pos) = before.rfind("navigate(") {
        let tail = &before[pos + 9..];
        if !tail.contains(')') {
            return CursorContext::NavTarget;
        }
    }

    // Check `on ` event name
    if before_word.ends_with(" on") || before_word == "on" || before_word.ends_with("\non") || before_word.ends_with("{on") {
        return CursorContext::EventName;
    }

    // Check `prop: ` value position
    if let Some(stripped) = before_word.strip_suffix(':') {
        let key_tail = stripped.trim_end();
        let key_start = key_tail
            .char_indices()
            .rev()
            .find(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .map(|(p, c)| p + c.len_utf8())
            .unwrap_or(0);
        let key = &key_tail[key_start..];
        if !key.is_empty() {
            return CursorContext::PropValue(String::from(key));
        }
    }

    // Compute exact open-brace block stack (ignoring strings, escapes, // and /* */ comments!)
    let mut block_stack: Vec<&str> = Vec::new();
    let mut in_str = false;
    let mut escaped = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut last_kw: &str = "node";
    let mut word_buf_start: Option<usize> = None;
    let mut iter = before.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
            }
            continue;
        }
        if in_block_comment {
            if ch == '*' && matches!(iter.peek(), Some(&(_, '/'))) {
                let _ = iter.next();
                in_block_comment = false;
            }
            continue;
        }
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '/' && matches!(iter.peek(), Some(&(_, '/'))) {
            let _ = iter.next();
            word_buf_start = None;
            in_line_comment = true;
            continue;
        }
        if ch == '/' && matches!(iter.peek(), Some(&(_, '*'))) {
            let _ = iter.next();
            word_buf_start = None;
            in_block_comment = true;
            continue;
        }
        if ch == '"' {
            in_str = true;
            escaped = false;
            word_buf_start = None;
            continue;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if word_buf_start.is_none() {
                word_buf_start = Some(idx);
            }
        } else {
            if let Some(ws) = word_buf_start.take() {
                let w = &before[ws..idx];
                if matches!(
                    w,
                    "screen"
                        | "component"
                        | "navigation"
                        | "viewport"
                        | "context"
                        | "context_menu"
                        | "journey"
                        | "test"
                        | "tokens"
                        | "theme"
                        | "panel"
                        | "row"
                        | "col"
                        | "hpanels"
                        | "grid"
                        | "button"
                        | "header"
                        | "on"
                ) {
                    last_kw = w;
                }
            }
            if ch == '{' {
                block_stack.push(last_kw);
                last_kw = "node";
            } else if ch == '}' {
                block_stack.pop();
                last_kw = "node";
            }
        }
    }
    let Some(&enclosing) = block_stack.last() else {
        return CursorContext::TopLevel;
    };
    match enclosing {
        "journey" | "test" => CursorContext::JourneyBody,
        "navigation" => CursorContext::NavBody,
        "context_menu" => CursorContext::ContextMenuBody,
        _ => CursorContext::NodeBody,
    }
}

/// Computes VSCode-grade fuzzy-ranked autocomplete items for `source` at UTF-8 `cursor_byte`.
pub fn complete_dsl(source: &str, cursor_byte: usize) -> CompletionResult {
    let clamped = clamp_utf8(source, cursor_byte);
    let (replace_start, replace_end, prefix) = find_word_span(source, clamped);
    let ctx = classify_cursor_context(source, clamped);
    let parsed = parse_dsl(source);

    let mut raw_candidates: Vec<(String, CompletionKind, String, String, String, String, bool)> =
        Vec::new();

    let ctx_label = match &ctx {
        CursorContext::TopLevel => {
            raw_candidates.extend(top_level_catalog());
            "Top-Level Declaration"
        }
        CursorContext::TokenRef => {
            for tb in &parsed.doc.tokens {
                for p in &tb.entries {
                    raw_candidates.push((
                        format!("${}", p.key),
                        CompletionKind::Token,
                        format!("token ({})", tb.name),
                        format!("Design token `{}` declared in `tokens {}`.", p.key, tb.name),
                        String::from("Tokens automatically adapt when switching Figma/DTCG modes (e.g., light/dark)."),
                        format!("${}", p.key),
                        false,
                    ));
                }
            }
            "Design Token Reference"
        }
        CursorContext::EventName => {
            for (ev, desc, tip) in EVENT_DOCS {
                raw_candidates.push((
                    String::from(*ev),
                    CompletionKind::Event,
                    String::from("event (non-blocking)"),
                    String::from(*desc),
                    String::from(*tip),
                    format!("{} {{\n    $1\n}}$0", ev),
                    true,
                ));
            }
            "Non-Blocking Event"
        }
        CursorContext::NavTarget => {
            for nav in &parsed.doc.navigations {
                for vp in &nav.viewports {
                    raw_candidates.push((
                        vp.id.clone(),
                        CompletionKind::Viewport,
                        format!("viewport ({})", nav.id),
                        format!("Navigate global ViewportPointer to viewport `{}`.", vp.id),
                        String::from("Transitions enrich all bus events with updated breadcrumbs & context menus."),
                        vp.id.clone(),
                        false,
                    ));
                }
            }
            raw_candidates.push((
                String::from("back()"),
                CompletionKind::Keyword,
                String::from("history navigation"),
                String::from("Navigate backward along the global viewport history stack."),
                String::from("Safe no-op at history index 0."),
                String::from("back()"),
                false,
            ));
            raw_candidates.push((
                String::from("forward()"),
                CompletionKind::Keyword,
                String::from("history navigation"),
                String::from("Navigate forward along the global viewport history stack."),
                String::from("Available after `back()`."),
                String::from("forward()"),
                false,
            ));
            "Navigation Viewport Target"
        }
        CursorContext::CatalogCall(kind) => {
            match kind.as_str() {
                "atomic" => {
                    for a in all_atomics() {
                        raw_candidates.push((
                            String::from(a.id),
                            CompletionKind::Widget,
                            format!("atomic [{}]", a.spec_id),
                            format!("{} ({}x{}, role={})", a.name, a.default_w, a.default_h, a.role),
                            format!("VectorUX 14-Spec atomic backed by analytical `{}`.", a.shape.as_str()),
                            String::from(a.id),
                            false,
                        ));
                    }
                }
                "artifact" => {
                    for a in all_artifacts() {
                        raw_candidates.push((
                            String::from(a.id),
                            CompletionKind::Construct,
                            format!("artifact [{}]", a.spec_id),
                            String::from(a.name),
                            String::from("Multi-node composed molecule/organism subgraph."),
                            String::from(a.id),
                            false,
                        ));
                    }
                }
                _ => {
                    for t in all_templates() {
                        raw_candidates.push((
                            String::from(t.id),
                            CompletionKind::Snippet,
                            format!("template [{}]", t.spec_id),
                            String::from(t.name),
                            String::from("Full ready-to-run 14-spec VectorUX screen template."),
                            String::from(t.id),
                            false,
                        ));
                    }
                }
            }
            "14-Spec Catalog ID"
        }
        CursorContext::PropValue(prop_name) => {
            raw_candidates.extend(property_value_candidates(prop_name, &parsed.doc));
            "Property Value"
        }
        CursorContext::JourneyBody => {
            for (verb, sig, desc, tip, snip) in VM_STEP_DOCS {
                raw_candidates.push((
                    String::from(*verb),
                    if verb.starts_with("assert_") {
                        CompletionKind::Assertion
                    } else {
                        CompletionKind::Keyword
                    },
                    String::from(*sig),
                    String::from(*desc),
                    String::from(*tip),
                    String::from(*snip),
                    true,
                ));
            }
            "Headless Equation VM Step"
        }
        CursorContext::NavBody => {
            raw_candidates.push((
                String::from("viewport"),
                CompletionKind::Viewport,
                String::from("viewport <id> title: \"...\" route: \"/...\" screen: <id>"),
                String::from("Declares a navigable global viewport configuration node."),
                String::from("Set `parent: <parent_vp>` to auto-generate clickable breadcrumbs!"),
                String::from("viewport ${1:detail} title: \"${2:Detail}\" parent: ${3:home} route: \"/${1:detail}\" screen: ${4:main} {\n    on \"back\" -> back()\n}$0"),
                true,
            ));
            raw_candidates.push((
                String::from("on"),
                CompletionKind::Event,
                String::from("on \"<trigger>\" -> <target> [guard: expr]"),
                String::from("Declares a navigation state transition."),
                String::from("Attach `guard: expr` to block invalid transitions deterministically."),
                String::from("on \"${1:open}\" -> ${2:detail}$0"),
                true,
            ));
            raw_candidates.push((
                String::from("any"),
                CompletionKind::Keyword,
                String::from("any on \"<trigger>\" -> <target>"),
                String::from("Global wildcard transition reachable from every viewport state."),
                String::from("Ideal for Help, Command Palette, or Home shortcuts."),
                String::from("any on \"${1:home}\" -> ${2:dashboard}$0"),
                true,
            ));
            "Navigation State Machine"
        }
        CursorContext::ContextMenuBody => {
            raw_candidates.push((
                String::from("item"),
                CompletionKind::Snippet,
                String::from("item \"Label\" [when: expr] action: emit(\"...\")"),
                String::from("Adds a contextual menu action at this scope level."),
                String::from("Use `when: nav.viewport == \"detail\"` to adapt menu items dynamically to navigation state."),
                String::from("item \"${1:Inspect Equations}\" shortcut: \"${2:Ctrl+I}\" action: emit(\"${3:inspect.open}\")$0"),
                true,
            ));
            "Scoped Context Menu"
        }
        CursorContext::NodeBody => {
            // Suggest all constructs, user-defined components, AND properties!
            raw_candidates.extend(construct_catalog());
            for comp in &parsed.doc.components {
                raw_candidates.push((
                    comp.name.clone(),
                    CompletionKind::Component,
                    format!("component ({} params)", comp.params.len()),
                    format!("User-defined Master Component `{}`.", comp.name),
                    String::from("Pass parameters inline and customize via declared `variant`s."),
                    format!("{} #${{1:inst}} {{\n    $0\n}}", comp.name),
                    true,
                ));
            }
            raw_candidates.extend(property_catalog());
            "Construct & Property"
        }
    };

    // Fuzzy-score and rank all candidates deterministically
    let clean_query = prefix.trim_start_matches('$');
    let mut items: Vec<CompletionItem> = Vec::new();
    for (label, kind, detail, documentation, tip, insert_text, is_snippet) in raw_candidates {
        let match_target = if matches!(ctx, CursorContext::TokenRef) {
            label.trim_start_matches('$')
        } else {
            label.as_str()
        };
        if let Some((score, mut indices)) = score_fuzzy(clean_query, match_target) {
            if matches!(ctx, CursorContext::TokenRef) && label.starts_with('$') {
                for idx in &mut indices {
                    *idx += 1;
                }
            }
            items.push(CompletionItem {
                label,
                kind,
                detail,
                documentation,
                tip,
                insert_text,
                is_snippet,
                score,
                match_indices: indices,
            });
        }
    }

    items.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    items.truncate(24);

    CompletionResult {
        replace_start,
        replace_end,
        prefix,
        context_label: ctx_label,
        items,
    }
}

/// Immediate parameter documentation (`SignatureHelp`) for function calls AND property assignments!
pub fn signature_help(source: &str, cursor_byte: usize) -> Option<SignatureHelp> {
    let clamped = clamp_utf8(source, cursor_byte);
    let before = &source[..clamped];

    // 1. Check if cursor is inside a function call `fn_name(arg0, arg1, ...`
    let mut depth = 0i32;
    let mut active_param = 0usize;
    let mut open_paren_pos = None;
    for (idx, ch) in before.char_indices().rev() {
        match ch {
            ')' => depth += 1,
            '(' => {
                if depth == 0 {
                    open_paren_pos = Some(idx);
                    break;
                } else {
                    depth -= 1;
                }
            }
            ',' if depth == 0 => active_param += 1,
            _ => {}
        }
    }
    if let Some(pos) = open_paren_pos {
        let head = before[..pos].trim_end();
        let name_start = head
            .char_indices()
            .rev()
            .find(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_'))
            .map(|(p, c)| p + c.len_utf8())
            .unwrap_or(0);
        let fn_name = &head[name_start..];
        if let Some(sig) = lookup_function_signature(fn_name, active_param) {
            return Some(sig);
        }
    }

    // 2. Otherwise check if cursor is right after `property_name: ...` on the current line!
    let line_start = before.rfind('\n').map(|p| p + 1).unwrap_or(0);
    let cur_line = &before[line_start..];
    if let Some(colon_pos) = cur_line.rfind(':') {
        let key_part = cur_line[..colon_pos].trim_end();
        let key_start = key_part
            .char_indices()
            .rev()
            .find(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .map(|(p, c)| p + c.len_utf8())
            .unwrap_or(0);
        let prop = &key_part[key_start..];
        if let Some(sig) = lookup_property_signature(prop) {
            return Some(sig);
        }
    }

    None
}

/// Hover documentation lookup for any identifier/property/construct under cursor.
pub fn hover_at(source: &str, cursor_byte: usize) -> Option<HoverDoc> {
    let clamped = clamp_utf8(source, cursor_byte);
    // Expand word both left and right
    let mut start = clamped;
    while start > 0 {
        let ch = source[..start].chars().next_back().unwrap_or(' ');
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '$' {
            start -= ch.len_utf8();
        } else {
            break;
        }
    }
    let mut end = clamped;
    while end < source.len() {
        let ch = source[end..].chars().next().unwrap_or(' ');
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            end += ch.len_utf8();
        } else {
            break;
        }
    }
    let word = &source[start..end];
    if word.is_empty() {
        return None;
    }

    if let Some(tok_name) = word.strip_prefix('$') {
        let compiled: CompiledDslBundle = compile_dsl(source);
        if let Some(val) = compiled.tokens.get(tok_name) {
            return Some(HoverDoc {
                title: format!("Token `${}`", tok_name),
                signature: format!("${} = {}", tok_name, val.to_display_string()),
                description: String::from("W3C DTCG / Figma design token resolved at compile time."),
                tip: String::from("Override per theme mode inside `tokens { mode dark { ... } }`."),
            });
        }
    }

    if let Some(sig) = lookup_function_signature(word, 0) {
        return Some(HoverDoc {
            title: String::from(word),
            signature: sig.label,
            description: sig.documentation,
            tip: sig.tip,
        });
    }
    if let Some(sig) = lookup_property_signature(word) {
        return Some(HoverDoc {
            title: format!("Property `{}`", word),
            signature: sig.label,
            description: sig.documentation,
            tip: sig.tip,
        });
    }
    for (label, _, detail, doc, tip, _, _) in construct_catalog().into_iter().chain(top_level_catalog()) {
        if label == word {
            return Some(HoverDoc {
                title: label,
                signature: detail,
                description: doc,
                tip,
            });
        }
    }
    None
}

// ============================================================================
// Normative IntelliSense Knowledge Catalogs
// ============================================================================

type RawCand = (String, CompletionKind, String, String, String, String, bool);

fn top_level_catalog() -> Vec<RawCand> {
    vec![
        (
            String::from("screen"),
            CompletionKind::Keyword,
            String::from("screen <id> title: \"...\" viewport: 1280x720 { ... }"),
            String::from("Declares a VectorUX screen compiling directly into a validated analytical `VuxScreenGraph`."),
            String::from("Set `target: physical_oled` or `app_ui` to audit cross-hardware compliance automatically."),
            String::from("screen ${1:main} title: \"${2:Main Screen}\" viewport: 1280x720 target: app_ui {\n    panel #root w: 640 h: 420 {\n        $0\n    }\n}"),
            true,
        ),
        (
            String::from("tokens"),
            CompletionKind::Keyword,
            String::from("tokens <name> { primary: oklch(...); mode dark { ... } }"),
            String::from("W3C DTCG + Figma Variable Collection supporting multi-mode design tokens (`$token`)."),
            String::from("Prefer perceptual `oklch(L, C, H, A)` tokens so contrast ratios remain predictable."),
            String::from("tokens ${1:design} {\n    primary: oklch(0.62, 0.19, 250, 1.0)\n    surface: oklch(0.20, 0.02, 255, 1.0)\n    text: oklch(0.96, 0.01, 255, 1.0)\n    mode dark {\n        surface: oklch(0.14, 0.02, 255, 1.0)\n    }\n}$0"),
            true,
        ),
        (
            String::from("theme"),
            CompletionKind::Keyword,
            String::from("theme <name> [extends \"builtin\"] { bg: ...; primary: ... }"),
            String::from("Defines an OKLCH palette optionally extending any of the 18 built-in verified VectorUX themes."),
            String::from("Built-ins include `web-daylight`, `lcars-enterprise`, `fluent-dark`, `ios-glass`, `flipper-orange`."),
            String::from("theme ${1:custom} extends \"web-daylight\" {\n    primary: oklch(0.62, 0.18, 250, 1.0)\n}$0"),
            true,
        ),
        (
            String::from("component"),
            CompletionKind::Component,
            String::from("component <Name>(label: Text = \"OK\") { ... variant ... }"),
            String::from("Figma-like reusable Master Component with typed parameters, `variant` overrides, and `slot`."),
            String::from("Components expand deterministically as a cycle-guarded DAG (`MAX_COMPONENT_DEPTH = 16`)."),
            String::from("component ${1:ActionCard}(title: Text = \"Card\", tone: Text = \"primary\") {\n    panel w: 280 h: 120 radius: 10 {\n        text $title\n        slot\n    }\n}$0"),
            true,
        ),
        (
            String::from("navigation"),
            CompletionKind::Viewport,
            String::from("navigation <id> initial: <vp> { viewport ... }"),
            String::from("Global configurable Viewport Navigation FSM tracking viewport pointer, breadcrumbs & enriched events."),
            String::from("Specify `parent: <vp>` on child viewports for automatic clickable breadcrumb trails!"),
            String::from("navigation ${1:app_nav} initial: ${2:dashboard} {\n    viewport ${2:dashboard} title: \"Dashboard\" route: \"/dashboard\" screen: ${3:main} {\n        on \"open_detail\" -> ${4:detail}\n    }\n    viewport ${4:detail} title: \"Detail\" parent: ${2:dashboard} route: \"/dashboard/:id\" screen: ${3:main} {\n        on \"back\" -> back()\n    }\n}$0"),
            true,
        ),
        (
            String::from("context"),
            CompletionKind::Keyword,
            String::from("context <runtime|application|viewport|group|element> { ... }"),
            String::from("Attaches scoped data (`provide`), event handlers, and contextual menus to any of the 5 runtime scopes."),
            String::from("Right-click menus merge `Element -> Group -> Viewport -> Application -> Runtime` automatically."),
            String::from("context ${1:application} {\n    provide role_tier: \"admin\"\n    context_menu {\n        item \"${2:Toggle Wireframe}\" shortcut: \"F2\" action: emit(\"runtime.wireframe\")\n    }\n}$0"),
            true,
        ),
        (
            String::from("journey"),
            CompletionKind::Assertion,
            String::from("journey \"<name>\" { click(...); assert_no_overlap(...); }"),
            String::from("Declarative customer journey executed headlessly in the zero-browser Equation Testing VM."),
            String::from("Run via `vux dsl test file.vuxdsl --junit report.xml` in CI/CD with zero browser overhead."),
            String::from("journey \"${1:Core User Flow}\" {\n    assert_exists(\"#${2:cta}\")\n    assert_wcag_contrast(\"#${2:cta}\", 4.5)\n    click(\"#${2:cta}\")\n    assert_zero_blocking_stalls()\n}$0"),
            true,
        ),
        (
            String::from("test"),
            CompletionKind::Assertion,
            String::from("test \"<name>\" { assert_... }"),
            String::from("Declarative UI unit test executed headlessly against VectorUX analytical equations."),
            String::from("Assert exact SDF inclusion, zero overlap, INV-CONTAIN, WCAG contrast, and breadcrumbs."),
            String::from("test \"${1:Layout Invariants}\" {\n    assert_siblings_no_overlap(\"#${2:root}\")\n    assert_not_occluded(\"#${3:cta}\")\n}$0"),
            true,
        ),
    ]
}

fn construct_catalog() -> Vec<RawCand> {
    vec![
        (String::from("panel"), CompletionKind::Construct, String::from("Container (ExtrudedRoundedRect)"), String::from("3D analytical rounded surface container."), String::from("Use `pad` and `gap` to control inner Auto Layout flow."), String::from("panel #${1:panel_1} w: ${2:400} h: ${3:220} radius: 10 {\n    $0\n}"), true),
        (String::from("row"), CompletionKind::Construct, String::from("Figma Auto Layout Horizontal (`StackRow`)"), String::from("Lays out children left-to-right with deterministic `gap`."), String::from("Verify spacing with `assert_siblings_no_overlap` in headless tests."), String::from("row #${1:row_1} gap: ${2:12} {\n    $0\n}"), true),
        (String::from("col"), CompletionKind::Construct, String::from("Figma Auto Layout Vertical (`StackCol`)"), String::from("Lays out children top-to-bottom with deterministic `gap`."), String::from("Combine `row` and `col` to build any responsive screen cleanly."), String::from("col #${1:col_1} gap: ${2:10} {\n    $0\n}"), true),
        (String::from("hpanels"), CompletionKind::Construct, String::from("NRE Non-Overlapping Horizontal Panels"), String::from("Equal/proportional horizontal split with proven zero-overlap guarantee."), String::from("Guaranteed disjoint siblings under `VUX-SPEC-06`."), String::from("hpanels #${1:split} gap: 12 {\n    panel #left { $1 }\n    panel #right { $0 }\n}"), true),
        (String::from("grid"), CompletionKind::Construct, String::from("2D Multi-Column Grid"), String::from("Places children across `columns` equal-width tracks with `gap`."), String::from("Set `columns: 3` for card grids."), String::from("grid #${1:grid_1} columns: ${2:3} gap: 12 {\n    $0\n}"), true),
        (String::from("button"), CompletionKind::Widget, String::from("Interactive Analytical Button (ARIA `button`)"), String::from("Focusable SDF rounded-slab button with built-in WCAG contrast verification."), String::from("Attach `on click { ... }` and `spring: snappy` for crisp non-blocking response."), String::from("button #${1:btn} \"${2:Submit}\" w: 140 h: 38 radius: 8 {\n    on click {\n        emit(\"${3:action.submit}\")\n    }\n}$0"), true),
        (String::from("input"), CompletionKind::Widget, String::from("Interactive Analytical Input (ARIA `textbox`)"), String::from("Pure-vector form input with zero OS native widgets (`DIR-01`)."), String::from("Use `placeholder: \"...\"` and `on change { ... }`."), String::from("input #${1:field} placeholder: \"${2:Enter value}\" w: 220 h: 36$0"), true),
        (String::from("slider"), CompletionKind::Widget, String::from("Analytical Capsule Slider (ARIA `slider`)"), String::from("Parametric capsule slider with `min`, `max`, `value`."), String::from("Zero bitmap thumbs; renders cleanly across all 7 display classes."), String::from("slider #${1:sl} min: 0 max: 100 value: ${2:50} w: 200 h: 22$0"), true),
        (String::from("switch"), CompletionKind::Widget, String::from("Analytical Toggle Switch (ARIA `switch`)"), String::from("Capsule switch toggling boolean state cleanly."), String::from("Bind `on click { set($enabled, !$enabled) }`."), String::from("switch #${1:sw} \"${2:Live Sync}\" checked: true$0"), true),
        (String::from("text"), CompletionKind::Widget, String::from("Analytical Vector Text (`vux-font`)"), String::from("Renders closed quadratic Bézier glyphs (`0` OS fonts, `0` raster text)."), String::from("Checked against Theorem 3.2 `5x7` Nyquist floor."), String::from("text #${1:lbl} \"${2:Hello VectorUX}\" font_size: ${3:16}$0"), true),
        (String::from("salt"), CompletionKind::Snippet, String::from("PlantUML Salt Wireframe Shorthand"), String::from("Concise text wireframe (`[Btn] | \"Input\" ; (X) Radio`) lowered to real VectorUX equations."), String::from("Ideal for rapid prototyping that immediately becomes production analytical UI."), String::from("salt #${1:wire} {\n    \"${2:Search...}\" | [${3:Go}]\n    [X] ${4:Remember} | [${5:Cancel}]\n}$0"), true),
        (String::from("sphere"), CompletionKind::Primitive, String::from("Exact 3D Analytical Sphere SDF"), String::from("Exact `f(p) = ||p-c|| - r` 3D sphere primitive."), String::from("Query exact distance in headless tests via `assert_sdf_distance`."), String::from("sphere #${1:orb} w: 72 h: 72 fill: oklch(0.72, 0.17, 220, 1.0)$0"), true),
        (String::from("torus"), CompletionKind::Primitive, String::from("Exact 3D Analytical Torus / Gauge SDF"), String::from("Exact 3D torus SDF parameterized by `major_r` and `minor_r`."), String::from("Great for radial gauges and OKLCH color rings."), String::from("torus #${1:ring} major_r: 32 minor_r: 8 fill: oklch(0.74, 0.16, 150, 1.0)$0"), true),
        (String::from("path"), CompletionKind::Primitive, String::from("Analytical SVG 2.0 `ClosedContour2D`"), String::from("Extruded 2D closed vector path parsed from `d: \"M ... L ... Q ... C ... Z\"`."), String::from("Renders resolution-independently from 0.25x to 1000x zoom."), String::from("path #${1:shape} d: \"M 0 24 L 24 0 L 48 24 Z\" fill: oklch(0.72, 0.18, 60, 1.0)$0"), true),
        (String::from("bezier"), CompletionKind::Primitive, String::from("Analytical 3D Quadratic/Cubic Bézier"), String::from("Exact De Casteljau parametric 3D Bézier curve."), String::from("Provide `p0`, `p1`, `p2` (and optional `p3`) as `vec3(x,y,z)`."), String::from("bezier #${1:curve} w: 180 h: 64 stroke: oklch(0.78, 0.16, 200, 1.0)$0"), true),
        (String::from("atomic"), CompletionKind::Widget, String::from("14-Spec Catalog Atomic Instancer"), String::from("Instantiates any of the 64 built-in cross-platform VectorUX Atomics."), String::from("Trigger autocomplete inside `atomic(\"...\")` to browse all 64 atomics."), String::from("atomic(\"${1:web-btn-primary}\")$0"), true),
        (String::from("artifact"), CompletionKind::Construct, String::from("14-Spec Catalog Artifact Instancer"), String::from("Instantiates any of the 48 composed multi-node Molecules/Organisms."), String::from("Trigger autocomplete inside `artifact(\"...\")` to browse all 48 artifacts."), String::from("artifact(\"${1:web-navbar}\")$0"), true),
        (String::from("splat_view"), CompletionKind::Construct, String::from("3D/2D Gaussian Splatting Viewport (`SplatViewport`)"), String::from("Renders 3D EWA/2DGS `.vuxs`/`.ply`/`.spz`/`.glb` splat clouds or 2D `.vuxb` splats with optional vector overlay children."), String::from("Set `a11y_summary`, `mode`, `max_splats`, and `peak_luma_upper_bound` for GenUI WCAG gate compliance."), String::from("splat_view #${1:splat_vp} source: vuxs(\"${2:scene.vuxs}\", lod: ${3:50000}) mode: \"splat_3d\" a11y_summary: \"${4:3D Gaussian splat telemetry}\" w: ${5:480} h: ${6:320} {\n    $0\n}"), true),
        (String::from("data_splat"), CompletionKind::Construct, String::from("Data-Driven Gaussian Splat Viewport (`SplatViewport`)"), String::from("Binds scientific or telemetry data fields via `stiefel_pca(...)` / `oklch_cylinder(...)` into a Gaussian splat viewport."), String::from("Supports slice planes, iso-contours, wireframe overlays, and accessible cluster trees."), String::from("data_splat #${1:data_vp} source: stiefel_pca(k: ${2:3}, basis: \"vuxb\") mode: \"splat_3d\" projection: \"perspective\" a11y_summary: \"${3:Multivariate splat field}\" w: ${4:480} h: ${5:320} {\n    $0\n}"), true),
        (String::from("on"), CompletionKind::Event, String::from("on <event> [when: guard] { actions }"), String::from("Attaches a non-blocking event handler at this node's scope."), String::from("Events propagate Capture -> AtTarget -> Bubble across all 5 runtime scopes."), String::from("on ${1:click} {\n    emit(\"${2:event.name}\")\n}$0"), true),
        (String::from("context_menu"), CompletionKind::Keyword, String::from("context_menu { item \"...\" action: ... }"), String::from("Declares scope-aware right-click contextual menu items on this construct."), String::from("Automatically merges with parent Group, Viewport, Application, and Runtime menus."), String::from("context_menu {\n    item \"${1:Inspect}\" action: emit(\"${2:inspect}\")\n}$0"), true),
        (String::from("provide"), CompletionKind::Keyword, String::from("provide <key>: <value>"), String::from("Exposes a contextual variable to this scope and all descendant scopes."), String::from("Shadowable by inner scopes; queryable in guards and `assert_scope_value`."), String::from("provide ${1:editable}: ${2:true}$0"), true),
    ]
}

fn property_catalog() -> Vec<RawCand> {
    PROPERTY_DOCS
        .iter()
        .map(|(k, ty, desc, tip, def)| {
            (
                String::from(*k),
                CompletionKind::Property,
                String::from(*ty),
                String::from(*desc),
                String::from(*tip),
                format!("{}: ${{1:{}}}$0", k, def),
                true,
            )
        })
        .collect()
}

fn property_value_candidates(prop: &str, doc: &crate::ast::DslDocument) -> Vec<RawCand> {
    let mut out = Vec::new();
    match prop {
        "fill" | "stroke" | "color" | "text_color" | "bg" | "background" => {
            out.push((String::from("oklch(0.64, 0.18, 250, 1.0)"), CompletionKind::Value, String::from("OKLCH perceptual color"), String::from("Perceptually uniform OKLCH color (L in 0..1, C in 0..0.4, H deg/rad, A in 0..1)."), String::from("L >= 0.90 on dark surfaces guarantees WCAG AAA contrast."), String::from("oklch(${1:0.64}, ${2:0.18}, ${3:250}, 1.0)$0"), true));
            out.push((String::from("#38bdf8"), CompletionKind::Value, String::from("Hex sRGB -> OKLCH"), String::from("Exact hex sRGB literal converted to Ottosson OKLCH."), String::from("Supports #rgb, #rrggbb, #rrggbbaa."), String::from("#38bdf8"), false));
            for tb in &doc.tokens {
                for p in &tb.entries {
                    out.push((format!("${}", p.key), CompletionKind::Token, format!("token ({})", tb.name), format!("Declared design token `${}`.", p.key), String::from("Adapts automatically to active token mode."), format!("${}", p.key), false));
                }
            }
        }
        "spring" => {
            for (s, d) in [
                ("snappy", "omega0=28, zeta=0.85 — crisp UI response"),
                ("gentle", "omega0=12, zeta=0.90 — calm card settle"),
                ("bouncy", "omega0=22, zeta=0.42 — playful overshoot"),
                ("critical", "omega0=18, zeta=1.00 — zero-overshoot critical damping"),
            ] {
                out.push((String::from(s), CompletionKind::Value, String::from("SpringPreset"), String::from(d), String::from("Solved analytically by 3-branch closed-form Spring ODE."), String::from(s), false));
            }
        }
        "target" => {
            for (t, d) in [
                ("app_ui", "2D/Ortho Application UI (WebGL2/SVG/ARIA)"),
                ("gaming_hud", "3D Zero-Z-Buffer Diegetic Gaming HUD"),
                ("cinematic", "Temporal Keyframe & Shader Motion Graphics"),
                ("physical_oled", "Class 1A 128x64 1-bit OLED / Flipper Zero (Q16.16)"),
                ("physical_braille", "Class 0 80x24 Unicode Braille TTY (<= 8 KiB)"),
                ("physical_plotter", "Class 2 HPGL-2 Pen Plotter (FTB hidden-line clip)"),
            ] {
                out.push((String::from(t), CompletionKind::Value, String::from("RuntimeTarget"), String::from(d), String::from("All 6 targets project statelessly from one Equation-SoR."), String::from(t), false));
            }
        }
        "theme" => {
            for td in &doc.themes {
                out.push((td.name.clone(), CompletionKind::Value, String::from("custom theme"), format!("User-declared theme `{}`.", td.name), String::from("Applies OKLCH surface/primary/text defaults."), td.name.clone(), false));
            }
            for bt in all_themes() {
                out.push((String::from(bt.id), CompletionKind::Value, format!("builtin theme [{}]", bt.spec_id), String::from(bt.name), format!("Verified WCAG min contrast {:.2}:1.", bt.min_wcag_ratio()), String::from(bt.id), false));
            }
        }
        "layout" => {
            for (l, d) in [
                ("fixed", "Explicit (x, y, w, h) analytical coordinates"),
                ("row", "Figma Horizontal Auto Layout (`StackRow`)"),
                ("col", "Figma Vertical Auto Layout (`StackCol`)"),
                ("hug", "Shrink-wrap children + padding"),
                ("fill", "Expand to parent content area minus margin"),
            ] {
                out.push((String::from(l), CompletionKind::Value, String::from("LayoutRule"), String::from(d), String::from("Solved deterministically without DOM reflow jitter."), String::from(l), false));
            }
        }
        "anchor" => {
            for a in ["top_left", "top_center", "top_right", "center", "bottom_left", "bottom_right"] {
                out.push((String::from(a), CompletionKind::Value, String::from("Canva Anchor"), format!("Pins element relative to viewport `{}`.", a), String::from("Combine with `snap: 8` for crisp grid alignment."), String::from(a), false));
            }
        }
        "field" => {
            for f in ["cursor", "vortex", "gravity"] {
                out.push((String::from(f), CompletionKind::Value, String::from("VectorFieldSpec"), format!("RK4 analytical `{}` 3D vector field.", f), String::from("Stagnation-guarded 4th-order Runge-Kutta integration."), String::from(f), false));
            }
        }
        "screen" => {
            for sc in &doc.screens {
                out.push((sc.id.clone(), CompletionKind::Construct, String::from("declared screen"), format!("Compiled screen `{}`.", sc.id), String::from("Bound to viewport pointer upon navigation."), sc.id.clone(), false));
            }
        }
        "parent" => {
            for nav in &doc.navigations {
                for vp in &nav.viewports {
                    out.push((vp.id.clone(), CompletionKind::Viewport, String::from("parent viewport"), format!("Parent viewport `{}` (builds breadcrumb trail).", vp.id), String::from("Ancestors form ordered clickable breadcrumbs automatically."), vp.id.clone(), false));
                }
            }
        }
        "visible" | "enabled" | "disabled" | "focusable" | "opaque" | "checked" | "selected" | "wireframe" | "orthographic" => {
            out.push((String::from("true"), CompletionKind::Value, String::from("bool"), String::from("Boolean true."), String::from("Also accepts pure-data expressions like `$editable`."), String::from("true"), false));
            out.push((String::from("false"), CompletionKind::Value, String::from("bool"), String::from("Boolean false."), String::from("Also accepts pure-data expressions."), String::from("false"), false));
        }
        "mode" => {
            for (m, d) in [
                ("splat_3d", "Anisotropic 3D Ellipsoidal EWA Gaussian splatting"),
                ("splat_2d", "2DGS oriented planar Gaussian surfel disks (`vux-math::PlanarDisk2D`)"),
                ("splat_point", "3D point-sampled Gaussian centroid cloud"),
                ("wireframe", "Analytical iso-ellipsoid wireframe contour lines"),
                ("hybrid", "Composite EWA Gaussian splats + wireframe contour overlay"),
            ] {
                out.push((String::from(m), CompletionKind::Value, String::from("SplatRenderMode"), String::from(d), String::from("Zero Z-buffer exact front-to-back / BSP order."), format!("\"{}\"", m), false));
            }
        }
        "projection" => {
            for (p, d) in [
                ("perspective", "Perspective pinhole projection via `camera_fov`, `camera_near`, `camera_far`"),
                ("orthographic", "Orthographic CAD / data projection with zero foreshortening"),
            ] {
                out.push((String::from(p), CompletionKind::Value, String::from("SplatProjection"), String::from(d), String::from("Pairs with `camera_eye`, `camera_target`, and `camera_up`."), format!("\"{}\"", p), false));
            }
        }
        "color_map" => {
            for cm in ["oklch_cylinder", "viridis_oklch", "turbo_oklch", "thermal", "spectral"] {
                out.push((String::from(cm), CompletionKind::Value, String::from("ColorMap"), String::from("Perceptually uniform OKLCH data color ramp."), String::from("Preserves WCAG luminance monotonicity."), format!("\"{}\"", cm), false));
            }
        }
        _ => {}
    }
    out
}

const PROPERTY_DOCS: &[(&str, &str, &str, &str, &str)] = &[
    ("x", "f64 (px)", "Horizontal top-left origin in viewport coordinates.", "Omit inside `row`/`col`/`grid` to let Auto Layout position automatically.", "24"),
    ("y", "f64 (px)", "Vertical top-left origin in viewport coordinates.", "Omit inside `row`/`col`/`grid` to let Auto Layout position automatically.", "24"),
    ("z", "f64 (depth)", "Analytical 3D Z depth layer resolved by Tier 2 BSP (`0 B` Z-buffer).", "Higher Z appears in front; verified by `assert_not_occluded`.", "2.0"),
    ("w", "f64 (px)", "Analytical element width (`>= 1.0`).", "Touch targets should be >= 44px on iOS/Android.", "160"),
    ("h", "f64 (px)", "Analytical element height (`>= 1.0`).", "Touch targets should be >= 36px desktop / >= 44px touch.", "40"),
    ("depth", "f64 (3D thickness)", "3D extrusion thickness for `ExtrudedRoundedRect` / `RoundedBox`.", "Keep subtle (1..6) for UI slabs or larger for 3D spatial HUDs.", "2.5"),
    ("radius", "f64 (px)", "Corner radius (`0 <= radius <= min(w, h) / 2`).", "Compiler flags oversized radii with an auto-clamp QuickFix.", "8"),
    ("fill", "Color | $token", "Surface fill paint (`oklch(L,C,H,A)`, `#hex`, or `$token`).", "Compiler audits text/fill contrast against WCAG 2.1 AA >= 4.5:1.", "oklch(0.62, 0.18, 250, 1.0)"),
    ("stroke", "Color | $token", "Analytical outline stroke paint.", "Pair with `stroke_width: 1.5` for crisp wireframe edges.", "oklch(0.45, 0.04, 250, 1.0)"),
    ("stroke_width", "f64 (px)", "Analytical stroke thickness.", "0 hides border cleanly.", "1.5"),
    ("text", "String", "Analytical `vux-font` text payload (`0` OS fonts).", "Audited against Theorem 3.2 `5x7` Nyquist floor.", "\"Label\""),
    ("text_color", "Color | $token", "Text glyph fill color in OKLCH.", "Leave unset to auto-pick high-contrast ink against `fill`.", "oklch(0.97, 0.01, 250, 1.0)"),
    ("font_size", "f64 (px)", "Analytical vector glyph em-size (`4..256`).", "Keep >= 10px for crisp `FullAsciiLegible` Nyquist status.", "14"),
    ("gap", "f64 (px)", "Spacing between Auto Layout children in `row`/`col`/`grid`/`hpanels`.", "Directly verified by `assert_siblings_no_overlap`.", "12"),
    ("pad", "f64 (px)", "Inner container padding between border and children.", "Ensures `INV-CONTAIN` margin inside cards and panels.", "12"),
    ("layout", "fixed | row | col | hug | fill", "Spatial layout equation solver mode.", "Switch between Figma Auto Layout and explicit analytical coordinates.", "row"),
    ("anchor", "center | top_right | bottom_left | ...", "Canva-style relative viewport pinning.", "Combine with `snap: 8` for pixel-grid alignment.", "center"),
    ("snap", "f64 (grid px)", "Canva-style deterministic grid snapping quantum.", "Rounds `(x, y)` with IEEE-754 ties-to-even.", "8"),
    ("spring", "snappy | gentle | bouncy | critical", "Closed-form 3-branch damped spring ODE binding.", "Settle deterministically in headless tests with `settle(2.0)`.", "snappy"),
    ("field", "cursor | vortex | gravity", "Analytical 3D vector field evaluated via guarded RK4.", "Adds fluid cursor/particle interaction physics.", "cursor"),
    ("role", "String (WAI-ARIA 1.2)", "Explicit ARIA semantic role exported in `vux-aria/1.0`.", "Auto-inferred for `button`, `input`, `nav`, `dialog`, `switch`.", "\"button\""),
    ("aria_label", "String", "Accessible name for screen readers and Braille TTY.", "Required for icon-only controls.", "\"Action\""),
    ("visible", "bool", "Controls rendering, hit-testing, and `:visible` selector match.", "Can be mutated live via `world.select(...).hide()`.", "true"),
    ("opacity", "f64 (0..1)", "Surface alpha channel (`< 1.0` enables BSP order-independent transparency).", "Zero Z-buffer transparency handled automatically by Tier 2 BSP.", "1.0"),
    ("source", "Uri | Constructor", "Splat asset URI or canonical constructor (`vuxs(...)`, `vuxb(...)`, `ply(...)`, `spz(...)`, `glb(...)`, `stiefel_pca(...)`).", "Preserves all positional and named codec/LOD parameters deterministically.", "vuxs(\"scene.vuxs\", lod: 50000)"),
    ("projection", "perspective | orthographic", "Camera projection mode for `splat_view` / `data_splat`.", "Select `orthographic` for 2D/CAD isometric views.", "\"perspective\""),
    ("mode", "splat_3d | splat_2d | wireframe | hybrid", "Gaussian splat rendering mode (`SplatRenderMode`).", "Combine `hybrid` with `wireframe_budget` for analytical CAD overlays.", "\"splat_3d\""),
    ("color_map", "String | oklch_cylinder(...)", "Perceptual OKLCH color map for `data_splat` telemetry fields.", "Use `oklch_cylinder(...)` for hue-continuous manifold coloring.", "\"oklch_cylinder\""),
    ("contours", "List<f64> | f64", "Iso-contour levels rendered over `data_splat` / `splat_view` fields.", "Evaluated deterministically in Tier 0.", "[0.25, 0.5, 0.75]"),
    ("wireframe", "bool", "Enables analytical iso-ellipsoid wireframe contour lines (`120 B/splat` cap).", "Pair with `wireframe_budget` to bound Class 0..3 frame time.", "false"),
    ("wireframe_budget", "u32", "Maximum number of wireframe ellipses emitted inside a splat viewport.", "Defaults to `DEFAULT_WIREFRAME_BUDGET`.", "128"),
    ("max_splats", "u32", "Upper splat count budget (`<= 2_000_000` Class 3, `<= 4_096` inline A2UI).", "Enforced by GenUI `INV-SPLAT-02`.", "50000"),
    ("a11y_summary", "String", "Mandatory semantic accessibility summary for AccessKit / Braille TTY (`INV-SPLAT-04`).", "Required on all GenUI `SplatView` surfaces.", "\"Gaussian splat viewport summary\""),
    ("slice_plane", "List<f64; 4>", "Analytical 3D clip half-space `[nx, ny, nz, d]` applied across Tier 0/GPU splats.", "Slices volumetric splats cleanly without raster artifacts.", "[0.0, 1.0, 0.0, 0.0]"),
    ("camera", "camera(...) | Vec3", "Packed camera constructor or eye vector (`camera(eye: vec3(...), target: vec3(...))`).", "Lowers cleanly into `SplatCamera` fields.", "camera(eye: vec3(0, 1.5, 4), target: vec3(0, 0, 0))"),
    ("camera_eye", "Vec3", "3D camera eye position `vec3(x, y, z)`.", "Mirrors `SplatCamera.eye`.", "vec3(0, 1.5, 4)"),
    ("camera_target", "Vec3", "3D camera look-at target `vec3(x, y, z)`.", "Mirrors `SplatCamera.target`.", "vec3(0, 0, 0)"),
    ("camera_up", "Vec3", "3D camera up vector `vec3(x, y, z)`.", "Must not be collinear with view axis.", "vec3(0, 1, 0)"),
    ("camera_fov", "f64 (rad)", "Vertical field-of-view in radians.", "Default ~45 deg (`0.7854 rad`).", "0.7854"),
    ("camera_near", "f64", "Camera near clip plane distance (`> 0`).", "Lowers to `camera_z_near` in `SplatCamera`.", "0.1"),
    ("camera_far", "f64", "Camera far clip plane distance (`> camera_near`).", "Lowers to `camera_z_far` in `SplatCamera`.", "100.0"),
    ("orthographic", "bool", "Enables orthographic projection on `SplatCamera`.", "Mirrors `camera_orthographic` in `UiTree::from_dsl_world`.", "false"),
    ("peak_luma_upper_bound", "f64 (0..1)", "Worst-case splat radiance bound used by GenUI `INV-SPLAT-03` overlay contrast audit.", "Combine with overlay scrims so overlaid text passes WCAG AA >= 4.5:1.", "0.75"),
];

const EVENT_DOCS: &[(&str, &str, &str)] = &[
    ("click", "Fires non-blockingly when SDF-verified unoccluded click hits target.", "Enriched with `nav.viewport` and `breadcrumbs` automatically."),
    ("context_menu", "Fires on right-click after 5-tier scoped context menu resolution.", "Merge Element -> Group -> Viewport -> App -> Runtime actions."),
    ("hover", "Fires when pointer enters target SDF boundary.", "Pair with `spring: snappy` for fluid zero-block feedback."),
    ("focus", "Fires when keyboard or programmatic `.focus()` selects entity.", "Propagates Capture -> AtTarget -> Bubble across all 5 scopes."),
    ("blur", "Fires when entity loses focus.", "Use to validate form inputs non-blockingly."),
    ("change", "Fires when an input/slider/switch value mutates.", "Read new value via `value` in handler scope."),
    ("input", "Fires immediately on each typed character.", "Drives sub-millisecond reactive updates."),
    ("key", "Fires on key press; filter with `on key(\"Enter\") { ... }`.", "Supports keyboard-first WCAG navigation."),
    ("nav.enter", "Emitted by Global Navigation FSM producer upon entering a viewport.", "Payload carries `from`, `to`, `trigger` plus full breadcrumbs."),
    ("nav.leave", "Emitted by Global Navigation FSM producer upon leaving a viewport.", "Use to save viewport state cleanly."),
    ("nav.blocked", "Emitted when a navigation transition guard evaluates to false.", "Show inline guidance without blocking the UI."),
    ("nav.breadcrumb", "Emitted whenever the hierarchical breadcrumb trail changes.", "Bind breadcrumb bar updates directly to this event."),
    ("tick", "Fires on deterministic simulation tick advancement.", "Non-blocking frame/physics clock."),
];

const VM_STEP_DOCS: &[(&str, &str, &str, &str, &str)] = &[
    ("click", "click(selector: Str)", "Analytically clicks target after proving SDF inclusion and zero 3D occlusion.", "Fails loudly if another opaque primitive covers target center.", "click(\"#${1:btn}\")$0"),
    ("right_click", "right_click(selector: Str)", "Opens 5-tier scoped contextual menu on target (or \"viewport\").", "Follow with `assert_context_menu_contains` or `context_action`.", "right_click(\"#${1:card}\")$0"),
    ("context_action", "context_action(label: Str)", "Executes an item from the active resolved right-click contextual menu.", "Verifies contextual action wiring end-to-end headlessly.", "context_action(\"${1:Inspect Equations}\")$0"),
    ("type_text", "type_text(selector: Str, text: Str)", "Types text into a vector input and fires non-blocking `input` + `change`.", "Zero browser DOM needed.", "type_text(\"#${1:search}\", \"${2:VectorUX}\")$0"),
    ("navigate", "navigate(trigger: Str)", "Fires a trigger on the Global Navigation FSM.", "Automatically swaps screens & updates breadcrumbs.", "navigate(\"${1:open_detail}\")$0"),
    ("navigate_route", "navigate_route(path: Str)", "Deep-links to a parameterized route (e.g. \"/dashboard/42\").", "Extracts `:id` directly into Viewport Scope.", "navigate_route(\"${1:/dashboard/42}\")$0"),
    ("click_breadcrumb", "click_breadcrumb(index: Int)", "Clicks the `index`-th breadcrumb (0 = root viewport).", "Verifies hierarchical breadcrumb back-navigation.", "click_breadcrumb(${1:0})$0"),
    ("back", "back()", "Navigates backward in the global viewport history stack.", "Mirrors browser back button deterministically.", "back()$0"),
    ("forward", "forward()", "Navigates forward in the global viewport history stack.", "Available after `back()`.", "forward()$0"),
    ("settle", "settle(max_s: f64)", "Steps closed-form Spring ODEs until all springs reach Lyapunov rest.", "Proves zero infinite oscillation.", "settle(${1:2.0})$0"),
    ("assert_exists", "assert_exists(selector: Str)", "Asserts at least one entity matches the CSS/UX selector.", "Supports `#id`, `.class`, `kind`, `>`, `:visible`.", "assert_exists(\"#${1:cta}\")$0"),
    ("assert_no_overlap", "assert_no_overlap(sel_a: Str, sel_b: Str)", "Proves analytical bounding box intersection area == 0.", "Catches overlapping buttons/cards without screenshots.", "assert_no_overlap(\"#${1:a}\", \"#${2:b}\")$0"),
    ("assert_siblings_no_overlap", "assert_siblings_no_overlap(container: Str)", "Proves all visible direct children of container are pairwise disjoint.", "Single line catches any Auto Layout collision.", "assert_siblings_no_overlap(\"#${1:row}\")$0"),
    ("assert_contained_in", "assert_contained_in(child: Str, parent: Str)", "Proves `INV-CONTAIN`: child bbox strictly inside parent bbox.", "Catches clipping/overflow bugs mathematically.", "assert_contained_in(\"#${1:btn}\", \"#${2:panel}\")$0"),
    ("assert_not_occluded", "assert_not_occluded(selector: Str)", "Proves no opaque front primitive obscures the target's center.", "Uses exact 3D Z/SDF occlusion math (0 B Z-buffer).", "assert_not_occluded(\"#${1:cta}\")$0"),
    ("assert_wcag_contrast", "assert_wcag_contrast(selector: Str, min_ratio: f64)", "Proves exact Ottosson OKLCH WCAG 2.1 contrast >= `min_ratio`.", "Use `4.5` for AA normal text, `7.0` for AAA.", "assert_wcag_contrast(\"#${1:cta}\", ${2:4.5})$0"),
    ("assert_sdf_contains", "assert_sdf_contains(selector: Str, x: f64, y: f64, z: f64)", "Evaluates closed-form SDF `f(x, y, z) <= 0` directly.", "Exact sub-micron mathematical geometry proof.", "assert_sdf_contains(\"#${1:orb}\", ${2:100}, ${3:100}, ${4:0})$0"),
    ("assert_breadcrumbs", "assert_breadcrumbs([\"Root\", \"Child\"])", "Asserts exact breadcrumb label sequence from Global Navigation FSM.", "Verifies navigation hierarchy enrichment.", "assert_breadcrumbs([\"${1:Dashboard}\", \"${2:Detail}\"])$0"),
    ("assert_context_menu_contains", "assert_context_menu_contains(sel: Str, label: Str)", "Asserts resolved 5-tier right-click context menu contains `label`.", "Verifies state-enriched & scoped menu assembly.", "assert_context_menu_contains(\"#${1:card}\", \"${2:Inspect}\")$0"),
    ("assert_context_menu_excludes", "assert_context_menu_excludes(sel: Str, label: Str)", "Asserts guarded-out item is absent from resolved context menu.", "Proves `when:` navigation/scope guards work.", "assert_context_menu_excludes(\"#${1:card}\", \"${2:Delete}\")$0"),
    ("assert_scope_value", "assert_scope_value(sel: Str, key: Str, expected: Str)", "Asserts hierarchical scope lookup resolves `key == expected`.", "Verifies Element -> Group -> Viewport -> App -> Runtime inheritance.", "assert_scope_value(\"#${1:btn}\", \"${2:role_tier}\", \"${3:admin}\")$0"),
    ("assert_viewport", "assert_viewport(viewport_id: Str)", "Asserts Global Navigation FSM pointer is at `viewport_id`.", "Verifies route/transition destination.", "assert_viewport(\"${1:detail}\")$0"),
    ("assert_zero_blocking_stalls", "assert_zero_blocking_stalls()", "Proves internal non-blocking event bus incurred exactly 0 blocking stalls.", "Verifies FR-DSL-05/06 architecture invariant.", "assert_zero_blocking_stalls()$0"),
    ("assert_equation", "assert_equation(expr: Bool)", "Evaluates arbitrary pure-data equation over live entity bounds & scope vars.", "Example: `assert_equation(cta.w >= 120 && cta.contrast >= 4.5)`.", "assert_equation(${1:cta.w >= 120})$0"),
];

fn lookup_function_signature(name: &str, active_param: usize) -> Option<SignatureHelp> {
    match name {
        "oklch" => Some(SignatureHelp {
            label: String::from("oklch(L: 0..1, C: 0..0.4, H: deg|rad, A: 0..1)"),
            documentation: String::from("Perceptually uniform Ottosson OKLCH color converted deterministically to linear sRGB."),
            tip: String::from("Values of H > 6.283 are treated as degrees (e.g., 250 = blue); keep L >= 0.90 on dark bg for WCAG AAA."),
            active_parameter: active_param.min(3),
            parameters: vec![
                ParamDoc { name: String::from("L"), type_sig: String::from("f64 [0.0..1.0]"), default_val: String::from("0.62"), description: String::from("Perceptual lightness (0=black, 1=white).") },
                ParamDoc { name: String::from("C"), type_sig: String::from("f64 [0.0..0.4]"), default_val: String::from("0.16"), description: String::from("Chroma saturation intensity.") },
                ParamDoc { name: String::from("H"), type_sig: String::from("f64 deg|rad"), default_val: String::from("250"), description: String::from("Hue angle in degrees (0..360) or radians.") },
                ParamDoc { name: String::from("A"), type_sig: String::from("f64 [0.0..1.0]"), default_val: String::from("1.0"), description: String::from("Alpha opacity (<1.0 uses BSP transparency).") },
            ],
        }),
        "emit" => Some(SignatureHelp {
            label: String::from("emit(event: Str, key: value, ...)"),
            documentation: String::from("Publishes a non-blocking, navigation-enriched event onto the VectorUX EventBus."),
            tip: String::from("Automatically carries `causation_id`, `correlation_id`, `breadcrumbs`, and 5-tier scope chain."),
            active_parameter: active_param.min(1),
            parameters: vec![
                ParamDoc { name: String::from("event"), type_sig: String::from("Str"), default_val: String::from("\"action.run\""), description: String::from("Canonical or custom event name.") },
                ParamDoc { name: String::from("payload"), type_sig: String::from("key: Expr"), default_val: String::from("id: self.id"), description: String::from("Optional named payload fields.") },
            ],
        }),
        "navigate" => Some(SignatureHelp {
            label: String::from("navigate(trigger_or_viewport: Ident | Str)"),
            documentation: String::from("Transitions the Global Navigation FSM and updates the active ViewportPointer & breadcrumbs."),
            tip: String::from("Triggers `nav.leave`, `nav.enter`, and `nav.breadcrumb` non-blockingly."),
            active_parameter: 0,
            parameters: vec![ParamDoc { name: String::from("target"), type_sig: String::from("Ident | Str"), default_val: String::from("detail"), description: String::from("Transition trigger name or declared viewport ID.") }],
        }),
        "assert_wcag_contrast" => Some(SignatureHelp {
            label: String::from("assert_wcag_contrast(selector: Str, min_ratio: f64)"),
            documentation: String::from("Evaluates exact OKLCH -> linear sRGB WCAG 2.1 luminance contrast ratio headlessly."),
            tip: String::from("Use 4.5 for WCAG AA normal text, 3.0 for large text, 7.0 for WCAG AAA."),
            active_parameter: active_param.min(1),
            parameters: vec![
                ParamDoc { name: String::from("selector"), type_sig: String::from("Str"), default_val: String::from("\"#cta\""), description: String::from("CSS/UX selector matching target element.") },
                ParamDoc { name: String::from("min_ratio"), type_sig: String::from("f64 [1..21]"), default_val: String::from("4.5"), description: String::from("Minimum acceptable WCAG contrast ratio.") },
            ],
        }),
        "assert_bounds" => Some(SignatureHelp {
            label: String::from("assert_bounds(selector: Str, x: f64, y: f64, w: f64, h: f64, tol: f64)"),
            documentation: String::from("Verifies exact analytical 2D bounding rectangle within tolerance `tol`."),
            tip: String::from("Zero screenshot fuzziness: checks exact equation coordinates."),
            active_parameter: active_param.min(5),
            parameters: vec![
                ParamDoc { name: String::from("selector"), type_sig: String::from("Str"), default_val: String::from("\"#cta\""), description: String::from("Target entity selector.") },
                ParamDoc { name: String::from("x"), type_sig: String::from("f64"), default_val: String::from("24"), description: String::from("Expected left X coordinate.") },
                ParamDoc { name: String::from("y"), type_sig: String::from("f64"), default_val: String::from("24"), description: String::from("Expected top Y coordinate.") },
                ParamDoc { name: String::from("w"), type_sig: String::from("f64"), default_val: String::from("140"), description: String::from("Expected width.") },
                ParamDoc { name: String::from("h"), type_sig: String::from("f64"), default_val: String::from("38"), description: String::from("Expected height.") },
                ParamDoc { name: String::from("tol"), type_sig: String::from("f64"), default_val: String::from("0.5"), description: String::from("Allowed floating-point tolerance.") },
            ],
        }),
        "assert_sdf_distance" => Some(SignatureHelp {
            label: String::from("assert_sdf_distance(selector: Str, x: f64, y: f64, z: f64, expected: f64, tol: f64)"),
            documentation: String::from("Evaluates the entity's exact closed-form 3D SDF equation `f(x,y,z)`."),
            tip: String::from("Negative = inside, 0 = exact boundary, positive = outside distance."),
            active_parameter: active_param.min(5),
            parameters: vec![
                ParamDoc { name: String::from("selector"), type_sig: String::from("Str"), default_val: String::from("\"#orb\""), description: String::from("Target entity selector.") },
                ParamDoc { name: String::from("x"), type_sig: String::from("f64"), default_val: String::from("0"), description: String::from("World X sample coordinate.") },
                ParamDoc { name: String::from("y"), type_sig: String::from("f64"), default_val: String::from("0"), description: String::from("World Y sample coordinate.") },
                ParamDoc { name: String::from("z"), type_sig: String::from("f64"), default_val: String::from("0"), description: String::from("World Z sample coordinate.") },
                ParamDoc { name: String::from("expected"), type_sig: String::from("f64"), default_val: String::from("0.0"), description: String::from("Expected exact signed distance.") },
                ParamDoc { name: String::from("tol"), type_sig: String::from("f64"), default_val: String::from("0.01"), description: String::from("Tolerance bound.") },
            ],
        }),
        "atomic" | "artifact" | "template" => Some(SignatureHelp {
            label: format!("{}(catalog_id: Str)", name),
            documentation: format!("Instantiates a verified 14-Spec VectorUX {} directly into the screen equation graph.", name),
            tip: String::from("Press Ctrl+Space inside the quotes to browse all built-in catalog IDs."),
            active_parameter: 0,
            parameters: vec![ParamDoc { name: String::from("catalog_id"), type_sig: String::from("Str"), default_val: String::from("\"web-btn-primary\""), description: String::from("Built-in 14-spec catalog identifier.") }],
        }),
        "vuxs" => Some(SignatureHelp {
            label: String::from("vuxs(uri: Str, lod: Int, sh_degree: Int)"),
            documentation: String::from("References a `.vuxs` spatial BSP Gaussian splat stream with progressive LOD budget."),
            tip: String::from("Supports `lod: <max_splats>` and `sh_degree: 0..3`."),
            active_parameter: active_param.min(2),
            parameters: vec![
                ParamDoc { name: String::from("uri"), type_sig: String::from("Str"), default_val: String::from("\"scene.vuxs\""), description: String::from("`.vuxs` asset path or URI.") },
                ParamDoc { name: String::from("lod"), type_sig: String::from("Int"), default_val: String::from("50000"), description: String::from("Target LOD splat budget.") },
                ParamDoc { name: String::from("sh_degree"), type_sig: String::from("Int [0..3]"), default_val: String::from("3"), description: String::from("Spherical harmonics degree cutoff.") },
            ],
        }),
        "vuxb" => Some(SignatureHelp {
            label: String::from("vuxb(uri: Str, target_psnr: f64)"),
            documentation: String::from("References a 2D Gaussian splat `.vuxb` (`VUX_GS2D`) compact bitstream asset."),
            tip: String::from("Encodes textured regions as anisotropic 2D Gaussians (`encode_vux_gs2d`)."),
            active_parameter: active_param.min(1),
            parameters: vec![
                ParamDoc { name: String::from("uri"), type_sig: String::from("Str"), default_val: String::from("\"panel.vuxb\""), description: String::from("`.vuxb` bitstream asset path.") },
                ParamDoc { name: String::from("target_psnr"), type_sig: String::from("f64 (dB)"), default_val: String::from("18.15"), description: String::from("Target reconstruction PSNR floor.") },
            ],
        }),
        "ply" | "spz" | "glb" => Some(SignatureHelp {
            label: format!("{}(uri: Str, sh_degree: Int, coord: Str)", name),
            documentation: format!("References a clean-room `.{}` 3D Gaussian splat asset (`vux-splat`).", name),
            tip: String::from("Use `vux splat convert` to pre-pack `.vuxs` for zero-jitter progressive LOD."),
            active_parameter: active_param.min(2),
            parameters: vec![
                ParamDoc { name: String::from("uri"), type_sig: String::from("Str"), default_val: format!("\"cloud.{}\"", name), description: String::from("Asset path or URI.") },
                ParamDoc { name: String::from("sh_degree"), type_sig: String::from("Int [0..3]"), default_val: String::from("0"), description: String::from("Active spherical harmonics degree.") },
                ParamDoc { name: String::from("coord"), type_sig: String::from("Str"), default_val: String::from("\"rub\""), description: String::from("Source coordinate convention (`rub` / `rdf`).") },
            ],
        }),
        "stiefel_pca" => Some(SignatureHelp {
            label: String::from("stiefel_pca(k: Int, basis: Str, source: Str)"),
            documentation: String::from("Projects high-dimensional data onto an orthonormal Stiefel `V_k(R^D)` subspace (`VUXB`) for covariance-preserving `data_splat` views."),
            tip: String::from("Produces deterministic covariance projection in Tier 0 (`vux-bsp::stiefel`)."),
            active_parameter: active_param.min(2),
            parameters: vec![
                ParamDoc { name: String::from("k"), type_sig: String::from("Int [2..3]"), default_val: String::from("3"), description: String::from("Target Stiefel projection dimension.") },
                ParamDoc { name: String::from("basis"), type_sig: String::from("Str"), default_val: String::from("\"vuxb\""), description: String::from("Basis source identifier (`vuxb` or URI).") },
                ParamDoc { name: String::from("source"), type_sig: String::from("Str"), default_val: String::from("\"telemetry\""), description: String::from("Input dataset stream URI.") },
            ],
        }),
        "oklch_cylinder" => Some(SignatureHelp {
            label: String::from("oklch_cylinder(l_min: f64, l_max: f64, chroma: f64)"),
            documentation: String::from("Maps scalar field values onto a perceptual Ottosson OKLCH chromatic cylinder."),
            tip: String::from("Bounds peak lightness (`l_max`) for `INV-SPLAT-03` overlay readability."),
            active_parameter: active_param.min(2),
            parameters: vec![
                ParamDoc { name: String::from("l_min"), type_sig: String::from("f64 [0..1]"), default_val: String::from("0.22"), description: String::from("Minimum OKLCH lightness.") },
                ParamDoc { name: String::from("l_max"), type_sig: String::from("f64 [0..1]"), default_val: String::from("0.78"), description: String::from("Maximum OKLCH lightness.") },
                ParamDoc { name: String::from("chroma"), type_sig: String::from("f64 [0..0.4]"), default_val: String::from("0.16"), description: String::from("Cylinder chroma radius.") },
            ],
        }),
        _ => None,
    }
}

fn lookup_property_signature(prop: &str) -> Option<SignatureHelp> {
    for (k, ty, desc, tip, def) in PROPERTY_DOCS {
        if *k == prop {
            return Some(SignatureHelp {
                label: format!("{}: {}  (default: {})", k, ty, def),
                documentation: String::from(*desc),
                tip: String::from(*tip),
                active_parameter: 0,
                parameters: vec![ParamDoc {
                    name: String::from(*k),
                    type_sig: String::from(*ty),
                    default_val: String::from(*def),
                    description: String::from(*desc),
                }],
            });
        }
    }
    None
}
