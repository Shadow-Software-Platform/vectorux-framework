//! Span-Preserving Bidirectional `VUX-DSL` v2 <-> `VuxScreenGraph` AST Bridge (`VUX-SPEC-12` P1.2).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, strictly zero external dependencies.
//! - Edits source text via exact UTF-8 byte-span `TextEdit` splicing (`plan_ast_edit` / `apply_ast_edit`),
//!   preserving 100% of unchanged comments, blank lines, formatting, and `$token` references.
//! - Enforces provenance locks (`SourceOrigin`):
//!   - `$token` property bindings reject scalar overwrites (`DslDiagCode::TokenBindingProtected`)
//!     unless `detach_token: true` is passed explicitly.
//!   - PlantUML `salt { ... }` cells reject free layout moves/resizes (`DslDiagCode::SaltGridLayoutLocked`).
//!   - Internal children of expanded `component` bodies reject direct edits (`DslDiagCode::ComponentCallSiteLocked`).
//!   - Computed layout expressions reject direct scalar overwrites (`DslDiagCode::ComputedExprLocked`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use vux_math::{OklchColor, require_finite};

use crate::ast::{DslValue, Expr, NodeDecl, PropAssign, ScreenDecl, SourceOrigin, norm_zero};
use crate::compiler::{CompiledDslBundle, EntityBlueprint};
use crate::diagnostics::{DslDiagCode, Span, TextEdit};

/// High-level visual canvas / inspector edit operation lowered to span-preserving `TextEdit`s.
#[derive(Debug, Clone, PartialEq)]
pub enum AstEditOp {
    /// Update node `x` and `y` layout coordinates.
    Move { node_id: String, x: f64, y: f64 },
    /// Update node `w` and `h` (or `width` / `height`) dimensions.
    Resize { node_id: String, w: f64, h: f64 },
    /// Update node fill paint as an OKLCH literal; fails with `TokenBindingProtected` if
    /// currently bound to a `$token` unless `detach_token == true`.
    SetFillOklch {
        node_id: String,
        color: OklchColor,
        detach_token: bool,
    },
    /// Update container auto-layout `gap`.
    SetGap { node_id: String, gap: f64 },
    /// Update node inline label or `text` / `label` property.
    SetText { node_id: String, text: String },
    /// Update deterministic sibling lexicographic `order` (`fractional_order`).
    ReorderFractional {
        node_id: String,
        fractional_order: String,
    },
    /// Append a new child node inside `parent_id` (a `screen` ID or container `node_id`).
    AddNode {
        parent_id: String,
        kind: String,
        id: Option<String>,
        label: Option<String>,
        props: Vec<(String, String)>,
    },
    /// Delete an existing direct-span node cleanly without disturbing surrounding comments.
    DeleteNode { node_id: String },
}

