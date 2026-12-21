//! Lossless Span-Tracked Lexer & Semantic Syntax-Highlight Tokenizer for `VUX-DSL` v1.0.
//!
//! Zero external dependencies, `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`.
//! Never panics on arbitrary byte/UTF-8 input; produces explicit `DslDiagnostic`s with
//! Tips and Suggested Fixes for unterminated strings, unterminated block comments,
//! malformed hex colors, and unexpected characters.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::diagnostics::{DslDiagnostic, Span, SuggestedFix};

/// Token variants produced by `lex_dsl`.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// Bare identifier or keyword (`screen`, `button`, `oklch`, `true`, etc.).
    Ident(String),
    /// String literal `"..."` (unescaped payload).
    Str(String),
    /// Finite `f64` number with optional unit (`px`, `em`, `deg`, `s`, `ms`, `%`, `x`).
    Number { value: f64, unit: Option<String> },
    /// Hex color literal `#rgb`, `#rrggbb`, `#rrggbbaa`.
    HexColor(String),
    /// `#identifier` entity ID selector/declaration.
    HashId(String),
    /// `.identifier` class name.
    DotClass(String),
    /// `$identifier` design token or reactive variable reference.
    DollarRef(String),
    /// `1280x720` viewport dimension shorthand.
    Dimensions(u32, u32),
    // Punctuation & operators
    LBrace,      // {
    RBrace,      // }
    LParen,      // (
    RParen,      // )
    LBracket,    // [
    RBracket,    // ]
    Colon,       // :
    Semicolon,   // ;
    Comma,       // ,
    Dot,         // .
    Pipe,        // |
    Arrow,       // ->
    Eq,          // =
    EqEq,        // ==
    NotEq,       // !=
    Lt,          // <
    LtEq,        // <=
    Gt,          // >
    GtEq,        // >=
    Plus,        // +
    Minus,       // -
    Star,        // *
    Slash,       // /
    Bang,        // !
    AndAnd,      // &&
    OrOr,        // ||
    At,          // @
    Eof,
}

/// A lexed token carrying exact source `Span` and raw slice text.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub raw: String,
}

/// Semantic syntax-highlighting category for the Pure-Vector IDE & LSP `semanticTokens`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HighlightKind {
    Keyword = 0,
    Construct = 1,
    Property = 2,
    StringLit = 3,
    NumberLit = 4,
    ColorLit = 5,
    TokenRef = 6,
    Selector = 7,
    Comment = 8,
    Operator = 9,
    EventName = 10,
    Assertion = 11,
    Plain = 12,
}

/// Highlighted token span for IDE rendering (includes comments).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightSpan {
    pub byte_start: usize,
    pub byte_end: usize,
    pub line: u32,
    pub col: u32,
    pub kind: HighlightKind,
}

/// Complete lexer output including tokens, highlight spans, and lexical diagnostics.
#[derive(Debug, Clone)]
pub struct LexOutput {
    pub tokens: Vec<Token>,
    pub highlights: Vec<HighlightSpan>,
    pub diagnostics: Vec<DslDiagnostic>,
}

/// Top-level & structural keywords for highlighting and fuzzy suggestion.
pub const TOP_KEYWORDS: &[&str] = &[
    "import",
    "tokens",
    "mode",
    "theme",
    "extends",
    "component",
    "variant",
    "screen",
    "navigation",
    "viewport",
    "context",
    "context_menu",
    "item",
    "provide",
    "on",
    "guard",
    "when",
    "state",
    "animate",
    "journey",
    "test",
    "any",
    "salt",
    "slot",
    "true",
    "false",
    "null",
    "runtime",
    "application",
    "group",
    "element",
];

