//! Strict Cross-Target Identifier Validation & Context-Aware Escaping (`VUX-SPEC-12` Risk `R-09`).
//!
//! Prevents code/markup injection across SVG XML, JavaScript string literals (`canvas2d_js` &
//! VS Code webview), and Flipper Zero C comments / string literals / symbols.

use core::fmt;

/// Maximum permitted length for a strict VectorUX cross-target identifier.
pub const MAX_IDENTIFIER_LEN: usize = 128;

/// Validation error returned when an untrusted identifier fails `[A-Za-z_][A-Za-z0-9_-]*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SanitizeError {
    EmptyIdentifier,
    IdentifierTooLong { len: usize, max: usize },
    InvalidLeadingChar(char),
    InvalidChar { ch: char, index: usize },
}

impl fmt::Display for SanitizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyIdentifier => write!(f, "identifier must not be empty"),
            Self::IdentifierTooLong { len, max } => {
                write!(f, "identifier length {len} exceeds maximum {max}")
            }
            Self::InvalidLeadingChar(ch) => {
                write!(
                    f,
                    "identifier must start with ASCII letter or '_', got {:?}",
                    ch
                )
            }
            Self::InvalidChar { ch, index } => {
                write!(
                    f,
                    "invalid identifier character {:?} at byte offset {}",
                    ch, index
                )
            }
        }
    }
}

impl std::error::Error for SanitizeError {}

/// Validates `raw` against strict `[A-Za-z_][A-Za-z0-9_-]{0,127}` (zero whitespace, quotes,
/// angle brackets, slashes, semicolons, or control characters).
pub fn validate_identifier(raw: &str) -> Result<&str, SanitizeError> {
    if raw.is_empty() {
        return Err(SanitizeError::EmptyIdentifier);
    }
    if raw.len() > MAX_IDENTIFIER_LEN {
        return Err(SanitizeError::IdentifierTooLong {
            len: raw.len(),
            max: MAX_IDENTIFIER_LEN,
        });
    }
    let mut chars = raw.char_indices();
    if let Some((_, first)) = chars.next()
        && !(first.is_ascii_alphabetic() || first == '_')
    {
        return Err(SanitizeError::InvalidLeadingChar(first));
    }
    for (idx, ch) in chars {
        if !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-') {
            return Err(SanitizeError::InvalidChar { ch, index: idx });
        }
    }
    Ok(raw)
}

/// Deterministically sanitizes an arbitrary string into a valid C99 / JS identifier
/// matching `[A-Za-z_][A-Za-z0-9_]{0,63}`.
pub fn sanitize_c_identifier(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().clamp(8, 64));
    for ch in raw.chars() {
        if out.len() >= 64 {
            break;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    let mut ident = if trimmed.is_empty() {
        String::from("vux_item")
    } else {
        trimmed.to_string()
    };
    if ident.as_bytes()[0].is_ascii_digit() {
        ident.insert_str(0, "vux_");
    }
    if ident.len() > 64 {
        ident.truncate(64);
    }
    ident
}

/// Context-aware XML text node escaping (strips NUL/control chars except `\t`/`\n`/`\r`).
pub fn escape_xml_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\0' => {}
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// Context-aware XML double- or single-quoted attribute escaping.
pub fn escape_xml_attr(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\r' => out.push_str("&#13;"),
            '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#9;"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Context-aware JavaScript string literal body escaping (safe inside `"..."` or `'...'`
/// AND safe inside `<script>` tags by escaping `<`, `>`, `&`, U+2028, and U+2029).
pub fn escape_js_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// Neutralizes C block comment terminators (`*/`), comment openers (`/*`), newlines, and NULs.
pub fn escape_c_comment(raw: &str) -> String {
    let mut s = raw
        .replace('\0', "")
        .replace(['\r', '\n'], " ");
    while s.contains("*/") {
        s = s.replace("*/", "* /");
    }
    while s.contains("/*") {
        s = s.replace("/*", "/ *");
    }
    s
}

/// Escapes a string for safe embedding inside a C99 double-quoted string literal (`"..."`),
/// neutralizing quotes, backslashes, newlines, control bytes, and C trigraphs (`??`).
pub fn escape_c_string_literal(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    let mut prev_q = false;
    for ch in raw.chars() {
        if ch == '?' && prev_q {
            out.push_str("\\?");
            prev_q = false;
            continue;
        }
        prev_q = ch == '?';
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_ascii_graphic() || c == ' ' => out.push(c),
            c => {
                let mut buf = [0u8; 4];
                for &b in c.encode_utf8(&mut buf).as_bytes() {
                    out.push_str(&format!("\\x{:02x}", b));
                }
            }
        }
    }
    out
}