/// Plans minimal, non-overlapping, span-preserving `TextEdit`s for `op` without mutating `source`.
pub fn plan_ast_edit(
    source: &str,
    bundle: &CompiledDslBundle,
    op: &AstEditOp,
) -> Result<Vec<TextEdit>, DslDiagCode> {
    match op {
        AstEditOp::Move { node_id, x, y } => {
            if require_finite(*x).is_err() || require_finite(*y).is_err() {
                return Err(DslDiagCode::InvalidEditPayload);
            }
            let (entity, ast_node) = resolve_editable_node(bundle, node_id)?;
            enforce_geometry_provenance(entity)?;
            let pairs: Vec<(&[&str], String)> = vec![
                (&["x"], format_scalar(*x)),
                (&["y"], format_scalar(*y)),
            ];
            plan_prop_updates(source, ast_node, &pairs, false)
        }
        AstEditOp::Resize { node_id, w, h } => {
            if require_finite(*w).is_err()
                || require_finite(*h).is_err()
                || *w <= 0.0
                || *h <= 0.0
            {
                return Err(DslDiagCode::InvalidEditPayload);
            }
            let (entity, ast_node) = resolve_editable_node(bundle, node_id)?;
            enforce_geometry_provenance(entity)?;
            let pairs: Vec<(&[&str], String)> = vec![
                (&["w", "width"], format_scalar(*w)),
                (&["h", "height"], format_scalar(*h)),
            ];
            plan_prop_updates(source, ast_node, &pairs, false)
        }
        AstEditOp::SetFillOklch {
            node_id,
            color,
            detach_token,
        } => {
            if color.require_finite().is_err() {
                return Err(DslDiagCode::InvalidEditPayload);
            }
            let (entity, ast_node) = resolve_editable_node(bundle, node_id)?;
            enforce_structural_provenance(entity)?;
            let color_str = format_oklch(*color);
            let pairs: Vec<(&[&str], String)> = vec![(&["fill", "bg", "background"], color_str)];
            plan_prop_updates(source, ast_node, &pairs, *detach_token)
        }
        AstEditOp::SetGap { node_id, gap } => {
            if require_finite(*gap).is_err() || *gap < 0.0 {
                return Err(DslDiagCode::InvalidEditPayload);
            }
            let (entity, ast_node) = resolve_editable_node(bundle, node_id)?;
            enforce_geometry_provenance(entity)?;
            let pairs: Vec<(&[&str], String)> = vec![(&["gap"], format_scalar(*gap))];
            plan_prop_updates(source, ast_node, &pairs, false)
        }
        AstEditOp::SetText { node_id, text } => {
            if text.bytes().any(|b| b == 0) {
                return Err(DslDiagCode::InvalidEditPayload);
            }
            let (entity, ast_node) = resolve_editable_node(bundle, node_id)?;
            enforce_structural_provenance(entity)?;
            let quoted = quote_dsl_str(text);
            if let Some(prop) = find_prop_any(&ast_node.props, &["text", "label"]) {
                check_prop_editable(prop, false)?;
                let sp = prop.value.span();
                return Ok(vec![TextEdit::new(sp.byte_start, sp.byte_end, quoted)]);
            }
            if let Some(lbl_sp) = ast_node.label_span {
                if let Some(ref cur_lbl) = ast_node.label
                    && cur_lbl.contains("{$")
                {
                    return Err(DslDiagCode::TokenBindingProtected);
                }
                return Ok(vec![TextEdit::new(lbl_sp.byte_start, lbl_sp.byte_end, quoted)]);
            }
            let pairs: Vec<(&[&str], String)> = vec![(&["text"], quoted)];
            plan_prop_updates(source, ast_node, &pairs, false)
        }
        AstEditOp::ReorderFractional {
            node_id,
            fractional_order,
        } => {
            if fractional_order.is_empty()
                || fractional_order.len() > 64
                || !fractional_order
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return Err(DslDiagCode::InvalidEditPayload);
            }
            let (entity, ast_node) = resolve_editable_node(bundle, node_id)?;
            enforce_geometry_provenance(entity)?;
            let pairs: Vec<(&[&str], String)> =
                vec![(&["order"], quote_dsl_str(fractional_order))];
            plan_prop_updates(source, ast_node, &pairs, false)
        }
        AstEditOp::AddNode {
            parent_id,
            kind,
            id,
            label,
            props,
        } => {
            if !is_valid_ident(kind) {
                return Err(DslDiagCode::InvalidEditPayload);
            }
            if let Some(nid) = id
                && !is_valid_ident(nid)
            {
                return Err(DslDiagCode::InvalidEditPayload);
            }
            for (k, _) in props {
                if !is_valid_ident(k) {
                    return Err(DslDiagCode::InvalidEditPayload);
                }
            }
            plan_add_node(source, bundle, parent_id, kind, id.as_deref(), label.as_deref(), props)
        }
        AstEditOp::DeleteNode { node_id } => {
            let (entity, ast_node) = resolve_editable_node(bundle, node_id)?;
            enforce_geometry_provenance(entity)?;
            let (start, end) = expand_deletion_span(source, ast_node.span);
            Ok(vec![TextEdit::new(start, end, String::new())])
        }
    }
}