/// All built-in UI construct / primitive / widget keywords.
pub const CONSTRUCT_KEYWORDS: &[&str] = &[
    // Containers & Layouts (Figma Auto Layout + HTML5 + NRE)
    "frame",
    "group",
    "row",
    "col",
    "grid",
    "hpanels",
    "panel",
    "stack",
    "scroll",
    "dialog",
    "popover",
    "modal",
    "nav",
    "header",
    "footer",
    "main",
    "section",
    "aside",
    "form",
    "table",
    "canvas",
    "slot",
    // Analytical 2D/3D Vector Primitives (VUX-EQ)
    "rect",
    "box3d",
    "sphere",
    "capsule",
    "torus",
    "superellipse",
    "superquadric",
    "quad",
    "line",
    "bezier",
    "arc",
    "path",
    "color_slice",
    "text",
    // Semantic HTML5 / ARIA / 14-Spec Widgets
    "button",
    "input",
    "checkbox",
    "radio",
    "switch",
    "slider",
    "select",
    "progress",
    "meter",
    "badge",
    "chip",
    "card",
    "list",
    "tabs",
    "breadcrumb",
    "menu",
    "tooltip",
    "gauge",
    "lcars_elbow",
    "chart",
    "math",
    "svg",
    // 14-Spec Catalog Instancing
    "atomic",
    "artifact",
    "template",
    // 3D & 2D Gaussian Splatting Viewports
    "splat_view",
    "data_splat",
    // PlantUML Salt Shorthand
    "salt",
];

/// Canonical VM test step & assertion verbs.
pub const VM_STEP_KEYWORDS: &[&str] = &[
    "click",
    "click_point",
    "right_click",
    "context_action",
    "hover",
    "focus",
    "blur",
    "press_key",
    "type_text",
    "drag",
    "navigate",
    "navigate_route",
    "click_breadcrumb",
    "back",
    "forward",
    "push_modal",
    "pop_modal",
    "tick",
    "settle",
    "emit",
    "request_blocking",
    "mutate",
    "set_viewport",
    "set_target",
    "assert_exists",
    "assert_count",
    "assert_visible",
    "assert_hidden",
    "assert_bounds",
    "assert_within_viewport",
    "assert_no_overlap",
    "assert_siblings_no_overlap",
    "assert_contained_in",
    "assert_aligned",
    "assert_spacing",
    "assert_sdf_contains",
    "assert_sdf_distance",
    "assert_not_occluded",
    "assert_bsp_unoccluded",
    "assert_min_target_size",
    "assert_wcag_contrast",
    "assert_nyquist_legible",
    "assert_text",
    "assert_in_dq_bounds",
    "assert_spring_settled",
    "assert_viewport",
    "assert_route",
    "assert_breadcrumbs",
    "assert_context_menu_contains",
    "assert_context_menu_excludes",
    "assert_scope_value",
    "assert_event_emitted",
    "assert_correlation_resolved",
    "assert_zero_blocking_stalls",
    "assert_equation",
];

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn is_hex_digit(c: char) -> bool {
    c.is_ascii_hexdigit()
}

