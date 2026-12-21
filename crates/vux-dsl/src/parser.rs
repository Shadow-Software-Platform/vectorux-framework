//! Error-Recovering Recursive-Descent Parser for `VUX-DSL` v1.0 (`VUX-SPEC-08` FR-DSL-01..03).
//!
//! Guarantees:
//! - Hard nesting depth cap (`MAX_PARSE_DEPTH = 64`) preventing stack overflow on fuzz inputs.
//! - Synchronization recovery at `}`, `;`, and top-level keywords so partial/in-progress DSL
//!   buffers still produce a rich AST for IntelliSense, live preview, and QuickFixes.
//! - Every syntax error includes a clear `message`, actionable `tip`, and `SuggestedFix`.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{
    ActionStmt, AnimateTrackDef, BinOp, ComponentDecl, ComponentParam, ContextDecl,
    ContextMenuItemDef, DslDocument, DslValue, EventHandlerDef, Expr, ImportDecl, JourneyDecl,
    NavTransitionDef, NavigationDecl, NodeDecl, PropAssign, SaltCell, ScopeLevel, ScreenDecl,
    StateBlockDef, TestStep, ThemeDecl, TokenModeDecl, TokensDecl, UnOp, VariantDecl, ViewportDecl,
    parse_hex_color,
};
use crate::diagnostics::{DslDiagnostic, Span, SuggestedFix, suggest_closest};
use crate::lexer::{CONSTRUCT_KEYWORDS, HighlightSpan, Token, TokenKind, lex_dsl};

/// Hard recursion bound guarding against brace-bomb adversarial inputs (`NFR-DSL-05`).
pub const MAX_PARSE_DEPTH: usize = 64;

const TOP_DECL_NAMES: &[&str] = &[
    "import",
    "tokens",
    "theme",
    "component",
    "screen",
    "navigation",
    "context",
    "journey",
    "test",
];

/// Complete output of parsing a `.vuxdsl` source buffer.
#[derive(Debug, Clone)]
pub struct ParseOutput {
    pub doc: DslDocument,
    pub tokens: Vec<Token>,
    pub highlights: Vec<HighlightSpan>,
    pub diagnostics: Vec<DslDiagnostic>,
}