/// Applies `op` atomically to `source`, preserving 100% of unchanged comments, whitespace, and `$token`s.
///
/// On any `Err(DslDiagCode)`, zero mutations are performed.
pub fn apply_ast_edit(
    source: &str,
    bundle: &CompiledDslBundle,
    op: &AstEditOp,
) -> Result<String, DslDiagCode> {
    let mut edits = plan_ast_edit(source, bundle, op)?;
    if edits.is_empty() {
        return Ok(source.to_string());
    }
    edits.sort_by(|a, b| {
        b.byte_start
            .cmp(&a.byte_start)
            .then_with(|| b.byte_end.cmp(&a.byte_end))
    });
    let mut out = source.to_string();
    let mut last_start = out.len();
    for e in &edits {
        if e.byte_start > e.byte_end
            || e.byte_end > out.len()
            || e.byte_end > last_start
            || !out.is_char_boundary(e.byte_start)
            || !out.is_char_boundary(e.byte_end)
        {
            return Err(DslDiagCode::InvalidEditPayload);
        }
        out.replace_range(e.byte_start..e.byte_end, &e.replacement);
        last_start = e.byte_start;
    }
    Ok(out)
}

// ============================================================================
// Provenance & AST Resolution Helpers
// ============================================================================

fn normalize_id(raw: &str) -> &str {
    raw.trim().strip_prefix('#').unwrap_or(raw.trim())
}

fn resolve_entity<'a>(
    bundle: &'a CompiledDslBundle,
    node_id: &str,
) -> Option<(&'a str, &'a EntityBlueprint)> {
    let needle = normalize_id(node_id);
    for (sc_id, screen) in &bundle.screens {
        for ent in &screen.entities {
            if ent.source_node_id == needle || ent.dom_id == needle {
                return Some((sc_id.as_str(), ent));
            }
        }
    }
    None
}

fn find_ast_node_by_span<'a>(nodes: &'a [NodeDecl], span: Span, dom_id: &str) -> Option<&'a NodeDecl> {
    for n in nodes {
        if n.span == span && (n.id.as_deref().is_none() || n.id.as_deref() == Some(dom_id)) {
            return Some(n);
        }
        if let Some(found) = find_ast_node_by_span(&n.children, span, dom_id) {
            return Some(found);
        }
    }
    None
}

fn find_ast_node_by_id<'a>(nodes: &'a [NodeDecl], dom_id: &str) -> Option<&'a NodeDecl> {
    for n in nodes {
        if n.id.as_deref() == Some(dom_id) {
            return Some(n);
        }
        if let Some(found) = find_ast_node_by_id(&n.children, dom_id) {
            return Some(found);
        }
    }
    None
}

fn resolve_editable_node<'a>(
    bundle: &'a CompiledDslBundle,
    node_id: &str,
) -> Result<(&'a EntityBlueprint, &'a NodeDecl), DslDiagCode> {
    let (sc_id, ent) = resolve_entity(bundle, node_id).ok_or(DslDiagCode::NodeNotFound)?;
    if ent.source_origin == SourceOrigin::SaltCellGrid {
        return Err(DslDiagCode::SaltGridLayoutLocked);
    }
    if ent.source_origin == SourceOrigin::ComponentCallSite {
        return Err(DslDiagCode::ComponentCallSiteLocked);
    }
    let screen_ast = bundle
        .doc
        .screens
        .iter()
        .find(|s| s.id == sc_id)
        .ok_or(DslDiagCode::NodeNotFound)?;
    let ast_node = find_ast_node_by_span(&screen_ast.children, ent.source_span, &ent.dom_id)
        .or_else(|| find_ast_node_by_id(&screen_ast.children, &ent.dom_id))
        .ok_or(DslDiagCode::NodeNotFound)?;
    Ok((ent, ast_node))
}

fn enforce_structural_provenance(entity: &EntityBlueprint) -> Result<(), DslDiagCode> {
    match entity.source_origin {
        SourceOrigin::SaltCellGrid => Err(DslDiagCode::SaltGridLayoutLocked),
        SourceOrigin::ComponentCallSite => Err(DslDiagCode::ComponentCallSiteLocked),
        SourceOrigin::DirectSpan | SourceOrigin::ComputedExpr => Ok(()),
    }
}