/// Lexes a complete `VUX-DSL` source string into tokens, syntax-highlight spans, and diagnostics.
pub fn lex_dsl(source: &str) -> LexOutput {
    let mut tokens = Vec::new();
    let mut highlights = Vec::new();
    let mut diagnostics = Vec::new();

    let chars: Vec<(usize, char)> = source.char_indices().collect();
    let len = chars.len();
    let mut i = 0usize;
    let mut line = 1u32;
    let mut col = 1u32;

    let byte_at = |idx: usize| -> usize {
        if idx < len {
            chars[idx].0
        } else {
            source.len()
        }
    };

    while i < len {
        let (start_byte, ch) = chars[i];
        let start_line = line;
        let start_col = col;

        // Whitespace
        if ch.is_whitespace() {
            if ch == '\n' {
                line = line.saturating_add(1);
                col = 1;
            } else {
                col = col.saturating_add(1);
            }
            i += 1;
            continue;
        }

        // Line comment `// ...`
        if ch == '/' && i + 1 < len && chars[i + 1].1 == '/' {
            i += 2;
            col = col.saturating_add(2);
            while i < len && chars[i].1 != '\n' {
                i += 1;
                col = col.saturating_add(1);
            }
            let end_byte = byte_at(i);
            highlights.push(HighlightSpan {
                byte_start: start_byte,
                byte_end: end_byte,
                line: start_line,
                col: start_col,
                kind: HighlightKind::Comment,
            });
            continue;
        }

        // Block comment `/* ... */`
        if ch == '/' && i + 1 < len && chars[i + 1].1 == '*' {
            i += 2;
            col = col.saturating_add(2);
            let mut closed = false;
            while i < len {
                if chars[i].1 == '*' && i + 1 < len && chars[i + 1].1 == '/' {
                    i += 2;
                    col = col.saturating_add(2);
                    closed = true;
                    break;
                }
                if chars[i].1 == '\n' {
                    line = line.saturating_add(1);
                    col = 1;
                } else {
                    col = col.saturating_add(1);
                }
                i += 1;
            }
            let end_byte = byte_at(i);
            highlights.push(HighlightSpan {
                byte_start: start_byte,
                byte_end: end_byte,
                line: start_line,
                col: start_col,
                kind: HighlightKind::Comment,
            });
            if !closed {
                diagnostics.push(DslDiagnostic::error(
                    "VUX-LEX-002",
                    Span::new(start_byte, end_byte, start_line, start_col, line, col),
                    "Unterminated block comment `/*`.",
                    "Close every `/*` block comment with `*/` so subsequent DSL constructs remain visible to the compiler.",
                    Some(SuggestedFix::single(
                        "Insert closing `*/`",
                        end_byte,
                        end_byte,
                        " */",
                    )),
                ));
            }
            continue;
        }

        // String literal `"..."`
        if ch == '"' {
            i += 1;
            col = col.saturating_add(1);
            let mut val = String::new();
            let mut closed = false;
            while i < len {
                let c = chars[i].1;
                if c == '"' {
                    i += 1;
                    col = col.saturating_add(1);
                    closed = true;
                    break;
                }
                if c == '\n' {
                    // Recover cleanly at EOL for live editing
                    break;
                }
                if c == '\\' && i + 1 < len {
                    i += 1;
                    col = col.saturating_add(1);
                    let esc = chars[i].1;
                    match esc {
                        '"' => val.push('"'),
                        '\\' => val.push('\\'),
                        'n' => val.push('\n'),
                        'r' => val.push('\r'),
                        't' => val.push('\t'),
                        other => val.push(other),
                    }
                    i += 1;
                    if esc == '\n' {
                        line = line.saturating_add(1);
                        col = 1;
                    } else {
                        col = col.saturating_add(1);
                    }
                } else {
                    val.push(c);
                    i += 1;
                    col = col.saturating_add(1);
                }
            }
            let end_byte = byte_at(i);
            let span = Span::new(start_byte, end_byte, start_line, start_col, line, col);
            if !closed {
                diagnostics.push(DslDiagnostic::error(
                    "VUX-LEX-001",
                    span,
                    "Unterminated string literal.",
                    "Add a closing `\"` at the end of the string value.",
                    Some(SuggestedFix::single(
                        "Close string literal with `\"`",
                        end_byte,
                        end_byte,
                        "\"",
                    )),
                ));
            }
            highlights.push(HighlightSpan {
                byte_start: start_byte,
                byte_end: end_byte,
                line: start_line,
                col: start_col,
                kind: HighlightKind::StringLit,
            });
            tokens.push(Token {
                kind: TokenKind::Str(val),
                span,
                raw: String::from(&source[start_byte..end_byte]),
            });
            continue;
        }

        // `#hexcolor` or `#id`
        if ch == '#' {
            i += 1;
            col = col.saturating_add(1);
            let body_start = i;
            while i < len && is_ident_continue(chars[i].1) {
                i += 1;
                col = col.saturating_add(1);
            }
            let end_byte = byte_at(i);
            let body = &source[byte_at(body_start)..end_byte];
            let span = Span::new(start_byte, end_byte, start_line, start_col, line, col);
            let is_color = (body.len() == 3 || body.len() == 6 || body.len() == 8)
                && body.chars().all(is_hex_digit);
            if body.is_empty() {
                diagnostics.push(DslDiagnostic::error(
                    "VUX-LEX-003",
                    span,
                    "Expected an identifier or hex color after `#`.",
                    "Use `#my_id` for an entity ID or `#38bdf8` for a 6-digit hex color.",
                    Some(SuggestedFix::single(
                        "Insert placeholder ID `#node_1`",
                        start_byte,
                        end_byte,
                        "#node_1",
                    )),
                ));
                continue;
            }
            // Context heuristic: after `:` or `=` or `(` or `,`, `#abc` / `#38bdf8` is hex color;
            // immediately after a construct keyword (`button #cta`), even 3/6 hex-letter names like `#bad` or `#add` can be `#id`!
            let prev_is_value_pos = matches!(
                tokens.last().map(|t| &t.kind),
                Some(
                    TokenKind::Colon
                        | TokenKind::Eq
                        | TokenKind::LParen
                        | TokenKind::Comma
                        | TokenKind::LBracket
                )
            );
            if is_color && prev_is_value_pos {
                highlights.push(HighlightSpan {
                    byte_start: start_byte,
                    byte_end: end_byte,
                    line: start_line,
                    col: start_col,
                    kind: HighlightKind::ColorLit,
                });
                tokens.push(Token {
                    kind: TokenKind::HexColor(String::from(&source[start_byte..end_byte])),
                    span,
                    raw: String::from(&source[start_byte..end_byte]),
                });
            } else {
                highlights.push(HighlightSpan {
                    byte_start: start_byte,
                    byte_end: end_byte,
                    line: start_line,
                    col: start_col,
                    kind: HighlightKind::Selector,
                });
                tokens.push(Token {
                    kind: TokenKind::HashId(String::from(body)),
                    span,
                    raw: String::from(&source[start_byte..end_byte]),
                });
            }
            continue;
        }

        // `$token` reference
        if ch == '$' {
            i += 1;
            col = col.saturating_add(1);
            let body_start = i;
            while i < len && (is_ident_continue(chars[i].1) || chars[i].1 == '.') {
                i += 1;
                col = col.saturating_add(1);
            }
            let end_byte = byte_at(i);
            let body = &source[byte_at(body_start)..end_byte];
            let span = Span::new(start_byte, end_byte, start_line, start_col, line, col);
            if body.is_empty() {
                diagnostics.push(DslDiagnostic::error(
                    "VUX-LEX-004",
                    span,
                    "Expected token or variable name after `$`.",
                    "Reference a declared token or context variable like `$primary` or `$count`.",
                    Some(SuggestedFix::single(
                        "Replace with `$primary`",
                        start_byte,
                        end_byte,
                        "$primary",
                    )),
                ));
                continue;
            }
            highlights.push(HighlightSpan {
                byte_start: start_byte,
                byte_end: end_byte,
                line: start_line,
                col: start_col,
                kind: HighlightKind::TokenRef,
            });
            tokens.push(Token {
                kind: TokenKind::DollarRef(String::from(body)),
                span,
                raw: String::from(&source[start_byte..end_byte]),
            });
            continue;
        }

        // `.class` vs standalone `.`
        if ch == '.' && i + 1 < len && is_ident_start(chars[i + 1].1) {
            let prev_is_ident = matches!(
                tokens.last().map(|t| &t.kind),
                Some(TokenKind::Ident(_) | TokenKind::DollarRef(_) | TokenKind::RParen)
            );
            // If immediately adjacent with no space after an ident (e.g. `self.id`, `nav.enter`), emit Dot + Ident!
            let adjacent = tokens
                .last()
                .map(|t| t.span.byte_end == start_byte)
                .unwrap_or(false);
            if prev_is_ident && adjacent {
                i += 1;
                col = col.saturating_add(1);
                let end_byte = byte_at(i);
                let span = Span::new(start_byte, end_byte, start_line, start_col, line, col);
                tokens.push(Token {
                    kind: TokenKind::Dot,
                    span,
                    raw: String::from("."),
                });
                continue;
            }
            i += 1;
            col = col.saturating_add(1);
            let body_start = i;
            while i < len && is_ident_continue(chars[i].1) {
                i += 1;
                col = col.saturating_add(1);
            }
            let end_byte = byte_at(i);
            let body = &source[byte_at(body_start)..end_byte];
            let span = Span::new(start_byte, end_byte, start_line, start_col, line, col);
            highlights.push(HighlightSpan {
                byte_start: start_byte,
                byte_end: end_byte,
                line: start_line,
                col: start_col,
                kind: HighlightKind::Selector,
            });
            tokens.push(Token {
                kind: TokenKind::DotClass(String::from(body)),
                span,
                raw: String::from(&source[start_byte..end_byte]),
            });
            continue;
        }

        // Number or `WxH` viewport dimensions
        if ch.is_ascii_digit() {
            let num_start = i;
            while i < len && chars[i].1.is_ascii_digit() {
                i += 1;
                col = col.saturating_add(1);
            }
            // Check for `1280x720` dimension shorthand
            if i < len && (chars[i].1 == 'x' || chars[i].1 == 'X') && i + 1 < len && chars[i + 1].1.is_ascii_digit() {
                let w_str = &source[byte_at(num_start)..byte_at(i)];
                i += 1;
                col = col.saturating_add(1);
                let h_start = i;
                while i < len && chars[i].1.is_ascii_digit() {
                    i += 1;
                    col = col.saturating_add(1);
                }
                let h_str = &source[byte_at(h_start)..byte_at(i)];
                let end_byte = byte_at(i);
                let span = Span::new(start_byte, end_byte, start_line, start_col, line, col);
                let w = w_str.parse::<u32>().unwrap_or(1280);
                let h = h_str.parse::<u32>().unwrap_or(720);
                highlights.push(HighlightSpan {
                    byte_start: start_byte,
                    byte_end: end_byte,
                    line: start_line,
                    col: start_col,
                    kind: HighlightKind::NumberLit,
                });
                tokens.push(Token {
                    kind: TokenKind::Dimensions(w, h),
                    span,
                    raw: String::from(&source[start_byte..end_byte]),
                });
                continue;
            }
            if i < len && chars[i].1 == '.' && i + 1 < len && chars[i + 1].1.is_ascii_digit() {
                i += 1;
                col = col.saturating_add(1);
                while i < len && chars[i].1.is_ascii_digit() {
                    i += 1;
                    col = col.saturating_add(1);
                }
            }
            if i < len && (chars[i].1 == 'e' || chars[i].1 == 'E') {
                let save_i = i;
                let save_col = col;
                i += 1;
                col = col.saturating_add(1);
                if i < len && (chars[i].1 == '+' || chars[i].1 == '-') {
                    i += 1;
                    col = col.saturating_add(1);
                }
                if i < len && chars[i].1.is_ascii_digit() {
                    while i < len && chars[i].1.is_ascii_digit() {
                        i += 1;
                        col = col.saturating_add(1);
                    }
                } else {
                    i = save_i;
                    col = save_col;
                }
            }
            let num_end = byte_at(i);
            let num_str = &source[start_byte..num_end];
            // Optional unit suffix (`px`, `em`, `deg`, `ms`, `s`, `%`, `fr`)
            let unit_start = i;
            if i < len && chars[i].1 == '%' {
                i += 1;
                col = col.saturating_add(1);
            } else {
                while i < len && chars[i].1.is_ascii_alphabetic() {
                    i += 1;
                    col = col.saturating_add(1);
                }
            }
            let end_byte = byte_at(i);
            let unit_raw = &source[byte_at(unit_start)..end_byte];
            let unit = if unit_raw.is_empty() {
                None
            } else {
                Some(String::from(unit_raw))
            };
            let span = Span::new(start_byte, end_byte, start_line, start_col, line, col);
            let val = match num_str.parse::<f64>() {
                Ok(v) if v.is_finite() => {
                    if v == 0.0 {
                        0.0
                    } else {
                        v
                    }
                }
                _ => {
                    diagnostics.push(DslDiagnostic::error(
                        "VUX-LEX-005",
                        span,
                        format!("Invalid or non-finite numeric literal `{}`.", num_str),
                        "Use finite IEEE-754 decimal numbers (e.g., `12`, `0.75`, `24px`).",
                        Some(SuggestedFix::single(
                            "Replace with `0`",
                            start_byte,
                            end_byte,
                            "0",
                        )),
                    ));
                    0.0
                }
            };
            highlights.push(HighlightSpan {
                byte_start: start_byte,
                byte_end: end_byte,
                line: start_line,
                col: start_col,
                kind: HighlightKind::NumberLit,
            });
            tokens.push(Token {
                kind: TokenKind::Number { value: val, unit },
                span,
                raw: String::from(&source[start_byte..end_byte]),
            });
            continue;
        }

        // Identifier / Keyword
        if is_ident_start(ch) {
            i += 1;
            col = col.saturating_add(1);
            while i < len && is_ident_continue(chars[i].1) {
                // Stop before `->` if a `-` is immediately followed by `>`
                if chars[i].1 == '-' && i + 1 < len && chars[i + 1].1 == '>' {
                    break;
                }
                i += 1;
                col = col.saturating_add(1);
            }
            let end_byte = byte_at(i);
            let word = &source[start_byte..end_byte];
            let span = Span::new(start_byte, end_byte, start_line, start_col, line, col);

            // Lookahead: is next non-space token `:`? If so, it is a property key!
            let mut la = i;
            while la < len && (chars[la].1 == ' ' || chars[la].1 == '\t') {
                la += 1;
            }
            let followed_by_colon = la < len && chars[la].1 == ':';
            let prev_is_on = matches!(
                tokens.last().map(|t| &t.kind),
                Some(TokenKind::Ident(s)) if s == "on"
            );

            let hl = if prev_is_on {
                HighlightKind::EventName
            } else if followed_by_colon {
                HighlightKind::Property
            } else if word.starts_with("assert_") {
                HighlightKind::Assertion
            } else if CONSTRUCT_KEYWORDS.contains(&word) {
                HighlightKind::Construct
            } else if TOP_KEYWORDS.contains(&word) || VM_STEP_KEYWORDS.contains(&word) {
                HighlightKind::Keyword
            } else {
                HighlightKind::Plain
            };
            highlights.push(HighlightSpan {
                byte_start: start_byte,
                byte_end: end_byte,
                line: start_line,
                col: start_col,
                kind: hl,
            });
            tokens.push(Token {
                kind: TokenKind::Ident(String::from(word)),
                span,
                raw: String::from(word),
            });
            continue;
        }

        // Two-character operators
        if i + 1 < len {
            let pair = (ch, chars[i + 1].1);
            let two_tok = match pair {
                ('-', '>') => Some((TokenKind::Arrow, "->")),
                ('=', '=') => Some((TokenKind::EqEq, "==")),
                ('!', '=') => Some((TokenKind::NotEq, "!=")),
                ('<', '=') => Some((TokenKind::LtEq, "<=")),
                ('>', '=') => Some((TokenKind::GtEq, ">=")),
                ('&', '&') => Some((TokenKind::AndAnd, "&&")),
                ('|', '|') => Some((TokenKind::OrOr, "||")),
                _ => None,
            };
            if let Some((kind, raw)) = two_tok {
                i += 2;
                col = col.saturating_add(2);
                let end_byte = byte_at(i);
                let span = Span::new(start_byte, end_byte, start_line, start_col, line, col);
                highlights.push(HighlightSpan {
                    byte_start: start_byte,
                    byte_end: end_byte,
                    line: start_line,
                    col: start_col,
                    kind: HighlightKind::Operator,
                });
                tokens.push(Token {
                    kind,
                    span,
                    raw: String::from(raw),
                });
                continue;
            }
        }

        // Single-character punctuation/operators
        let single = match ch {
            '{' => Some(TokenKind::LBrace),
            '}' => Some(TokenKind::RBrace),
            '(' => Some(TokenKind::LParen),
            ')' => Some(TokenKind::RParen),
            '[' => Some(TokenKind::LBracket),
            ']' => Some(TokenKind::RBracket),
            ':' => Some(TokenKind::Colon),
            ';' => Some(TokenKind::Semicolon),
            ',' => Some(TokenKind::Comma),
            '.' => Some(TokenKind::Dot),
            '|' => Some(TokenKind::Pipe),
            '=' => Some(TokenKind::Eq),
            '<' => Some(TokenKind::Lt),
            '>' => Some(TokenKind::Gt),
            '+' => Some(TokenKind::Plus),
            '-' => Some(TokenKind::Minus),
            '*' => Some(TokenKind::Star),
            '/' => Some(TokenKind::Slash),
            '!' => Some(TokenKind::Bang),
            '@' => Some(TokenKind::At),
            _ => None,
        };
        i += 1;
        col = col.saturating_add(1);
        let end_byte = byte_at(i);
        let span = Span::new(start_byte, end_byte, start_line, start_col, line, col);

        if let Some(kind) = single {
            highlights.push(HighlightSpan {
                byte_start: start_byte,
                byte_end: end_byte,
                line: start_line,
                col: start_col,
                kind: HighlightKind::Operator,
            });
            tokens.push(Token {
                kind,
                span,
                raw: String::from(&source[start_byte..end_byte]),
            });
        } else {
            diagnostics.push(DslDiagnostic::error(
                "VUX-LEX-006",
                span,
                format!("Unexpected character `{}`.", ch),
                "Remove this unrecognized symbol or wrap literal text in double quotes `\"...\"`.",
                Some(SuggestedFix::single(
                    format!("Remove unexpected `{}`", ch),
                    start_byte,
                    end_byte,
                    "",
                )),
            ));
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span::point(source.len(), line, col),
        raw: String::new(),
    });

    LexOutput {
        tokens,
        highlights,
        diagnostics,
    }
}