/// Lexes and parses `source` into an AST + syntax highlights + actionable diagnostics.
pub fn parse_dsl(source: &str) -> ParseOutput {
    let lex = lex_dsl(source);
    let mut parser = Parser {
        tokens: &lex.tokens,
        pos: 0,
        depth: 0,
        expr_ops: 0,
        expr_nesting: 0,
        expr_ops_overflowed: false,
        diagnostics: lex.diagnostics,
    };
    let doc = parser.parse_document();
    let diagnostics = parser.diagnostics;
    ParseOutput {
        doc,
        tokens: lex.tokens,
        highlights: lex.highlights,
        diagnostics,
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    depth: usize,
    expr_ops: usize,
    expr_nesting: usize,
    expr_ops_overflowed: bool,
    diagnostics: Vec<DslDiagnostic>,
}

impl<'a> Parser<'a> {
    #[inline]
    fn cur(&self) -> &'a Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("lexer emits Eof"))
    }

    #[inline]
    fn peek(&self, offset: usize) -> &'a Token {
        self.tokens
            .get(self.pos.saturating_add(offset))
            .unwrap_or_else(|| self.tokens.last().expect("lexer emits Eof"))
    }

    #[inline]
    fn at_eof(&self) -> bool {
        matches!(self.cur().kind, TokenKind::Eof)
    }

    #[inline]
    fn bump(&mut self) -> &'a Token {
        let t = self.cur();
        if !matches!(t.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        t
    }

    #[inline]
    fn prev_span(&self) -> Span {
        if self.pos > 0 {
            self.tokens
                .get(self.pos - 1)
                .map(|t| t.span)
                .unwrap_or_else(|| self.cur().span)
        } else {
            self.cur().span
        }
    }

    fn is_ident(&self, kw: &str) -> bool {
        matches!(&self.cur().kind, TokenKind::Ident(s) if s == kw)
    }

    fn eat_ident(&mut self, kw: &str) -> bool {
        if self.is_ident(kw) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eat_kind(&mut self, check: impl Fn(&TokenKind) -> bool) -> bool {
        if check(&self.cur().kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect_ident_name(&mut self, role: &str) -> (String, Span) {
        match &self.cur().kind {
            TokenKind::Ident(s) => {
                let sp = self.cur().span;
                let out = s.clone();
                self.bump();
                (out, sp)
            }
            TokenKind::Str(s) => {
                let sp = self.cur().span;
                let out = s.clone();
                self.bump();
                (out, sp)
            }
            _ => {
                let sp = self.cur().span;
                self.diagnostics.push(DslDiagnostic::error(
                    "VUX-SYN-001",
                    sp,
                    format!("Expected {} identifier, found `{}`.", role, self.cur().raw),
                    format!("Provide a valid identifier name for this {} (e.g., `main_{}`).", role, role),
                    Some(SuggestedFix::single(
                        format!("Insert placeholder identifier `unnamed_{}`", role),
                        sp.byte_start,
                        sp.byte_start,
                        format!("unnamed_{} ", role),
                    )),
                ));
                (format!("unnamed_{}", role), sp)
            }
        }
    }

    fn expect_lbrace(&mut self, context: &str) -> bool {
        if matches!(self.cur().kind, TokenKind::LBrace) {
            self.bump();
            true
        } else {
            let sp = self.cur().span;
            self.diagnostics.push(DslDiagnostic::error(
                "VUX-SYN-002",
                sp,
                format!("Expected `{{` to open {} block.", context),
                format!("Wrap the body of `{}` in curly braces `{{ ... }}`.", context),
                Some(SuggestedFix::single(
                    "Insert `{`",
                    sp.byte_start,
                    sp.byte_start,
                    "{ ",
                )),
            ));
            false
        }
    }

    fn expect_rbrace(&mut self, open_span: Span, context: &str) {
        if matches!(self.cur().kind, TokenKind::RBrace) {
            self.bump();
        } else {
            let sp = self.cur().span;
            self.diagnostics.push(DslDiagnostic::error(
                "VUX-SYN-003",
                sp,
                format!(
                    "Unclosed `{}` block (opened at L{}:C{}): expected `}}`.",
                    context, open_span.line, open_span.col
                ),
                "Add a matching closing `}` to terminate the block cleanly.",
                Some(SuggestedFix::single(
                    "Insert closing `}`",
                    sp.byte_start,
                    sp.byte_start,
                    "\n}\n",
                )),
            ));
        }
    }

    fn skip_semicolons_and_commas(&mut self) {
        while matches!(self.cur().kind, TokenKind::Semicolon | TokenKind::Comma) {
            self.bump();
        }
    }

    fn enter_depth(&mut self, span: Span) -> bool {
        if self.depth >= MAX_PARSE_DEPTH {
            self.diagnostics.push(DslDiagnostic::error(
                "VUX-SYN-099",
                span,
                format!("Maximum nesting depth ({}) exceeded.", MAX_PARSE_DEPTH),
                "Extract deeply nested subtrees into named `component` definitions to keep hierarchy flat and fast.",
                None,
            ));
            return false;
        }
        self.depth += 1;
        true
    }

    fn leave_depth(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Consumes tokens linearly until the matching closing delimiter (`)`, `]`, or `}`)
    /// so over-depth recovery never leaves unconsumed nested delimiters behind.
    fn skip_balanced_delim(&mut self, open: &TokenKind, close: &TokenKind) {
        let same_kind = |a: &TokenKind, b: &TokenKind| {
            core::mem::discriminant(a) == core::mem::discriminant(b)
        };
        let mut nest = 1usize;
        while !self.at_eof() && nest > 0 {
            if same_kind(&self.cur().kind, open) {
                nest += 1;
            } else if same_kind(&self.cur().kind, close) {
                nest -= 1;
            }
            self.bump();
        }
    }

    // ------------------------------------------------------------------------
    // Document & Top-Level Declarations
    // ------------------------------------------------------------------------

    fn parse_document(&mut self) -> DslDocument {
        let mut doc = DslDocument::default();
        while !self.at_eof() {
            self.skip_semicolons_and_commas();
            if self.at_eof() {
                break;
            }
            let start_pos = self.pos;
            if let TokenKind::Ident(kw) = &self.cur().kind {
                match kw.as_str() {
                    "import" => {
                        if let Some(imp) = self.parse_import() {
                            doc.imports.push(imp);
                        }
                    }
                    "tokens" => doc.tokens.push(self.parse_tokens()),
                    "theme" => doc.themes.push(self.parse_theme()),
                    "component" => doc.components.push(self.parse_component()),
                    "screen" => doc.screens.push(self.parse_screen()),
                    "navigation" => doc.navigations.push(self.parse_navigation()),
                    "context" => doc.contexts.push(self.parse_context()),
                    "journey" => doc.journeys.push(self.parse_journey(true)),
                    "test" => doc.journeys.push(self.parse_journey(false)),
                    other => {
                        let sp = self.cur().span;
                        let suggestion = suggest_closest(other, TOP_DECL_NAMES, 3);
                        let (tip, fix) = if let Some(s) = suggestion {
                            (
                                format!("Top-level declarations start with `screen`, `tokens`, `theme`, `component`, `navigation`, `context`, `journey`, or `test`. Did you mean `{}`?", s),
                                Some(SuggestedFix::single(
                                    format!("Replace `{}` with `{}`", other, s),
                                    sp.byte_start,
                                    sp.byte_end,
                                    s,
                                )),
                            )
                        } else {
                            (
                                String::from("Valid top-level declarations: `screen`, `tokens`, `theme`, `component`, `navigation`, `context`, `journey`, `test`."),
                                None,
                            )
                        };
                        self.diagnostics.push(DslDiagnostic::error(
                            "VUX-SYN-010",
                            sp,
                            format!("Unknown top-level declaration `{}`.", other),
                            tip,
                            fix,
                        ));
                        self.recover_to_top_level();
                    }
                }
            } else {
                let sp = self.cur().span;
                let raw = self.cur().raw.clone();
                self.diagnostics.push(DslDiagnostic::error(
                    "VUX-SYN-011",
                    sp,
                    format!("Unexpected token `{}` at top level.", raw),
                    "Remove stray punctuation or start a declaration with `screen`, `tokens`, `theme`, `component`, `navigation`, `context`, `journey`, or `test`.",
                    Some(SuggestedFix::single(
                        format!("Remove unexpected `{}`", raw),
                        sp.byte_start,
                        sp.byte_end,
                        "",
                    )),
                ));
                self.bump();
            }
            if self.pos == start_pos && !self.at_eof() {
                self.bump();
            }
        }
        doc
    }

    fn recover_to_top_level(&mut self) {
        self.bump();
        let mut brace_bal = 0usize;
        while !self.at_eof() {
            match &self.cur().kind {
                TokenKind::LBrace => {
                    brace_bal += 1;
                    self.bump();
                }
                TokenKind::RBrace => {
                    self.bump();
                    if brace_bal > 0 {
                        brace_bal -= 1;
                        if brace_bal == 0 {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                TokenKind::Ident(s) if brace_bal == 0 && TOP_DECL_NAMES.contains(&s.as_str()) => {
                    break;
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn parse_import(&mut self) -> Option<ImportDecl> {
        let start = self.bump().span;
        let path_tok = self.cur();
        match &path_tok.kind {
            TokenKind::Str(p) => {
                let path = p.clone();
                let path_span = path_tok.span;
                self.bump();
                let _ = self.eat_kind(|k| matches!(k, TokenKind::Semicolon));
                Some(ImportDecl {
                    path,
                    path_span,
                    span: start.merge(self.prev_span()),
                })
            }
            _ => {
                let sp = path_tok.span;
                self.diagnostics.push(DslDiagnostic::error(
                    "VUX-SYN-013",
                    sp,
                    format!("Expected quoted module path after `import`, found `{}`.", path_tok.raw),
                    "Import another `.vuxdsl` file using `import \"components/buttons.vuxdsl\"`.",
                    Some(SuggestedFix::single(
                        "Insert module path placeholder",
                        sp.byte_start,
                        sp.byte_start,
                        "\"module.vuxdsl\" ",
                    )),
                ));
                None
            }
        }
    }

    fn parse_tokens(&mut self) -> TokensDecl {
        let start = self.bump().span;
        let (name, _) = self.expect_ident_name("tokens");
        let open = self.cur().span;
        let mut entries = Vec::new();
        let mut modes = Vec::new();
        if self.expect_lbrace("tokens") && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                if self.is_ident("mode") {
                    let m_start = self.bump().span;
                    let (m_name, _) = self.expect_ident_name("mode");
                    let m_open = self.cur().span;
                    let mut m_entries = Vec::new();
                    if self.expect_lbrace("mode") && self.enter_depth(m_open) {
                        while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                            self.skip_semicolons_and_commas();
                            if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                                break;
                            }
                            if let Some(p) = self.try_parse_prop_assign() {
                                m_entries.push(p);
                            } else {
                                self.bump();
                            }
                        }
                        self.leave_depth();
                        self.expect_rbrace(m_open, "mode");
                    }
                    modes.push(TokenModeDecl {
                        name: m_name,
                        entries: m_entries,
                        span: m_start.merge(self.cur().span),
                    });
                } else if let Some(p) = self.try_parse_prop_assign() {
                    entries.push(p);
                } else {
                    let sp = self.cur().span;
                    self.diagnostics.push(DslDiagnostic::error(
                        "VUX-SYN-012",
                        sp,
                        format!("Expected token entry `name: value` or `mode`, found `{}`.", self.cur().raw),
                        "Declare tokens using `key: value`, e.g. `primary: oklch(0.62, 0.19, 250, 1.0)`.",
                        None,
                    ));
                    self.bump();
                }
            }
            self.leave_depth();
            self.expect_rbrace(open, "tokens");
        }
        TokensDecl {
            name,
            entries,
            modes,
            span: start.merge(self.cur().span),
        }
    }

    fn parse_theme(&mut self) -> ThemeDecl {
        let start = self.bump().span;
        let (name, _) = self.expect_ident_name("theme");
        let mut extends = None;
        if self.eat_ident("extends") {
            let (base, _) = self.expect_ident_name("base_theme");
            extends = Some(base);
        }
        let open = self.cur().span;
        let mut props = Vec::new();
        if self.expect_lbrace("theme") && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                if let Some(p) = self.try_parse_prop_assign() {
                    props.push(p);
                } else {
                    self.bump();
                }
            }
            self.leave_depth();
            self.expect_rbrace(open, "theme");
        }
        ThemeDecl {
            name,
            extends,
            props,
            span: start.merge(self.cur().span),
        }
    }

    fn parse_component(&mut self) -> ComponentDecl {
        let start = self.bump().span;
        let (name, _) = self.expect_ident_name("component");
        let mut params = Vec::new();
        if matches!(self.cur().kind, TokenKind::LParen) {
            self.bump();
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RParen) {
                let (pname, pspan) = self.expect_ident_name("parameter");
                let mut type_name = None;
                let mut default = None;
                if matches!(self.cur().kind, TokenKind::Colon) {
                    self.bump();
                    let is_type_annotation = matches!(
                        &self.cur().kind,
                        TokenKind::Ident(s) if !matches!(s.as_str(), "true" | "false" | "null")
                    ) && matches!(
                        self.peek(1).kind,
                        TokenKind::Eq | TokenKind::Comma | TokenKind::RParen
                    );
                    if is_type_annotation {
                        let (tn, _) = self.expect_ident_name("type");
                        type_name = Some(tn);
                    } else {
                        // Shorthand default syntax `count: 0`, `checked: true`, `fill: oklch(...)`
                        default = Some(self.parse_expr());
                    }
                }
                if matches!(self.cur().kind, TokenKind::Eq) {
                    self.bump();
                    default = Some(self.parse_expr());
                }
                params.push(ComponentParam {
                    name: pname,
                    type_name,
                    default,
                    span: pspan,
                });
                if !self.eat_kind(|k| matches!(k, TokenKind::Comma)) {
                    break;
                }
            }
            let _ = self.eat_kind(|k| matches!(k, TokenKind::RParen));
        }
        let open = self.cur().span;
        let mut props = Vec::new();
        let mut children = Vec::new();
        let mut variants = Vec::new();
        let mut events = Vec::new();
        let mut context_menu = Vec::new();
        let mut provides = Vec::new();

        if self.expect_lbrace("component") && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                let save = self.pos;
                if self.is_ident("variant") {
                    variants.push(self.parse_variant());
                } else if self.is_ident("on") {
                    events.push(self.parse_event_handler());
                } else if self.is_ident("context_menu") {
                    context_menu.extend(self.parse_context_menu_block());
                } else if self.is_ident("provide") {
                    if let Some(pr) = self.parse_provide_stmt() {
                        provides.push(pr);
                    }
                } else if self.is_prop_assign_ahead() {
                    if let Some(p) = self.try_parse_prop_assign() {
                        props.push(p);
                    }
                } else {
                    children.push(self.parse_node());
                }
                if self.pos == save && !self.at_eof() {
                    self.bump();
                }
            }
            self.leave_depth();
            self.expect_rbrace(open, "component");
        }
        ComponentDecl {
            name,
            params,
            props,
            children,
            variants,
            events,
            context_menu,
            provides,
            span: start.merge(self.cur().span),
        }
    }

    fn parse_variant(&mut self) -> VariantDecl {
        let start = self.bump().span;
        let (first, first_sp) = self.expect_ident_name("variant_prop");
        let (prop, value) = if self.eat_kind(|k| matches!(k, TokenKind::Eq | TokenKind::Colon)) {
            (first, self.parse_expr())
        } else {
            (
                String::from("variant"),
                Expr::Literal(DslValue::Text(first), first_sp),
            )
        };
        let open = self.cur().span;
        let mut props = Vec::new();
        if self.expect_lbrace("variant") && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                if let Some(p) = self.try_parse_prop_assign() {
                    props.push(p);
                } else {
                    self.bump();
                }
            }
            self.leave_depth();
            self.expect_rbrace(open, "variant");
        }
        VariantDecl {
            prop,
            value,
            props,
            span: start.merge(self.cur().span),
        }
    }

    fn parse_screen(&mut self) -> ScreenDecl {
        let start = self.bump().span;
        let (id, _) = self.expect_ident_name("screen");
        let mut header_props = Vec::new();
        while !self.at_eof() && !matches!(self.cur().kind, TokenKind::LBrace | TokenKind::RBrace) {
            if self.is_prop_assign_ahead() {
                if let Some(p) = self.try_parse_prop_assign() {
                    header_props.push(p);
                }
            } else {
                break;
            }
        }
        let open = self.cur().span;
        let mut props = Vec::new();
        let mut children = Vec::new();
        let mut events = Vec::new();
        let mut context_menu = Vec::new();
        let mut provides = Vec::new();
        let mut states = Vec::new();
        let mut body_open_span = None;
        let mut body_close_span = None;

        if self.expect_lbrace("screen") && self.enter_depth(open) {
            body_open_span = Some(open);
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                let save = self.pos;
                if self.is_ident("on") {
                    events.push(self.parse_event_handler());
                } else if self.is_ident("context_menu") {
                    context_menu.extend(self.parse_context_menu_block());
                } else if self.is_ident("provide") {
                    if let Some(pr) = self.parse_provide_stmt() {
                        provides.push(pr);
                    }
                } else if self.is_ident("state") {
                    states.push(self.parse_state_block());
                } else if self.is_prop_assign_ahead() {
                    if let Some(p) = self.try_parse_prop_assign() {
                        props.push(p);
                    }
                } else {
                    children.push(self.parse_node());
                }
                if self.pos == save && !self.at_eof() {
                    self.bump();
                }
            }
            self.leave_depth();
            if matches!(self.cur().kind, TokenKind::RBrace) {
                body_close_span = Some(self.cur().span);
            }
            self.expect_rbrace(open, "screen");
        }
        ScreenDecl {
            id,
            header_props,
            props,
            children,
            events,
            context_menu,
            provides,
            states,
            body_open_span,
            body_close_span,
            span: start.merge(self.prev_span()),
        }
    }

    fn parse_node(&mut self) -> NodeDecl {
        let (kind, kind_span) = self.expect_ident_name("construct");
        let mut id = None;
        let mut classes = Vec::new();
        let mut label = None;
        let mut label_span = None;
        let mut call_args = Vec::new();
        let mut props = Vec::new();
        let mut children = Vec::new();
        let mut events = Vec::new();
        let mut context_menu = Vec::new();
        let mut provides = Vec::new();
        let mut states = Vec::new();
        let mut animations = Vec::new();
        let mut salt_rows = Vec::new();
        let mut body_open_span = None;
        let mut body_close_span = None;

        // Optional inline header: `#id`, `.class1`, `.class2`, `"label"`, `(args)`, inline `key: val`
        loop {
            match &self.cur().kind {
                TokenKind::HashId(h) => {
                    id = Some(h.clone());
                    self.bump();
                }
                TokenKind::DotClass(c) => {
                    classes.push(c.clone());
                    self.bump();
                }
                TokenKind::Str(s) if label.is_none() => {
                    label = Some(s.clone());
                    label_span = Some(self.cur().span);
                    self.bump();
                }
                TokenKind::DollarRef(tok) if label.is_none() => {
                    let sp = self.cur().span;
                    props.push(PropAssign {
                        key: String::from("text"),
                        key_span: sp,
                        value: Expr::TokenRef(tok.clone(), sp),
                        span: sp,
                    });
                    self.bump();
                }
                TokenKind::LParen if call_args.is_empty() => {
                    self.bump();
                    while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RParen) {
                        if self.is_prop_assign_ahead() {
                            if let Some(p) = self.try_parse_prop_assign() {
                                props.push(p);
                            }
                        } else {
                            call_args.push(self.parse_expr());
                        }
                        if !self.eat_kind(|k| matches!(k, TokenKind::Comma)) {
                            break;
                        }
                    }
                    let _ = self.eat_kind(|k| matches!(k, TokenKind::RParen));
                }
                _ if self.is_prop_assign_ahead() => {
                    if let Some(p) = self.try_parse_prop_assign() {
                        props.push(p);
                    }
                }
                TokenKind::Ident(_)
                    if matches!(kind.as_str(), "splat_view" | "data_splat")
                        && call_args.is_empty()
                        && matches!(self.peek(1).kind, TokenKind::LParen) =>
                {
                    call_args.push(self.parse_expr());
                }
                _ => break,
            }
        }

        // Optional `{ ... }` body (or PlantUML `salt { ... }` body)
        if matches!(self.cur().kind, TokenKind::LBrace) {
            let open = self.bump().span;
            body_open_span = Some(open);
            if self.enter_depth(open) {
                if kind == "salt" {
                    salt_rows = self.parse_salt_body();
                } else {
                    while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                        self.skip_semicolons_and_commas();
                        if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                            break;
                        }
                        let save = self.pos;
                        if self.is_ident("on") {
                            events.push(self.parse_event_handler());
                        } else if self.is_ident("context_menu") {
                            context_menu.extend(self.parse_context_menu_block());
                        } else if self.is_ident("provide") {
                            if let Some(pr) = self.parse_provide_stmt() {
                                provides.push(pr);
                            }
                        } else if self.is_ident("state") {
                            states.push(self.parse_state_block());
                        } else if self.is_ident("animate") {
                            animations.push(self.parse_animate_block());
                        } else if self.is_prop_assign_ahead() {
                            if let Some(p) = self.try_parse_prop_assign() {
                                props.push(p);
                            }
                        } else if matches!(self.cur().kind, TokenKind::Ident(_)) {
                            children.push(self.parse_node());
                        } else {
                            let sp = self.cur().span;
                            let raw = self.cur().raw.clone();
                            self.diagnostics.push(DslDiagnostic::error(
                                "VUX-SYN-020",
                                sp,
                                format!("Unexpected token `{}` inside `{}`.", raw, kind),
                                "Use `property: value` assignments or nested constructs like `button`, `text`, `row`, `col`, `rect`.",
                                Some(SuggestedFix::single(
                                    format!("Remove `{}`", raw),
                                    sp.byte_start,
                                    sp.byte_end,
                                    "",
                                )),
                            ));
                            self.bump();
                        }
                        if self.pos == save && !self.at_eof() {
                            self.bump();
                        }
                    }
                }
                self.leave_depth();
                if matches!(self.cur().kind, TokenKind::RBrace) {
                    body_close_span = Some(self.cur().span);
                }
                self.expect_rbrace(open, &kind);
            }
        }

        NodeDecl {
            kind,
            kind_span,
            id,
            classes,
            label,
            label_span,
            call_args,
            props,
            children,
            events,
            context_menu,
            provides,
            states,
            animations,
            salt_rows,
            body_open_span,
            body_close_span,
            span: kind_span.merge(self.prev_span()),
        }
    }

    /// Parses PlantUML Salt wireframe shorthand rows separated by `;` (or line breaks) and `|` columns.
    fn parse_salt_body(&mut self) -> Vec<Vec<SaltCell>> {
        let mut rows: Vec<Vec<SaltCell>> = Vec::new();
        let mut cur_row: Vec<SaltCell> = Vec::new();
        let mut prev_line = self.cur().span.line;

        while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
            if matches!(self.cur().kind, TokenKind::Semicolon) {
                self.bump();
                if !cur_row.is_empty() {
                    rows.push(cur_row);
                    cur_row = Vec::new();
                }
                prev_line = self.cur().span.line;
                continue;
            }
            if self.cur().span.line > prev_line && !cur_row.is_empty() {
                rows.push(cur_row);
                cur_row = Vec::new();
            }
            prev_line = self.cur().span.line;

            if matches!(self.cur().kind, TokenKind::Pipe) {
                self.bump();
                continue;
            }

            // `[Button]` or `[X] Checkbox` or `[ ] Checkbox`
            if matches!(self.cur().kind, TokenKind::LBracket) {
                self.bump();
                let mut inner = String::new();
                while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBracket | TokenKind::RBrace) {
                    if !inner.is_empty() {
                        inner.push(' ');
                    }
                    inner.push_str(&self.cur().raw);
                    self.bump();
                }
                let _ = self.eat_kind(|k| matches!(k, TokenKind::RBracket));
                let trimmed = inner.trim();
                if trimmed.eq_ignore_ascii_case("x") || trimmed.is_empty() {
                    let checked = trimmed.eq_ignore_ascii_case("x");
                    let mut lbl = String::new();
                    while !self.at_eof()
                        && !matches!(
                            self.cur().kind,
                            TokenKind::Pipe | TokenKind::Semicolon | TokenKind::RBrace
                        )
                        && self.cur().span.line == prev_line
                    {
                        if !lbl.is_empty() {
                            lbl.push(' ');
                        }
                        if let TokenKind::Str(s) = &self.cur().kind {
                            lbl.push_str(s);
                        } else {
                            lbl.push_str(&self.cur().raw);
                        }
                        self.bump();
                    }
                    cur_row.push(SaltCell::Checkbox {
                        label: if lbl.is_empty() {
                            String::from("Option")
                        } else {
                            lbl
                        },
                        checked,
                    });
                } else {
                    cur_row.push(SaltCell::Button(String::from(trimmed)));
                }
                continue;
            }

            // `(X) Radio` or `( ) Radio`
            if matches!(self.cur().kind, TokenKind::LParen) {
                self.bump();
                let mut inner = String::new();
                while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RParen | TokenKind::RBrace) {
                    inner.push_str(&self.cur().raw);
                    self.bump();
                }
                let _ = self.eat_kind(|k| matches!(k, TokenKind::RParen));
                let selected = inner.trim().eq_ignore_ascii_case("x");
                let mut lbl = String::new();
                while !self.at_eof()
                    && !matches!(
                        self.cur().kind,
                        TokenKind::Pipe | TokenKind::Semicolon | TokenKind::RBrace
                    )
                    && self.cur().span.line == prev_line
                {
                    if !lbl.is_empty() {
                        lbl.push(' ');
                    }
                    if let TokenKind::Str(s) = &self.cur().kind {
                        lbl.push_str(s);
                    } else {
                        lbl.push_str(&self.cur().raw);
                    }
                    self.bump();
                }
                cur_row.push(SaltCell::Radio {
                    label: if lbl.is_empty() {
                        String::from("Choice")
                    } else {
                        lbl
                    },
                    selected,
                });
                continue;
            }

            // `"Input placeholder"`
            if let TokenKind::Str(s) = &self.cur().kind {
                cur_row.push(SaltCell::Input(s.clone()));
                self.bump();
                continue;
            }

            // `---` separator
            if matches!(self.cur().kind, TokenKind::Minus) {
                while matches!(self.cur().kind, TokenKind::Minus) {
                    self.bump();
                }
                cur_row.push(SaltCell::Separator);
                continue;
            }

            // Plain text cell up to `|` / `;` / newline / `}`
            let mut txt = String::new();
            while !self.at_eof()
                && !matches!(
                    self.cur().kind,
                    TokenKind::Pipe | TokenKind::Semicolon | TokenKind::RBrace | TokenKind::LBracket | TokenKind::LParen
                )
                && self.cur().span.line == prev_line
            {
                if !txt.is_empty() {
                    txt.push(' ');
                }
                txt.push_str(&self.cur().raw);
                self.bump();
            }
            if !txt.is_empty() {
                cur_row.push(SaltCell::Text(txt));
            } else {
                self.bump();
            }
        }
        if !cur_row.is_empty() {
            rows.push(cur_row);
        }
        rows
    }

    fn parse_state_block(&mut self) -> StateBlockDef {
        let start = self.bump().span;
        let (name, _) = self.expect_ident_name("state");
        let open = self.cur().span;
        let mut props = Vec::new();
        if self.expect_lbrace("state") && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                if let Some(p) = self.try_parse_prop_assign() {
                    props.push(p);
                } else {
                    self.bump();
                }
            }
            self.leave_depth();
            self.expect_rbrace(open, "state");
        }
        StateBlockDef {
            name,
            props,
            span: start.merge(self.cur().span),
        }
    }

    fn parse_animate_block(&mut self) -> AnimateTrackDef {
        let start = self.bump().span;
        let (channel, _) = self.expect_ident_name("animation_channel");
        let open = self.cur().span;
        let mut samples = Vec::new();
        if self.expect_lbrace("animate") && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                let t_s = match &self.cur().kind {
                    TokenKind::Number { value, unit } => {
                        let v = *value;
                        let factor = match unit.as_deref() {
                            Some("ms") => 0.001,
                            _ => 1.0,
                        };
                        self.bump();
                        v * factor
                    }
                    _ => {
                        self.bump();
                        continue;
                    }
                };
                let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
                let val_expr = self.parse_expr();
                let val = match val_expr {
                    Expr::Literal(DslValue::Number(n), _) => n,
                    Expr::Unary {
                        op: UnOp::Neg,
                        expr,
                        ..
                    } => match *expr {
                        Expr::Literal(DslValue::Number(n), _) => -n,
                        _ => 0.0,
                    },
                    _ => 0.0,
                };
                let easing = if let TokenKind::Ident(e) = &self.cur().kind {
                    let s = e.clone();
                    self.bump();
                    s
                } else {
                    String::from("linear")
                };
                samples.push((t_s, val, easing));
            }
            self.leave_depth();
            self.expect_rbrace(open, "animate");
        }
        AnimateTrackDef {
            channel,
            samples,
            span: start.merge(self.cur().span),
        }
    }

    fn parse_provide_stmt(&mut self) -> Option<PropAssign> {
        let _kw = self.bump();
        self.try_parse_prop_assign()
    }

    fn parse_event_handler(&mut self) -> EventHandlerDef {
        let start = self.bump().span; // `on`
        let mut event_name = match &self.cur().kind {
            TokenKind::Ident(s) | TokenKind::Str(s) => {
                let out = s.clone();
                self.bump();
                out
            }
            _ => {
                let (n, _) = self.expect_ident_name("event");
                n
            }
        };
        // Support dotted event names like `nav.enter`, `cart.add`
        while matches!(self.cur().kind, TokenKind::Dot) {
            self.bump();
            if let TokenKind::Ident(part) = &self.cur().kind {
                event_name.push('.');
                event_name.push_str(part);
                self.bump();
            } else {
                break;
            }
        }
        let mut filter = None;
        if matches!(self.cur().kind, TokenKind::LParen) {
            self.bump();
            if let TokenKind::Str(s) | TokenKind::Ident(s) = &self.cur().kind {
                filter = Some(s.clone());
                self.bump();
            }
            let _ = self.eat_kind(|k| matches!(k, TokenKind::RParen));
        }
        let mut guard = None;
        if self.eat_ident("guard") || self.eat_ident("when") {
            let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
            guard = Some(self.parse_expr());
        }
        let mut actions = Vec::new();
        if matches!(self.cur().kind, TokenKind::LBrace) {
            let open = self.bump().span;
            if self.enter_depth(open) {
                while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                    self.skip_semicolons_and_commas();
                    if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                        break;
                    }
                    let save = self.pos;
                    if let Some(a) = self.parse_action_stmt() {
                        actions.push(a);
                    }
                    if self.pos == save && !self.at_eof() {
                        self.bump();
                    }
                }
                self.leave_depth();
                self.expect_rbrace(open, "event handler");
            }
        } else if let Some(a) = self.parse_action_stmt() {
            actions.push(a);
        }
        EventHandlerDef {
            event_name,
            filter,
            guard,
            actions,
            span: start.merge(self.cur().span),
        }
    }

    fn parse_action_stmt(&mut self) -> Option<ActionStmt> {
        let sp = self.cur().span;
        let name = match &self.cur().kind {
            TokenKind::Ident(s) => s.clone(),
            _ => return None,
        };
        self.bump();
        // Support natural reactive assignment syntax: `set count = $count + 1`, `set a.b = 2`, or `set $count = $count + 1`
        if name == "set" && !matches!(self.cur().kind, TokenKind::LParen) {
            if self.cur().span.line == sp.line {
                let save_pos = self.pos;
                let var_head = match &self.cur().kind {
                    TokenKind::Ident(v) | TokenKind::DollarRef(v) => Some(v.clone()),
                    _ => None,
                };
                if let Some(mut var) = var_head {
                    self.bump();
                    while self.cur().span.line == sp.line && matches!(self.cur().kind, TokenKind::Dot) {
                        self.bump();
                        if self.cur().span.line == sp.line
                            && let TokenKind::Ident(part) = &self.cur().kind
                        {
                            var.push('.');
                            var.push_str(part);
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    if self.cur().span.line == sp.line
                        && self.eat_kind(|k| matches!(k, TokenKind::Eq | TokenKind::Colon))
                    {
                        let val = self.parse_expr();
                        let end_sp = sp.merge(val.span());
                        return Some(ActionStmt::SetVar {
                            name: var,
                            value: val,
                            span: end_sp,
                        });
                    }
                    // Malformed same-line `set <var>` missing `=` or `:` -> diagnose without swallowing next line!
                    let bad_sp = sp.merge(self.cur().span);
                    self.diagnostics.push(DslDiagnostic::error(
                        "VUX-SYN-033",
                        bad_sp,
                        format!("Malformed `set {var}` action: expected `=` or `:` before value expression."),
                        format!("Write `set {var} = <expr>` or `set(${var}, <expr>)`."),
                        None,
                    ));
                    // Restore to just after `set <var>` without consuming next line's tokens
                    let _ = save_pos;
                    return None;
                }
            }
            self.diagnostics.push(DslDiagnostic::error(
                "VUX-SYN-033",
                sp,
                String::from("Incomplete `set` action statement."),
                String::from("Write `set var = <expr>` or `set($var, <expr>)`."),
                None,
            ));
            return None;
        }
        let mut args = Vec::new();
        let mut named = Vec::new();
        if matches!(self.cur().kind, TokenKind::LParen) {
            self.bump();
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RParen) {
                if self.is_prop_assign_ahead() {
                    if let Some(p) = self.try_parse_prop_assign() {
                        named.push((p.key, p.value));
                    }
                } else {
                    args.push(self.parse_expr());
                }
                if !self.eat_kind(|k| matches!(k, TokenKind::Comma)) {
                    break;
                }
            }
            let _ = self.eat_kind(|k| matches!(k, TokenKind::RParen));
        }
        let end_sp = sp.merge(self.cur().span);
        let stmt = match name.as_str() {
            "emit" => {
                let ev = args
                    .first()
                    .and_then(|e| match e {
                        Expr::Literal(DslValue::Text(s), _) => Some(s.clone()),
                        Expr::IdentPath(p, _) => Some(p.join(".")),
                        _ => None,
                    })
                    .unwrap_or_else(|| String::from("custom"));
                ActionStmt::Emit {
                    event: ev,
                    payload: named,
                    span: end_sp,
                }
            }
            "navigate" => {
                let target = args
                    .first()
                    .and_then(|e| match e {
                        Expr::Literal(DslValue::Text(s), _) => Some(s.clone()),
                        Expr::IdentPath(p, _) => Some(p.join(".")),
                        _ => None,
                    })
                    .unwrap_or_default();
                ActionStmt::Navigate {
                    target,
                    span: end_sp,
                }
            }
            "back" => ActionStmt::NavigateBack { span: end_sp },
            "forward" => ActionStmt::NavigateForward { span: end_sp },
            "push_modal" => {
                let target = args
                    .first()
                    .and_then(|e| match e {
                        Expr::Literal(DslValue::Text(s), _) => Some(s.clone()),
                        Expr::IdentPath(p, _) => Some(p.join(".")),
                        _ => None,
                    })
                    .unwrap_or_default();
                ActionStmt::PushModal {
                    target,
                    span: end_sp,
                }
            }
            "pop_modal" => ActionStmt::PopModal { span: end_sp },
            "set" | "set_prop" => {
                if args.len() >= 2 {
                    match &args[0] {
                        Expr::TokenRef(var, _) => ActionStmt::SetVar {
                            name: var.clone(),
                            value: args[1].clone(),
                            span: end_sp,
                        },
                        Expr::IdentPath(p, _) => ActionStmt::SetProp {
                            selector: None,
                            prop: p.join("."),
                            value: args[1].clone(),
                            span: end_sp,
                        },
                        Expr::Literal(DslValue::Text(sel), _) if args.len() >= 3 => {
                            let prop = match &args[1] {
                                Expr::Literal(DslValue::Text(s), _) => s.clone(),
                                Expr::IdentPath(p, _) => p.join("."),
                                _ => String::from("text"),
                            };
                            ActionStmt::SetProp {
                                selector: Some(sel.clone()),
                                prop,
                                value: args[2].clone(),
                                span: end_sp,
                            }
                        }
                        _ => ActionStmt::CallCustom {
                            name,
                            args,
                            span: end_sp,
                        },
                    }
                } else {
                    ActionStmt::CallCustom {
                        name,
                        args,
                        span: end_sp,
                    }
                }
            }
            "add_class" => {
                let (sel, cls) = if args.len() >= 2 {
                    (expr_as_str(&args[0]), expr_as_str(&args[1]).unwrap_or_default())
                } else {
                    (None, args.first().and_then(expr_as_str).unwrap_or_default())
                };
                ActionStmt::AddClass {
                    selector: sel,
                    class_name: cls,
                    span: end_sp,
                }
            }
            "remove_class" => {
                let (sel, cls) = if args.len() >= 2 {
                    (expr_as_str(&args[0]), expr_as_str(&args[1]).unwrap_or_default())
                } else {
                    (None, args.first().and_then(expr_as_str).unwrap_or_default())
                };
                ActionStmt::RemoveClass {
                    selector: sel,
                    class_name: cls,
                    span: end_sp,
                }
            }
            "respond" => ActionStmt::RespondCorrelation {
                payload: named,
                span: end_sp,
            },
            _ => ActionStmt::CallCustom {
                name,
                args,
                span: end_sp,
            },
        };
        Some(stmt)
    }

    fn parse_context_menu_block(&mut self) -> Vec<ContextMenuItemDef> {
        let _kw = self.bump();
        let open = self.cur().span;
        let mut items = Vec::new();
        if self.expect_lbrace("context_menu") && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                let save = self.pos;
                if self.eat_ident("item") {
                    let sp = self.cur().span;
                    let (label, _) = self.expect_ident_name("menu_item_label");
                    let mut id = slugify(&label);
                    let mut icon = None;
                    let mut shortcut = None;
                    let mut when_guard = None;
                    let mut action = None;
                    loop {
                        if self.eat_ident("id") {
                            let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
                            let (v, _) = self.expect_ident_name("id");
                            id = v;
                        } else if self.eat_ident("icon") {
                            let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
                            let (v, _) = self.expect_ident_name("icon");
                            icon = Some(v);
                        } else if self.eat_ident("shortcut") {
                            let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
                            let (v, _) = self.expect_ident_name("shortcut");
                            shortcut = Some(v);
                        } else if self.eat_ident("when") || self.eat_ident("guard") {
                            let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
                            when_guard = Some(self.parse_expr());
                        } else if self.eat_ident("action") {
                            let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
                            action = self.parse_action_stmt();
                        } else {
                            break;
                        }
                    }
                    items.push(ContextMenuItemDef {
                        label,
                        id,
                        icon,
                        shortcut,
                        when_guard,
                        action,
                        span: sp.merge(self.cur().span),
                    });
                } else {
                    self.bump();
                }
                if self.pos == save && !self.at_eof() {
                    self.bump();
                }
            }
            self.leave_depth();
            self.expect_rbrace(open, "context_menu");
        }
        items
    }

    fn parse_context(&mut self) -> ContextDecl {
        let start = self.bump().span;
        let (scope_raw, scope_sp) = self.expect_ident_name("scope");
        let scope = match ScopeLevel::parse(&scope_raw) {
            Some(s) => s,
            None => {
                let valid = ["runtime", "application", "viewport", "group", "element"];
                let fix = suggest_closest(&scope_raw, &valid, 3).map(|s| {
                    SuggestedFix::single(
                        format!("Replace `{}` with `{}`", scope_raw, s),
                        scope_sp.byte_start,
                        scope_sp.byte_end,
                        s,
                    )
                });
                self.diagnostics.push(DslDiagnostic::error(
                    "VUX-SYN-030",
                    scope_sp,
                    format!("Unknown runtime scope `{}`.", scope_raw),
                    "Valid hierarchical scopes are: `runtime`, `application`, `viewport`, `group`, `element`.",
                    fix,
                ));
                ScopeLevel::Application
            }
        };
        let mut target = None;
        if self.is_ident("target") && matches!(self.peek(1).kind, TokenKind::Colon) {
            self.bump();
            self.bump();
            if let TokenKind::HashId(h) = &self.cur().kind {
                target = Some(h.clone());
                self.bump();
            } else {
                let (t, _) = self.expect_ident_name("target");
                target = Some(t);
            }
        } else if let TokenKind::Str(s) | TokenKind::Ident(s) | TokenKind::HashId(s) =
            &self.cur().kind
        {
            target = Some(s.clone());
            self.bump();
        }
        let open = self.cur().span;
        let mut provides = Vec::new();
        let mut events = Vec::new();
        let mut context_menu = Vec::new();
        if self.expect_lbrace("context") && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                let save = self.pos;
                if self.is_ident("provide") {
                    if let Some(p) = self.parse_provide_stmt() {
                        provides.push(p);
                    }
                } else if self.is_ident("on") {
                    events.push(self.parse_event_handler());
                } else if self.is_ident("context_menu") {
                    context_menu.extend(self.parse_context_menu_block());
                } else if self.is_prop_assign_ahead() {
                    if let Some(p) = self.try_parse_prop_assign() {
                        provides.push(p);
                    }
                } else {
                    self.bump();
                }
                if self.pos == save && !self.at_eof() {
                    self.bump();
                }
            }
            self.leave_depth();
            self.expect_rbrace(open, "context");
        }
        ContextDecl {
            scope,
            target,
            provides,
            events,
            context_menu,
            span: start.merge(self.cur().span),
        }
    }

    fn parse_navigation(&mut self) -> NavigationDecl {
        let start = self.bump().span;
        let id = if matches!(self.cur().kind, TokenKind::LBrace) || self.is_ident("initial") {
            String::from("main")
        } else {
            self.expect_ident_name("navigation").0
        };
        let mut initial_viewport = None;
        if self.eat_ident("initial") {
            let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
            let (init_name, _) = self.expect_ident_name("initial_viewport");
            initial_viewport = Some(init_name);
        }
        let open = self.cur().span;
        let mut viewports = Vec::new();
        let mut global_transitions = Vec::new();
        if self.expect_lbrace("navigation") && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                let save = self.pos;
                if self.is_ident("viewport") {
                    viewports.push(self.parse_viewport());
                } else if self.is_ident("on") || self.is_ident("any") {
                    if self.is_ident("any") {
                        self.bump();
                    }
                    // Support BOTH `any -> target on "trigger"` AND `on "trigger" -> target`!
                    if matches!(self.cur().kind, TokenKind::Arrow) {
                        let tr_start = self.bump().span;
                        let (mut target, _) = self.expect_ident_name("target_viewport");
                        if matches!(self.cur().kind, TokenKind::LParen) {
                            self.bump();
                            let _ = self.eat_kind(|k| matches!(k, TokenKind::RParen));
                            if target == "back" || target == "forward" {
                                target.push_str("()");
                            }
                        }
                        let _ = self.eat_ident("on");
                        let (trigger, _) = self.expect_ident_name("trigger");
                        let mut guard = None;
                        if self.eat_ident("guard") || self.eat_ident("when") {
                            let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
                            guard = Some(self.parse_expr());
                        }
                        global_transitions.push(NavTransitionDef {
                            trigger,
                            target,
                            guard,
                            actions: Vec::new(),
                            span: tr_start.merge(self.cur().span),
                        });
                    } else if let Some(tr) = self.parse_nav_transition() {
                        global_transitions.push(tr);
                    }
                } else if self.eat_ident("initial") {
                    let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
                    let (init_name, _) = self.expect_ident_name("initial_viewport");
                    initial_viewport = Some(init_name);
                } else {
                    let sp = self.cur().span;
                    self.diagnostics.push(DslDiagnostic::error(
                        "VUX-SYN-031",
                        sp,
                        format!("Expected `viewport` or `on` transition inside `navigation`, found `{}`.", self.cur().raw),
                        "Define navigable viewports with `viewport home title: \"Home\" screen: main { on \"next\" -> detail }`.",
                        None,
                    ));
                    self.bump();
                }
                if self.pos == save && !self.at_eof() {
                    self.bump();
                }
            }
            self.leave_depth();
            self.expect_rbrace(open, "navigation");
        }
        NavigationDecl {
            id,
            initial_viewport,
            viewports,
            global_transitions,
            span: start.merge(self.cur().span),
        }
    }

    fn parse_viewport(&mut self) -> ViewportDecl {
        let start = self.bump().span;
        let (id, _) = self.expect_ident_name("viewport");
        let mut header_props = Vec::new();
        while !self.at_eof() && !matches!(self.cur().kind, TokenKind::LBrace | TokenKind::RBrace) {
            if self.is_prop_assign_ahead() {
                if let Some(p) = self.try_parse_prop_assign() {
                    header_props.push(p);
                }
            } else {
                break;
            }
        }
        let open = self.cur().span;
        let mut props = Vec::new();
        let mut transitions = Vec::new();
        let mut context_menu = Vec::new();
        let mut provides = Vec::new();
        let mut on_enter = Vec::new();
        let mut on_leave = Vec::new();

        if matches!(self.cur().kind, TokenKind::LBrace) && self.expect_lbrace("viewport") && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                let save = self.pos;
                if self.is_ident("on_enter") || self.is_ident("on_leave") {
                    let is_enter = self.is_ident("on_enter");
                    self.bump();
                    let blk_open = self.cur().span;
                    if matches!(self.cur().kind, TokenKind::LBrace) {
                        self.bump();
                        if self.enter_depth(blk_open) {
                            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                                self.skip_semicolons_and_commas();
                                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                                    break;
                                }
                                let a_save = self.pos;
                                if let Some(a) = self.parse_action_stmt() {
                                    if is_enter {
                                        on_enter.push(a);
                                    } else {
                                        on_leave.push(a);
                                    }
                                }
                                if self.pos == a_save && !self.at_eof() {
                                    self.bump();
                                }
                            }
                            self.leave_depth();
                            self.expect_rbrace(blk_open, if is_enter { "on_enter" } else { "on_leave" });
                        }
                    } else if let Some(a) = self.parse_action_stmt() {
                        if is_enter {
                            on_enter.push(a);
                        } else {
                            on_leave.push(a);
                        }
                    }
                } else if self.is_ident("on") {
                    // Check `on enter { ... }` / `on leave { ... }` vs `on "trigger" -> target`
                    if matches!(&self.peek(1).kind, TokenKind::Ident(s) if s == "enter" || s == "leave")
                        && !matches!(self.peek(2).kind, TokenKind::Arrow)
                    {
                        let ev = self.parse_event_handler();
                        if ev.event_name == "enter" {
                            on_enter.extend(ev.actions);
                        } else {
                            on_leave.extend(ev.actions);
                        }
                    } else if let Some(tr) = self.parse_nav_transition() {
                        transitions.push(tr);
                    }
                } else if self.is_ident("context_menu") {
                    context_menu.extend(self.parse_context_menu_block());
                } else if self.is_ident("provide") {
                    if let Some(pr) = self.parse_provide_stmt() {
                        provides.push(pr);
                    }
                } else if self.is_prop_assign_ahead() {
                    if let Some(p) = self.try_parse_prop_assign() {
                        props.push(p);
                    }
                } else {
                    self.bump();
                }
                if self.pos == save && !self.at_eof() {
                    self.bump();
                }
            }
            self.leave_depth();
            self.expect_rbrace(open, "viewport");
        }
        ViewportDecl {
            id,
            header_props,
            props,
            transitions,
            context_menu,
            provides,
            on_enter,
            on_leave,
            span: start.merge(self.cur().span),
        }
    }

    fn parse_nav_transition(&mut self) -> Option<NavTransitionDef> {
        let start = self.cur().span;
        let _ = self.eat_ident("on");
        let (trigger, _) = self.expect_ident_name("trigger");
        if !self.eat_kind(|k| matches!(k, TokenKind::Arrow)) {
            let sp = self.cur().span;
            self.diagnostics.push(DslDiagnostic::error(
                "VUX-SYN-032",
                sp,
                format!("Expected `->` after navigation trigger `{}`.", trigger),
                "Write navigation transitions as `on \"trigger\" -> target_viewport` (or `-> back()`).",
                Some(SuggestedFix::single(
                    "Insert `-> `",
                    sp.byte_start,
                    sp.byte_start,
                    "-> ",
                )),
            ));
        }
        let (mut target, _) = self.expect_ident_name("target_viewport");
        if matches!(self.cur().kind, TokenKind::LParen) {
            self.bump();
            let _ = self.eat_kind(|k| matches!(k, TokenKind::RParen));
            if target == "back" || target == "forward" {
                target.push_str("()");
            }
        }
        let mut guard = None;
        if self.eat_ident("guard") || self.eat_ident("when") {
            let _ = self.eat_kind(|k| matches!(k, TokenKind::Colon));
            guard = Some(self.parse_expr());
        }
        let mut actions = Vec::new();
        if matches!(self.cur().kind, TokenKind::LBrace) {
            let open = self.bump().span;
            if self.enter_depth(open) {
                while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                    self.skip_semicolons_and_commas();
                    if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                        break;
                    }
                    if let Some(a) = self.parse_action_stmt() {
                        actions.push(a);
                    } else {
                        self.bump();
                    }
                }
                self.leave_depth();
                self.expect_rbrace(open, "transition actions");
            }
        }
        Some(NavTransitionDef {
            trigger,
            target,
            guard,
            actions,
            span: start.merge(self.cur().span),
        })
    }

    fn parse_journey(&mut self, is_journey: bool) -> JourneyDecl {
        let start = self.bump().span;
        let (name, _) = self.expect_ident_name(if is_journey { "journey" } else { "test" });
        let open = self.cur().span;
        let mut steps = Vec::new();
        if self.expect_lbrace(if is_journey { "journey" } else { "test" }) && self.enter_depth(open) {
            while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBrace) {
                self.skip_semicolons_and_commas();
                if matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
                    break;
                }
                let save = self.pos;
                let sp = self.cur().span;
                let (verb, _) = self.expect_ident_name("test_step");
                let mut args = Vec::new();
                let mut named_args = Vec::new();
                if matches!(self.cur().kind, TokenKind::LParen) {
                    self.bump();
                    while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RParen) {
                        if self.is_prop_assign_ahead() {
                            if let Some(p) = self.try_parse_prop_assign() {
                                named_args.push((p.key, p.value));
                            }
                        } else {
                            args.push(self.parse_expr());
                        }
                        if !self.eat_kind(|k| matches!(k, TokenKind::Comma)) {
                            break;
                        }
                    }
                    let _ = self.eat_kind(|k| matches!(k, TokenKind::RParen));
                } else if !self.at_eof()
                    && self.cur().span.line == sp.line
                    && !matches!(
                        self.cur().kind,
                        TokenKind::RBrace | TokenKind::Semicolon | TokenKind::Comma | TokenKind::Eof
                    )
                {
                    let bad_sp = self.cur().span;
                    self.diagnostics.push(DslDiagnostic::error(
                        "VUX-SYN-011",
                        bad_sp,
                        format!(
                            "Unexpected unparenthesized argument after test step `{}`.",
                            verb
                        ),
                        format!(
                            "Wrap step arguments in parentheses, e.g. `{}(\"#target\")`.",
                            verb
                        ),
                        None,
                    ));
                    while !self.at_eof()
                        && self.cur().span.line == sp.line
                        && !matches!(
                            self.cur().kind,
                            TokenKind::RBrace | TokenKind::Semicolon | TokenKind::Eof
                        )
                    {
                        self.bump();
                    }
                }
                steps.push(TestStep {
                    verb,
                    args,
                    named_args,
                    span: sp.merge(self.cur().span),
                });
                if self.pos == save && !self.at_eof() {
                    self.bump();
                }
            }
            self.leave_depth();
            self.expect_rbrace(open, if is_journey { "journey" } else { "test" });
        }
        JourneyDecl {
            name,
            is_journey,
            steps,
            span: start.merge(self.cur().span),
        }
    }

    // ------------------------------------------------------------------------
    // Property Assignments & Expressions
    // ------------------------------------------------------------------------

    fn is_prop_assign_ahead(&self) -> bool {
        matches!(&self.cur().kind, TokenKind::Ident(_))
            && matches!(self.peek(1).kind, TokenKind::Colon)
    }

    fn try_parse_prop_assign(&mut self) -> Option<PropAssign> {
        if !self.is_prop_assign_ahead() {
            return None;
        }
        let key_tok = self.bump();
        let key = match &key_tok.kind {
            TokenKind::Ident(s) => s.clone(),
            _ => return None,
        };
        let key_span = key_tok.span;
        self.bump(); // `:`
        let value = self.parse_expr();
        let span = key_span.merge(value.span());
        Some(PropAssign {
            key,
            key_span,
            value,
            span,
        })
    }

    fn try_consume_expr_op(&mut self, sp: Span) -> bool {
        if self.expr_ops < MAX_PARSE_DEPTH - 1 {
            self.expr_ops += 1;
            true
        } else {
            if !self.expr_ops_overflowed {
                self.expr_ops_overflowed = true;
                self.diagnostics.push(DslDiagnostic::error(
                    "VUX-SYN-099",
                    sp,
                    format!(
                        "Expression operator depth exceeded maximum limit ({}).",
                        MAX_PARSE_DEPTH - 1
                    ),
                    "Split long or deeply nested expression chains into named tokens or smaller sub-expressions.",
                    None,
                ));
            }
            false
        }
    }

    fn parse_expr(&mut self) -> Expr {
        let is_top = self.expr_nesting == 0;
        if is_top {
            self.expr_ops = 0;
            self.expr_ops_overflowed = false;
        }
        self.expr_nesting += 1;
        let out = self.parse_or();
        self.expr_nesting -= 1;
        out
    }

    fn parse_or(&mut self) -> Expr {
        let mut lhs = self.parse_and();
        while matches!(self.cur().kind, TokenKind::OrOr) {
            let op_sp = self.bump().span;
            let rhs = self.parse_and();
            if self.try_consume_expr_op(op_sp) {
                let sp = lhs.span().merge(rhs.span());
                lhs = Expr::Binary {
                    op: BinOp::Or,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    span: sp,
                };
            }
        }
        lhs
    }

    fn parse_and(&mut self) -> Expr {
        let mut lhs = self.parse_equality();
        while matches!(self.cur().kind, TokenKind::AndAnd) {
            let op_sp = self.bump().span;
            let rhs = self.parse_equality();
            if self.try_consume_expr_op(op_sp) {
                let sp = lhs.span().merge(rhs.span());
                lhs = Expr::Binary {
                    op: BinOp::And,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    span: sp,
                };
            }
        }
        lhs
    }

    fn parse_equality(&mut self) -> Expr {
        let mut lhs = self.parse_comparison();
        loop {
            let op = match self.cur().kind {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::NotEq => BinOp::NotEq,
                _ => break,
            };
            let op_sp = self.bump().span;
            let rhs = self.parse_comparison();
            if self.try_consume_expr_op(op_sp) {
                let sp = lhs.span().merge(rhs.span());
                lhs = Expr::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    span: sp,
                };
            }
        }
        lhs
    }

    fn parse_comparison(&mut self) -> Expr {
        let mut lhs = self.parse_additive();
        loop {
            let op = match self.cur().kind {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::LtEq => BinOp::LtEq,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::GtEq => BinOp::GtEq,
                _ => break,
            };
            let op_sp = self.bump().span;
            let rhs = self.parse_additive();
            if self.try_consume_expr_op(op_sp) {
                let sp = lhs.span().merge(rhs.span());
                lhs = Expr::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    span: sp,
                };
            }
        }
        lhs
    }

    fn parse_additive(&mut self) -> Expr {
        let mut lhs = self.parse_multiplicative();
        loop {
            let op = match self.cur().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            let op_sp = self.bump().span;
            let rhs = self.parse_multiplicative();
            if self.try_consume_expr_op(op_sp) {
                let sp = lhs.span().merge(rhs.span());
                lhs = Expr::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    span: sp,
                };
            }
        }
        lhs
    }

    fn parse_multiplicative(&mut self) -> Expr {
        let mut lhs = self.parse_unary();
        loop {
            let op = match self.cur().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                _ => break,
            };
            let op_sp = self.bump().span;
            let rhs = self.parse_unary();
            if self.try_consume_expr_op(op_sp) {
                let sp = lhs.span().merge(rhs.span());
                lhs = Expr::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    span: sp,
                };
            }
        }
        lhs
    }

    fn parse_unary(&mut self) -> Expr {
        let mut ops: Vec<(UnOp, Span)> = Vec::new();
        let mut overflowed = false;
        let first_sp = self.cur().span;
        while matches!(self.cur().kind, TokenKind::Minus | TokenKind::Bang) {
            let op = if matches!(self.cur().kind, TokenKind::Minus) {
                UnOp::Neg
            } else {
                UnOp::Not
            };
            let sp = self.bump().span;
            if self.try_consume_expr_op(sp) {
                ops.push((op, sp));
            } else {
                overflowed = true;
            }
        }
        let mut expr = self.parse_primary();
        if overflowed {
            return Expr::Literal(DslValue::Null, first_sp.merge(expr.span()));
        }
        for (op, sp) in ops.into_iter().rev() {
            let end = sp.merge(expr.span());
            expr = Expr::Unary {
                op,
                expr: Box::new(expr),
                span: end,
            };
        }
        expr
    }

    fn parse_primary(&mut self) -> Expr {
        let tok = self.cur();
        let sp = tok.span;
        match &tok.kind {
            TokenKind::Number { value, unit } => {
                let mut v = *value;
                if matches!(unit.as_deref(), Some("ms")) {
                    v *= 0.001;
                }
                self.bump();
                Expr::Literal(DslValue::Number(v), sp)
            }
            TokenKind::Dimensions(w, h) => {
                let (w, h) = (*w as f64, *h as f64);
                self.bump();
                Expr::Literal(DslValue::Vec2([w, h]), sp)
            }
            TokenKind::Str(s) => {
                let s = s.clone();
                self.bump();
                Expr::Literal(DslValue::Text(s), sp)
            }
            TokenKind::HexColor(hex) => {
                let hex = hex.clone();
                self.bump();
                if let Some(c) = parse_hex_color(&hex) {
                    Expr::Literal(DslValue::Color(c), sp)
                } else {
                    Expr::Literal(DslValue::Text(hex), sp)
                }
            }
            TokenKind::HashId(h) => {
                let s = format!("#{}", h);
                self.bump();
                Expr::Literal(DslValue::Text(s), sp)
            }
            TokenKind::DotClass(c) => {
                let s = format!(".{}", c);
                self.bump();
                Expr::Literal(DslValue::Text(s), sp)
            }
            TokenKind::DollarRef(r) => {
                let r = r.clone();
                self.bump();
                Expr::TokenRef(r, sp)
            }
            TokenKind::Ident(name) => {
                let name = name.clone();
                self.bump();
                if name == "true" {
                    return Expr::Literal(DslValue::Bool(true), sp);
                }
                if name == "false" {
                    return Expr::Literal(DslValue::Bool(false), sp);
                }
                if name == "null" {
                    return Expr::Literal(DslValue::Null, sp);
                }
                // Function call `name(...)`
                if matches!(self.cur().kind, TokenKind::LParen) {
                    self.bump();
                    let mut args = Vec::new();
                    let mut named_args = Vec::new();
                    let end = if self.enter_depth(sp) {
                        let _ = self.try_consume_expr_op(sp);
                        let child_base_ops = self.expr_ops;
                        let mut max_child_ops = child_base_ops;
                        while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RParen) {
                            self.expr_ops = child_base_ops;
                            if self.is_prop_assign_ahead() {
                                if let Some(p) = self.try_parse_prop_assign() {
                                    named_args.push((p.key, p.value));
                                }
                            } else {
                                args.push(self.parse_expr());
                            }
                            if self.expr_ops > max_child_ops {
                                max_child_ops = self.expr_ops;
                            }
                            if !self.eat_kind(|k| matches!(k, TokenKind::Comma)) {
                                break;
                            }
                        }
                        self.expr_ops = max_child_ops;
                        self.leave_depth();
                        let e = self.cur().span;
                        let _ = self.eat_kind(|k| matches!(k, TokenKind::RParen));
                        e
                    } else {
                        self.skip_balanced_delim(&TokenKind::LParen, &TokenKind::RParen);
                        self.cur().span
                    };
                    return Expr::Call {
                        name,
                        args,
                        named_args,
                        span: sp.merge(end),
                    };
                }
                // Dotted path `self.id`
                let mut parts = vec![name];
                let mut end = sp;
                while matches!(self.cur().kind, TokenKind::Dot) {
                    self.bump();
                    if let TokenKind::Ident(next) = &self.cur().kind {
                        end = self.cur().span;
                        parts.push(next.clone());
                        self.bump();
                    } else {
                        break;
                    }
                }
                Expr::IdentPath(parts, sp.merge(end))
            }
            TokenKind::LBracket => {
                self.bump();
                let mut items = Vec::new();
                let end = if self.enter_depth(sp) {
                    let _ = self.try_consume_expr_op(sp);
                    let child_base_ops = self.expr_ops;
                    let mut max_child_ops = child_base_ops;
                    while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RBracket) {
                        self.expr_ops = child_base_ops;
                        items.push(self.parse_expr());
                        if self.expr_ops > max_child_ops {
                            max_child_ops = self.expr_ops;
                        }
                        if !self.eat_kind(|k| matches!(k, TokenKind::Comma)) {
                            break;
                        }
                    }
                    self.expr_ops = max_child_ops;
                    self.leave_depth();
                    let e = self.cur().span;
                    let _ = self.eat_kind(|k| matches!(k, TokenKind::RBracket));
                    e
                } else {
                    self.skip_balanced_delim(&TokenKind::LBracket, &TokenKind::RBracket);
                    self.cur().span
                };
                Expr::List(items, sp.merge(end))
            }
            TokenKind::LParen => {
                self.bump();
                let mut items = Vec::new();
                let end = if self.enter_depth(sp) {
                    let _ = self.try_consume_expr_op(sp);
                    let child_base_ops = self.expr_ops;
                    let mut max_child_ops = child_base_ops;
                    while !self.at_eof() && !matches!(self.cur().kind, TokenKind::RParen) {
                        self.expr_ops = child_base_ops;
                        items.push(self.parse_expr());
                        if self.expr_ops > max_child_ops {
                            max_child_ops = self.expr_ops;
                        }
                        if !self.eat_kind(|k| matches!(k, TokenKind::Comma)) {
                            break;
                        }
                    }
                    self.expr_ops = max_child_ops;
                    self.leave_depth();
                    let e = self.cur().span;
                    let _ = self.eat_kind(|k| matches!(k, TokenKind::RParen));
                    e
                } else {
                    self.skip_balanced_delim(&TokenKind::LParen, &TokenKind::RParen);
                    self.cur().span
                };
                if items.len() == 1 {
                    items.remove(0)
                } else {
                    Expr::Tuple(items, sp.merge(end))
                }
            }
            _ => {
                self.diagnostics.push(DslDiagnostic::error(
                    "VUX-SYN-040",
                    sp,
                    format!("Expected value expression, found `{}`.", tok.raw),
                    "Provide a number, string, `oklch(...)` / `#hex` color, `$token`, or identifier.",
                    Some(SuggestedFix::single(
                        "Insert placeholder value `0`",
                        sp.byte_start,
                        sp.byte_start,
                        "0",
                    )),
                ));
                Expr::Literal(DslValue::Null, sp)
            }
        }
    }
}

fn expr_as_str(e: &Expr) -> Option<String> {
    match e {
        Expr::Literal(DslValue::Text(s), _) => Some(s.clone()),
        Expr::IdentPath(p, _) => Some(p.join(".")),
        _ => None,
    }
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    if out.is_empty() {
        String::from("item")
    } else {
        out
    }
}

/// Returns true if `kind` is a known built-in construct or container keyword.
#[inline]
pub fn is_builtin_construct(kind: &str) -> bool {
    CONSTRUCT_KEYWORDS.contains(&kind)
}