fn enforce_geometry_provenance(entity: &EntityBlueprint) -> Result<(), DslDiagCode> {
    match entity.source_origin {
        SourceOrigin::SaltCellGrid => Err(DslDiagCode::SaltGridLayoutLocked),
        SourceOrigin::ComponentCallSite => Err(DslDiagCode::ComponentCallSiteLocked),
        SourceOrigin::ComputedExpr => Err(DslDiagCode::ComputedExprLocked),
        SourceOrigin::DirectSpan => Ok(()),
    }
}

fn expr_references_token(expr: &Expr) -> bool {
    match expr {
        Expr::TokenRef(_, _) => true,
        Expr::Literal(DslValue::Text(s), _) => s.contains("{$"),
        Expr::List(items, _) | Expr::Tuple(items, _) => items.iter().any(expr_references_token),
        Expr::Call {
            args, named_args, ..
        } => args.iter().any(expr_references_token)
            || named_args.iter().any(|(_, v)| expr_references_token(v)),
        Expr::Unary { expr, .. } => expr_references_token(expr),
        Expr::Binary { lhs, rhs, .. } => expr_references_token(lhs) || expr_references_token(rhs),
        Expr::Literal(_, _) | Expr::IdentPath(_, _) => false,
    }
}

fn expr_is_computed(expr: &Expr) -> bool {
    match expr {
        Expr::Binary { .. } => true,
        Expr::Unary { op, expr, .. } => {
            // Allow simple negative numeric literals like `-12.5` as editable scalars.
            !(matches!(op, crate::ast::UnOp::Neg)
                && matches!(expr.as_ref(), Expr::Literal(DslValue::Number(_), _)))
        }
        Expr::Call { name, .. } => !matches!(
            name.as_str(),
            "oklch" | "rgb" | "rgba" | "vec2" | "vec3"
        ),
        _ => false,
    }
}

fn check_prop_editable(prop: &PropAssign, detach_token: bool) -> Result<(), DslDiagCode> {
    if expr_references_token(&prop.value) {
        if detach_token {
            return Ok(());
        }
        return Err(DslDiagCode::TokenBindingProtected);
    }
    if expr_is_computed(&prop.value) {
        return Err(DslDiagCode::ComputedExprLocked);
    }
    Ok(())
}

fn find_prop_any<'a>(props: &'a [PropAssign], keys: &[&str]) -> Option<&'a PropAssign> {
    props.iter().rev().find(|p| keys.contains(&p.key.as_str()))
}

fn plan_prop_updates(
    source: &str,
    ast_node: &NodeDecl,
    updates: &[(&[&str], String)],
    detach_token: bool,
) -> Result<Vec<TextEdit>, DslDiagCode> {
    let mut edits: Vec<TextEdit> = Vec::new();
    let mut to_insert: Vec<(&str, &str)> = Vec::new();

    for (keys, val_str) in updates {
        if let Some(prop) = find_prop_any(&ast_node.props, keys) {
            check_prop_editable(prop, detach_token)?;
            let sp = prop.value.span();
            edits.push(TextEdit::new(sp.byte_start, sp.byte_end, val_str.clone()));
        } else if let Some(primary_key) = keys.first() {
            to_insert.push((*primary_key, val_str.as_str()));
        }
    }

    if !to_insert.is_empty() {
        edits.push(build_prop_insert_edit(source, ast_node, &to_insert)?);
    }
    Ok(edits)
}

fn build_prop_insert_edit(
    source: &str,
    ast_node: &NodeDecl,
    entries: &[(&str, &str)],
) -> Result<TextEdit, DslDiagCode> {
    if let (Some(open_sp), Some(close_sp)) = (ast_node.body_open_span, ast_node.body_close_span) {
        if open_sp.line == close_sp.line {
            let mut snippet = String::new();
            for (k, v) in entries {
                snippet.push(' ');
                snippet.push_str(k);
                snippet.push_str(": ");
                snippet.push_str(v);
            }
            if close_sp.byte_start > 0
                && source.as_bytes().get(close_sp.byte_start - 1) != Some(&b' ')
            {
                snippet.push(' ');
            }
            return Ok(TextEdit::new(
                close_sp.byte_start,
                close_sp.byte_start,
                snippet,
            ));
        }
        let close_line_start = line_start_offset(source, close_sp.byte_start);
        let child_indent = detect_child_indent(source, ast_node.span.byte_start, close_line_start);
        let mut snippet = String::new();
        for (k, v) in entries {
            snippet.push_str(&child_indent);
            snippet.push_str(k);
            snippet.push_str(": ");
            snippet.push_str(v);
            snippet.push('\n');
        }
        return Ok(TextEdit::new(close_line_start, close_line_start, snippet));
    }

    // Inline node without `{ ... }` body: append inline properties right at node end.
    let end = ast_node.span.byte_end.min(source.len());
    let mut snippet = String::new();
    for (k, v) in entries {
        snippet.push(' ');
        snippet.push_str(k);
        snippet.push_str(": ");
        snippet.push_str(v);
    }
    Ok(TextEdit::new(end, end, snippet))
}

fn plan_add_node(
    source: &str,
    bundle: &CompiledDslBundle,
    parent_id: &str,
    kind: &str,
    id: Option<&str>,
    label: Option<&str>,
    props: &[(String, String)],
) -> Result<Vec<TextEdit>, DslDiagCode> {
    let needle = normalize_id(parent_id);
    let screen_needle = needle.strip_prefix("screen:").unwrap_or(needle);

    // 1. Check if parent_id matches a top-level `screen <id>` block.
    if let Some(sc) = bundle.doc.screens.iter().find(|s| s.id == screen_needle) {
        return insert_child_into_block(
            source,
            sc.span.byte_start,
            sc.body_open_span,
            sc.body_close_span,
            sc.span.byte_end,
            kind,
            id,
            label,
            props,
        );
    }

    // 2. Otherwise resolve as an editable container `NodeDecl`.
    let (ent, ast_node) = resolve_editable_node(bundle, parent_id)
        .map_err(|e| match e {
            DslDiagCode::NodeNotFound => DslDiagCode::ParentNotFound,
            other => other,
        })?;
    enforce_structural_provenance(ent)?;
    insert_child_into_block(
        source,
        ast_node.span.byte_start,
        ast_node.body_open_span,
        ast_node.body_close_span,
        ast_node.span.byte_end,
        kind,
        id,
        label,
        props,
    )
}

#[allow(clippy::too_many_arguments)]
fn insert_child_into_block(
    source: &str,
    block_start: usize,
    open_span: Option<Span>,
    close_span: Option<Span>,
    fallback_end: usize,
    kind: &str,
    id: Option<&str>,
    label: Option<&str>,
    props: &[(String, String)],
) -> Result<Vec<TextEdit>, DslDiagCode> {
    let mut header = String::from(kind);
    if let Some(nid) = id {
        header.push_str(" #");
        header.push_str(nid);
    }
    if let Some(lbl) = label {
        header.push(' ');
        header.push_str(&quote_dsl_str(lbl));
    }

    if let (Some(open_sp), Some(close_sp)) = (open_span, close_span) {
        if open_sp.line == close_sp.line {
            let mut node_src = String::from(" ");
            node_src.push_str(&header);
            if !props.is_empty() {
                node_src.push_str(" {");
                for (k, v) in props {
                    node_src.push(' ');
                    node_src.push_str(k);
                    node_src.push_str(": ");
                    node_src.push_str(v);
                }
                node_src.push_str(" }");
            }
            node_src.push(' ');
            return Ok(vec![TextEdit::new(
                close_sp.byte_start,
                close_sp.byte_start,
                node_src,
            )]);
        }
        let close_line_start = line_start_offset(source, close_sp.byte_start);
        let indent = detect_child_indent(source, block_start, close_line_start);
        let mut node_src = String::new();
        node_src.push_str(&indent);
        node_src.push_str(&header);
        if props.is_empty() {
            node_src.push('\n');
        } else {
            node_src.push_str(" {\n");
            let prop_indent = format!("{indent}  ");
            for (k, v) in props {
                node_src.push_str(&prop_indent);
                node_src.push_str(k);
                node_src.push_str(": ");
                node_src.push_str(v);
                node_src.push('\n');
            }
            node_src.push_str(&indent);
            node_src.push_str("}\n");
        }
        return Ok(vec![TextEdit::new(
            close_line_start,
            close_line_start,
            node_src,
        )]);
    }

    // Parent node had no `{ ... }` block yet: open a clean indented body.
    let parent_indent = line_indent(source, block_start);
    let child_indent = format!("{parent_indent}  ");
    let mut block_src = String::from(" {\n");
    block_src.push_str(&child_indent);
    block_src.push_str(&header);
    if !props.is_empty() {
        block_src.push_str(" {\n");
        let prop_indent = format!("{child_indent}  ");
        for (k, v) in props {
            block_src.push_str(&prop_indent);
            block_src.push_str(k);
            block_src.push_str(": ");
            block_src.push_str(v);
            block_src.push('\n');
        }
        block_src.push_str(&child_indent);
        block_src.push_str("}\n");
    } else {
        block_src.push('\n');
    }
    block_src.push_str(&parent_indent);
    block_src.push('}');
    let end = fallback_end.min(source.len());
    Ok(vec![TextEdit::new(end, end, block_src)])
}

fn expand_deletion_span(source: &str, span: Span) -> (usize, usize) {
    let bytes = source.as_bytes();
    let mut start = span.byte_start.min(bytes.len());
    let mut end = span.byte_end.min(bytes.len());

    // Consume leading horizontal whitespace on the node's own line if nothing precedes it.
    let ls = line_start_offset(source, start);
    if bytes[ls..start].iter().all(|&b| b == b' ' || b == b'\t') {
        start = ls;
    }
    // Consume trailing horizontal whitespace and a single newline if nothing else follows on the line.
    let mut cursor = end;
    while cursor < bytes.len() && (bytes[cursor] == b' ' || bytes[cursor] == b'\t') {
        cursor += 1;
    }
    if cursor < bytes.len() && bytes[cursor] == b'\r' {
        cursor += 1;
    }
    if cursor < bytes.len() && bytes[cursor] == b'\n' {
        end = cursor + 1;
    }
    (start, end)
}

fn line_start_offset(source: &str, offset: usize) -> usize {
    let clamped = offset.min(source.len());
    source[..clamped]
        .rfind('\n')
        .map(|idx| idx + 1)
        .unwrap_or(0)
}

fn line_indent(source: &str, offset: usize) -> String {
    let ls = line_start_offset(source, offset);
    let mut end = ls;
    let bytes = source.as_bytes();
    while end < bytes.len() && (bytes[end] == b' ' || bytes[end] == b'\t') {
        end += 1;
    }
    source[ls..end].to_string()
}

fn detect_child_indent(source: &str, block_start: usize, close_line_start: usize) -> String {
    let base = line_indent(source, close_line_start.min(source.len()));
    if !base.is_empty() || line_start_offset(source, block_start) < close_line_start {
        return format!("{base}  ");
    }
    String::from("  ")
}

fn is_valid_ident(s: &str) -> bool {
    let mut bytes = s.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn format_scalar(v: f64) -> String {
    let nv = norm_zero(v);
    let rounded = vux_math::floor_f64(nv + 0.5);
    if vux_math::abs_f64(nv - rounded) <= 1.0e-9 && vux_math::abs_f64(nv) < 1.0e15 {
        format!("{}", rounded as i64)
    } else {
        let mut s = format!("{nv:.4}");
        while s.contains('.') && s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

fn format_oklch(c: OklchColor) -> String {
    format!(
        "oklch({}, {}, {}, {})",
        format_scalar(c.l),
        format_scalar(c.c),
        format_scalar(c.h),
        format_scalar(c.a)
    )
}

fn quote_dsl_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Checks whether a parsed `ScreenDecl` contains any node matching `dom_id`.
pub fn screen_has_ast_node(screen: &ScreenDecl, dom_id: &str) -> bool {
    find_ast_node_by_id(&screen.children, normalize_id(dom_id)).is_some()
}
