//! Typed Abstract Syntax Tree (AST) and Pure-Data Expression/Value Model for `VUX-DSL` v1.0.
//!
//! Zero external crates, `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, zero dynamic code evaluation.
//! All expression evaluation uses `evaluate_dsl_expr` with bounded recursion depth
//! (`MAX_EXPR_DEPTH = 64`), strict finiteness checks, and `-0.0` normalization.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vux_math::{OklchColor, VuxError, abs_f64, require_finite, srgb8_to_oklch, Srgb8};

use crate::diagnostics::Span;

/// Hard recursion bound for pure-data AST expression evaluation (`NFR-DSL-05`).
pub const MAX_EXPR_DEPTH: usize = 64;
/// Hard byte cap for canonical constructor descriptor strings (`O(N)` anti-blowup guard).
pub const MAX_CANONICAL_CALL_BYTES: usize = 65_536;

/// Normalize IEEE-754 `-0.0` to `+0.0` for cross-ISA bit-exact hashing.
#[inline]
pub fn norm_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

/// Typed runtime/compile-time scalar value in `VUX-DSL`.
#[derive(Debug, Clone, PartialEq)]
pub enum DslValue {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    Color(OklchColor),
    Vec2([f64; 2]),
    Vec3([f64; 3]),
    List(Vec<DslValue>),
}

impl DslValue {
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Self::Number(v) if v.is_finite() => Some(norm_zero(v)),
            Self::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Bool(b) => *b,
            Self::Number(n) => *n != 0.0 && n.is_finite(),
            Self::Text(s) => !s.is_empty() && s != "false" && s != "0",
            Self::Color(c) => c.a > 0.0,
            Self::Vec2(_) | Self::Vec3(_) => true,
            Self::List(l) => !l.is_empty(),
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Text(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_color(&self) -> Option<OklchColor> {
        match self {
            Self::Color(c) => Some(*c),
            Self::Text(s) => parse_hex_color(s),
            _ => None,
        }
    }

    pub fn to_display_string(&self) -> String {
        match self {
            Self::Null => String::from("null"),
            Self::Bool(b) => String::from(if *b { "true" } else { "false" }),
            Self::Number(n) => format!("{:.4}", norm_zero(*n)),
            Self::Text(s) => s.clone(),
            Self::Color(c) => format!("oklch({:.3},{:.3},{:.3},{:.2})", c.l, c.c, c.h, c.a),
            Self::Vec2(v) => format!("({:.3},{:.3})", norm_zero(v[0]), norm_zero(v[1])),
            Self::Vec3(v) => format!(
                "({:.3},{:.3},{:.3})",
                norm_zero(v[0]),
                norm_zero(v[1]),
                norm_zero(v[2])
            ),
            Self::List(items) => {
                let mut out = String::from("[");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&item.to_display_string());
                }
                out.push(']');
                out
            }
        }
    }
}

/// Parses `#rgb`, `#rrggbb`, or `#rrggbbaa` deterministically into `OklchColor`.
pub fn parse_hex_color(hex: &str) -> Option<OklchColor> {
    let raw = hex.strip_prefix('#').unwrap_or(hex);
    if !raw.is_ascii() {
        return None;
    }
    let (r, g, b, a) = match raw.len() {
        3 => {
            let r = u8::from_str_radix(&raw[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&raw[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&raw[2..3], 16).ok()? * 17;
            (r, g, b, 1.0)
        }
        6 => {
            let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
            let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
            let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
            (r, g, b, 1.0)
        }
        8 => {
            let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
            let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
            let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
            let a = u8::from_str_radix(&raw[6..8], 16).ok()? as f64 / 255.0;
            (r, g, b, a)
        }
        _ => return None,
    };
    let mut c = srgb8_to_oklch(Srgb8::new(r, g, b, 255));
    c.a = a;
    Some(c)
}

/// Binary operators supported inside pure-data DSL expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    And,
    Or,
}

/// Unary operators supported inside pure-data DSL expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

/// Pure-data expression AST (sandboxed, bounded depth, zero `eval`).
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Literal(DslValue, Span),
    /// `$token` or `$var` reference.
    TokenRef(String, Span),
    /// Identifier or dotted path (`self.id`, `viewport.id`, `editable`).
    IdentPath(Vec<String>, Span),
    /// Function call (`oklch(0.7, 0.14, 240, 1.0)`, `spring(28, 0.85)`, `vec3(1,2,3)`).
    Call {
        name: String,
        args: Vec<Expr>,
        named_args: Vec<(String, Expr)>,
        span: Span,
    },
    /// List literal `[a, b, c]`.
    List(Vec<Expr>, Span),
    /// Tuple / vector literal `(x, y)` or `(x, y, z)`.
    Tuple(Vec<Expr>, Span),
    /// Unary operation.
    Unary {
        op: UnOp,
        expr: Box<Expr>,
        span: Span,
    },
    /// Binary operation.
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Self::Literal(_, s)
            | Self::TokenRef(_, s)
            | Self::IdentPath(_, s)
            | Self::Call { span: s, .. }
            | Self::List(_, s)
            | Self::Tuple(_, s)
            | Self::Unary { span: s, .. }
            | Self::Binary { span: s, .. } => *s,
        }
    }
}

/// Evaluation environment for `evaluate_dsl_expr`.
#[derive(Debug, Clone, Default)]
pub struct DslEvalEnv {
    pub tokens: BTreeMap<String, DslValue>,
    pub vars: BTreeMap<String, DslValue>,
}

/// Pure-data deterministic AST evaluator (bounded `MAX_EXPR_DEPTH`, zero dynamic code execution).
pub fn evaluate_dsl_expr(expr: &Expr, env: &DslEvalEnv) -> Result<DslValue, VuxError> {
    evaluate_dsl_expr_inner(expr, env, 0)
}

fn evaluate_dsl_expr_inner(
    expr: &Expr,
    env: &DslEvalEnv,
    depth: usize,
) -> Result<DslValue, VuxError> {
    Ok(evaluate_dsl_expr_tagged(expr, env, depth)?.0)
}

fn evaluate_dsl_expr_tagged(
    expr: &Expr,
    env: &DslEvalEnv,
    depth: usize,
) -> Result<(DslValue, bool), VuxError> {
    if depth >= MAX_EXPR_DEPTH {
        return Err(VuxError::MaxNestingExceeded {
            limit: MAX_EXPR_DEPTH as u16,
        });
    }
    match expr {
        Expr::Literal(DslValue::Text(s), _) if s.contains("{$") => {
            Ok((DslValue::Text(interpolate_dsl_template(s, env)), false))
        }
        Expr::Literal(v, _) => Ok((v.clone(), false)),
        Expr::TokenRef(name, _) => {
            if let Some(v) = env.vars.get(name) {
                return Ok((v.clone(), false));
            }
            if let Some(v) = env.tokens.get(name) {
                return Ok((v.clone(), false));
            }
            Ok((DslValue::Null, false))
        }
        Expr::IdentPath(parts, _) => {
            let joined = parts.join(".");
            if let Some(v) = env.vars.get(&joined) {
                return Ok((v.clone(), false));
            }
            if let Some(v) = env.tokens.get(&joined) {
                return Ok((v.clone(), false));
            }
            if parts.len() == 1 {
                match parts[0].as_str() {
                    "true" => return Ok((DslValue::Bool(true), false)),
                    "false" => return Ok((DslValue::Bool(false), false)),
                    "null" => return Ok((DslValue::Null, false)),
                    _ => {}
                }
            }
            Ok((DslValue::Text(joined), false))
        }
        Expr::List(items, _) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(evaluate_dsl_expr_tagged(item, env, depth + 1)?.0);
            }
            Ok((DslValue::List(out), false))
        }
        Expr::Tuple(items, _) => {
            let mut vals = Vec::with_capacity(items.len());
            for item in items {
                vals.push(evaluate_dsl_expr_tagged(item, env, depth + 1)?.0);
            }
            if vals.len() == 2 {
                if let (Some(a), Some(b)) = (vals[0].as_f64(), vals[1].as_f64()) {
                    return Ok((DslValue::Vec2([norm_zero(a), norm_zero(b)]), false));
                }
            } else if vals.len() == 3
                && let (Some(a), Some(b), Some(c)) =
                    (vals[0].as_f64(), vals[1].as_f64(), vals[2].as_f64())
                {
                    return Ok((DslValue::Vec3([norm_zero(a), norm_zero(b), norm_zero(c)]), false));
                }
            Ok((DslValue::List(vals), false))
        }
        Expr::Call {
            name,
            args,
            named_args,
            ..
        } => {
            let mut eval_args = Vec::with_capacity(args.len());
            for a in args {
                eval_args.push(evaluate_dsl_expr_tagged(a, env, depth + 1)?);
            }
            let mut eval_named = Vec::with_capacity(named_args.len());
            for (k, v) in named_args {
                let (ev, is_call) = evaluate_dsl_expr_tagged(v, env, depth + 1)?;
                eval_named.push((k.clone(), ev, is_call));
            }
            let get_named_num = |key: &str| -> Option<f64> {
                eval_named
                    .iter()
                    .find(|(k, _, _)| k == key)
                    .and_then(|(_, v, _)| v.as_f64())
            };
            match name.as_str() {
                "oklch" => {
                    let l = eval_args.first().and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("l")).unwrap_or(0.5);
                    let c = eval_args.get(1).and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("c")).unwrap_or(0.0);
                    let h = eval_args.get(2).and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("h")).unwrap_or(0.0);
                    let a = eval_args.get(3).and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("a")).unwrap_or(1.0);
                    require_finite(l)?;
                    require_finite(c)?;
                    require_finite(h)?;
                    require_finite(a)?;
                    // Accept hue in degrees (> TAU) or radians cleanly
                    let h_rad = if abs_f64(h) > vux_math::TAU {
                        h * (vux_math::PI / 180.0)
                    } else {
                        h
                    };
                    Ok((
                        DslValue::Color(OklchColor::new(
                            l.clamp(0.0, 1.0),
                            c.clamp(0.0, 0.5),
                            norm_zero(h_rad),
                            a.clamp(0.0, 1.0),
                        )),
                        false,
                    ))
                }
                "rgb" | "rgba" => {
                    let r = eval_args.first().and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("r")).unwrap_or(0.0).clamp(0.0, 255.0) as u8;
                    let g = eval_args.get(1).and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("g")).unwrap_or(0.0).clamp(0.0, 255.0) as u8;
                    let b = eval_args.get(2).and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("b")).unwrap_or(0.0).clamp(0.0, 255.0) as u8;
                    let a = eval_args.get(3).and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("a")).unwrap_or(1.0).clamp(0.0, 1.0);
                    let mut col = srgb8_to_oklch(Srgb8::new(r, g, b, 255));
                    col.a = a;
                    Ok((DslValue::Color(col), false))
                }
                "vec2" => {
                    let x = eval_args.first().and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("x")).unwrap_or(0.0);
                    let y = eval_args.get(1).and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("y")).unwrap_or(0.0);
                    require_finite(x)?;
                    require_finite(y)?;
                    Ok((DslValue::Vec2([norm_zero(x), norm_zero(y)]), false))
                }
                "vec3" => {
                    let x = eval_args.first().and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("x")).unwrap_or(0.0);
                    let y = eval_args.get(1).and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("y")).unwrap_or(0.0);
                    let z = eval_args.get(2).and_then(|(v, _)| v.as_f64()).or_else(|| get_named_num("z")).unwrap_or(0.0);
                    require_finite(x)?;
                    require_finite(y)?;
                    require_finite(z)?;
                    Ok((DslValue::Vec3([norm_zero(x), norm_zero(y), norm_zero(z)]), false))
                }
                "min" => {
                    let a = eval_args.first().and_then(|(v, _)| v.as_f64()).ok_or(VuxError::InvalidDimension)?;
                    let b = eval_args.get(1).and_then(|(v, _)| v.as_f64()).ok_or(VuxError::InvalidDimension)?;
                    Ok((DslValue::Number(norm_zero(if a < b { a } else { b })), false))
                }
                "max" => {
                    let a = eval_args.first().and_then(|(v, _)| v.as_f64()).ok_or(VuxError::InvalidDimension)?;
                    let b = eval_args.get(1).and_then(|(v, _)| v.as_f64()).ok_or(VuxError::InvalidDimension)?;
                    Ok((DslValue::Number(norm_zero(if a > b { a } else { b })), false))
                }
                "abs" => {
                    let a = eval_args.first().and_then(|(v, _)| v.as_f64()).ok_or(VuxError::InvalidDimension)?;
                    Ok((DslValue::Number(norm_zero(abs_f64(a))), false))
                }
                "clamp" => {
                    let x = eval_args.first().and_then(|(v, _)| v.as_f64()).ok_or(VuxError::InvalidDimension)?;
                    let lo = eval_args.get(1).and_then(|(v, _)| v.as_f64()).ok_or(VuxError::InvalidDimension)?;
                    let hi = eval_args.get(2).and_then(|(v, _)| v.as_f64()).ok_or(VuxError::InvalidDimension)?;
                    let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                    Ok((DslValue::Number(norm_zero(x.clamp(a, b))), false))
                }
                _ => Ok((
                    DslValue::Text(format_canonical_call_tagged_bounded(
                        name.as_str(),
                        &eval_args,
                        &eval_named,
                    )?),
                    false,
                )),
            }
        }
        Expr::Unary { op, expr, .. } => {
            let (v, _) = evaluate_dsl_expr_tagged(expr, env, depth + 1)?;
            match op {
                UnOp::Neg => {
                    let n = v.as_f64().ok_or(VuxError::InvalidDimension)?;
                    let r = -n;
                    require_finite(r)?;
                    Ok((DslValue::Number(norm_zero(r)), false))
                }
                UnOp::Not => Ok((DslValue::Bool(!v.as_bool()), false)),
            }
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            let (lv, _) = evaluate_dsl_expr_tagged(lhs, env, depth + 1)?;
            let (rv, _) = evaluate_dsl_expr_tagged(rhs, env, depth + 1)?;
            match op {
                BinOp::And => Ok((DslValue::Bool(lv.as_bool() && rv.as_bool()), false)),
                BinOp::Or => Ok((DslValue::Bool(lv.as_bool() || rv.as_bool()), false)),
                BinOp::Eq => Ok((DslValue::Bool(values_equal(&lv, &rv)), false)),
                BinOp::NotEq => Ok((DslValue::Bool(!values_equal(&lv, &rv)), false)),
                BinOp::Add => {
                    if let (Some(a), Some(b)) = (lv.as_f64(), rv.as_f64()) {
                        let r = a + b;
                        require_finite(r)?;
                        Ok((DslValue::Number(norm_zero(r)), false))
                    } else {
                        let ls = lv.to_display_string();
                        let rs = rv.to_display_string();
                        let total = ls.len().saturating_add(rs.len());
                        if total > MAX_CANONICAL_CALL_BYTES {
                            return Err(VuxError::ResourceLimitExceeded {
                                limit: MAX_CANONICAL_CALL_BYTES,
                                requested: total,
                            });
                        }
                        Ok((DslValue::Text(format!("{ls}{rs}")), false))
                    }
                }
                BinOp::Sub => {
                    let a = lv.as_f64().ok_or(VuxError::InvalidDimension)?;
                    let b = rv.as_f64().ok_or(VuxError::InvalidDimension)?;
                    let r = a - b;
                    require_finite(r)?;
                    Ok((DslValue::Number(norm_zero(r)), false))
                }
                BinOp::Mul => {
                    let a = lv.as_f64().ok_or(VuxError::InvalidDimension)?;
                    let b = rv.as_f64().ok_or(VuxError::InvalidDimension)?;
                    let r = a * b;
                    require_finite(r)?;
                    Ok((DslValue::Number(norm_zero(r)), false))
                }
                BinOp::Div => {
                    let a = lv.as_f64().ok_or(VuxError::InvalidDimension)?;
                    let b = rv.as_f64().ok_or(VuxError::InvalidDimension)?;
                    if abs_f64(b) < 1.0e-15 {
                        return Err(VuxError::DomainOverflow);
                    }
                    let r = a / b;
                    require_finite(r)?;
                    Ok((DslValue::Number(norm_zero(r)), false))
                }
                BinOp::Lt | BinOp::LtEq | BinOp::Gt | BinOp::GtEq => {
                    let a = lv.as_f64().ok_or(VuxError::InvalidDimension)?;
                    let b = rv.as_f64().ok_or(VuxError::InvalidDimension)?;
                    let res = match op {
                        BinOp::Lt => a < b,
                        BinOp::LtEq => a <= b,
                        BinOp::Gt => a > b,
                        BinOp::GtEq => a >= b,
                        _ => false,
                    };
                    Ok((DslValue::Bool(res), false))
                }
            }
        }
    }
}

fn values_equal(a: &DslValue, b: &DslValue) -> bool {
    match (a, b) {
        (DslValue::Number(x), DslValue::Number(y)) => abs_f64(x - y) <= 1.0e-9,
        _ => a == b,
    }
}

/// Deterministically formats any `DslValue` into a canonical lossless descriptor token
/// bit-exact across `x86_64` and `wasm32`.
pub fn format_canonical_dsl_value(val: &DslValue) -> String {
    let mut out = String::new();
    let _ = push_canonical_dsl_value(val, false, &mut out);
    out
}

/// Deterministically formats a DSL constructor call `name(pos..., key=val...)` preserving
/// every positional and named argument losslessly (`x86_64 == wasm32` bit-exact).
pub fn format_canonical_call(
    name: &str,
    args: &[DslValue],
    named_args: &[(String, DslValue)],
) -> String {
    let tagged_args: Vec<(DslValue, bool)> = args.iter().map(|v| (v.clone(), false)).collect();
    let tagged_named: Vec<(String, DslValue, bool)> = named_args
        .iter()
        .map(|(k, v)| (k.clone(), v.clone(), false))
        .collect();
    format_canonical_call_tagged_bounded(name, &tagged_args, &tagged_named)
        .unwrap_or_else(|_| format!("{name}(/* truncated */)"))
}

fn push_checked_str(out: &mut String, s: &str) -> Result<(), VuxError> {
    let next = out.len().saturating_add(s.len());
    if next > MAX_CANONICAL_CALL_BYTES {
        return Err(VuxError::ResourceLimitExceeded {
            limit: MAX_CANONICAL_CALL_BYTES,
            requested: next,
        });
    }
    out.push_str(s);
    Ok(())
}

fn push_canonical_dsl_value(
    val: &DslValue,
    is_call_expr: bool,
    out: &mut String,
) -> Result<(), VuxError> {
    match val {
        DslValue::Null => push_checked_str(out, "null"),
        DslValue::Bool(b) => push_checked_str(out, if *b { "true" } else { "false" }),
        DslValue::Number(n) => {
            if n.is_finite() {
                push_checked_str(out, &format!("{}", norm_zero(*n)))
            } else {
                push_checked_str(out, "0")
            }
        }
        DslValue::Text(s) if is_call_expr => push_checked_str(out, s),
        DslValue::Text(s) => {
            push_checked_str(out, "\"")?;
            for ch in s.chars() {
                match ch {
                    '\\' => push_checked_str(out, "\\\\")?,
                    '"' => push_checked_str(out, "\\\"")?,
                    '\n' => push_checked_str(out, "\\n")?,
                    '\r' => push_checked_str(out, "\\r")?,
                    '\t' => push_checked_str(out, "\\t")?,
                    c => {
                        let next = out.len().saturating_add(c.len_utf8());
                        if next > MAX_CANONICAL_CALL_BYTES {
                            return Err(VuxError::ResourceLimitExceeded {
                                limit: MAX_CANONICAL_CALL_BYTES,
                                requested: next,
                            });
                        }
                        out.push(c);
                    }
                }
            }
            push_checked_str(out, "\"")
        }
        DslValue::Color(c) => push_checked_str(
            out,
            &format!(
                "oklch({}, {}, {}, {})",
                norm_zero(c.l),
                norm_zero(c.c),
                norm_zero(c.h),
                norm_zero(c.a)
            ),
        ),
        DslValue::Vec2(v) => {
            push_checked_str(out, &format!("vec2({}, {})", norm_zero(v[0]), norm_zero(v[1])))
        }
        DslValue::Vec3(v) => push_checked_str(
            out,
            &format!(
                "vec3({}, {}, {})",
                norm_zero(v[0]),
                norm_zero(v[1]),
                norm_zero(v[2])
            ),
        ),
        DslValue::List(items) => {
            push_checked_str(out, "[")?;
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    push_checked_str(out, ", ")?;
                }
                push_canonical_dsl_value(item, false, out)?;
            }
            push_checked_str(out, "]")
        }
    }
}

fn format_canonical_call_tagged_bounded(
    name: &str,
    args: &[(DslValue, bool)],
    named_args: &[(String, DslValue, bool)],
) -> Result<String, VuxError> {
    let mut out = String::with_capacity(name.len() + 16);
    push_checked_str(&mut out, name)?;
    push_checked_str(&mut out, "(")?;
    let mut first = true;
    for (a, is_call) in args {
        if !first {
            push_checked_str(&mut out, ", ")?;
        }
        first = false;
        push_canonical_dsl_value(a, *is_call, &mut out)?;
    }
    for (k, v, is_call) in named_args {
        if !first {
            push_checked_str(&mut out, ", ")?;
        }
        first = false;
        push_checked_str(&mut out, k)?;
        push_checked_str(&mut out, "=")?;
        push_canonical_dsl_value(v, *is_call, &mut out)?;
    }
    push_checked_str(&mut out, ")")?;
    Ok(out)
}

/// Interpolates `{$var}` and `{$token.path}` placeholders inside a DSL string literal using
/// `env.vars` (live reactive runtime state) first, falling back to `env.tokens` (compile-time
/// design tokens). Strict O(N) byte scan (defeats O(N^2) malformed `{$...{$...` DoS).
pub fn interpolate_dsl_template(template: &str, env: &DslEvalEnv) -> String {
    let mut out = String::with_capacity(template.len());
    let bytes = template.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 2 < bytes.len() && bytes[i] == b'{' && bytes[i + 1] == b'$' {
            // Single-pass O(N) key scan: stop immediately on any non-key byte so repeated
            // unclosed `{$` prefixes never trigger quadratic `.find('}')` rescans!
            let key_start = i + 2;
            let mut j = key_start;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'_' | b'-' | b'.'))
            {
                j += 1;
            }
            if j > key_start && j < bytes.len() && bytes[j] == b'}' {
                let key = &template[key_start..j];
                if let Some(val) = env.vars.get(key).or_else(|| env.tokens.get(key)) {
                    match val {
                        DslValue::Number(n) if n.is_finite() && abs_f64(*n) < 1.0e15 => {
                            let rounded = vux_math::floor_f64(*n + 0.5) as i64;
                            if abs_f64(*n - (rounded as f64)) <= 1.0e-9 {
                                out.push_str(&format!("{}", rounded));
                            } else {
                                out.push_str(&val.to_display_string());
                            }
                        }
                        _ => out.push_str(&val.to_display_string()),
                    }
                } else {
                    out.push_str(&template[i..=j]);
                }
                i = j + 1;
                continue;
            }
            out.push_str("{$");
            i += 2;
            continue;
        }
        let ch = template[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

// ============================================================================
// Top-Level AST Structures
// ============================================================================

/// Stable bidirectional identifier linking a `VUX-DSL` AST node to its compiled `ScreenNode`.
pub type SourceNodeId = String;

/// Compilation provenance of a lowered `VUX-DSL` entity governing safe visual AST edits (`VUX-SPEC-12` P1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SourceOrigin {
    /// Declared directly as a `NodeDecl` inside a `screen { ... }` block with exact byte span.
    DirectSpan,
    /// Synthesized inside an expanded reusable `component` body (direct child edits locked).
    ComponentCallSite,
    /// Synthesized from a PlantUML `salt { ... }` wireframe grid (direct geometry moves locked).
    SaltCellGrid,
    /// Geometry or layout property is driven by a non-literal computed DSL expression.
    ComputedExpr,
}

/// Top-level module import declaration (`import "tokens/theme.vuxdsl"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportDecl {
    pub path: String,
    pub path_span: Span,
    pub span: Span,
}

/// Complete parsed `VUX-DSL` document.
#[derive(Debug, Clone, Default)]
pub struct DslDocument {
    pub imports: Vec<ImportDecl>,
    pub tokens: Vec<TokensDecl>,
    pub themes: Vec<ThemeDecl>,
    pub components: Vec<ComponentDecl>,
    pub screens: Vec<ScreenDecl>,
    pub navigations: Vec<NavigationDecl>,
    pub contexts: Vec<ContextDecl>,
    pub journeys: Vec<JourneyDecl>,
}

/// W3C DTCG + Figma Variable Collection block (`tokens name { ... mode dark { ... } }`).
#[derive(Debug, Clone)]
pub struct TokensDecl {
    pub name: String,
    pub entries: Vec<PropAssign>,
    pub modes: Vec<TokenModeDecl>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TokenModeDecl {
    pub name: String,
    pub entries: Vec<PropAssign>,
    pub span: Span,
}

/// Verified OKLCH theme block (`theme name [extends "builtin"] { ... }`).
#[derive(Debug, Clone)]
pub struct ThemeDecl {
    pub name: String,
    pub extends: Option<String>,
    pub props: Vec<PropAssign>,
    pub span: Span,
}

/// Property key-value assignment (`key: expr`).
#[derive(Debug, Clone)]
pub struct PropAssign {
    pub key: String,
    pub key_span: Span,
    pub value: Expr,
    pub span: Span,
}

/// Reusable Figma-like Master Component with typed parameters, variants & slots.
#[derive(Debug, Clone)]
pub struct ComponentDecl {
    pub name: String,
    pub params: Vec<ComponentParam>,
    pub props: Vec<PropAssign>,
    pub children: Vec<NodeDecl>,
    pub variants: Vec<VariantDecl>,
    pub events: Vec<EventHandlerDef>,
    pub context_menu: Vec<ContextMenuItemDef>,
    pub provides: Vec<PropAssign>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ComponentParam {
    pub name: String,
    pub type_name: Option<String>,
    pub default: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct VariantDecl {
    pub prop: String,
    pub value: Expr,
    pub props: Vec<PropAssign>,
    pub span: Span,
}

/// Top-level `screen` specification lowering to `VuxScreenGraph`.
#[derive(Debug, Clone)]
pub struct ScreenDecl {
    pub id: String,
    pub header_props: Vec<PropAssign>,
    pub props: Vec<PropAssign>,
    pub children: Vec<NodeDecl>,
    pub events: Vec<EventHandlerDef>,
    pub context_menu: Vec<ContextMenuItemDef>,
    pub provides: Vec<PropAssign>,
    pub states: Vec<StateBlockDef>,
    pub body_open_span: Option<Span>,
    pub body_close_span: Option<Span>,
    pub span: Span,
}

/// Any UI construct, vector primitive, widget, component instance, or PlantUML Salt grid.
#[derive(Debug, Clone)]
pub struct NodeDecl {
    pub kind: String,
    pub kind_span: Span,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub label: Option<String>,
    pub label_span: Option<Span>,
    pub call_args: Vec<Expr>,
    pub props: Vec<PropAssign>,
    pub children: Vec<NodeDecl>,
    pub events: Vec<EventHandlerDef>,
    pub context_menu: Vec<ContextMenuItemDef>,
    pub provides: Vec<PropAssign>,
    pub states: Vec<StateBlockDef>,
    pub animations: Vec<AnimateTrackDef>,
    pub salt_rows: Vec<Vec<SaltCell>>,
    pub body_open_span: Option<Span>,
    pub body_close_span: Option<Span>,
    pub span: Span,
}

/// One cell inside a PlantUML Salt wireframe shorthand block (`salt { [OK] | "Email" ; (X) Live }`).
#[derive(Debug, Clone, PartialEq)]
pub enum SaltCell {
    Button(String),
    Input(String),
    Checkbox { label: String, checked: bool },
    Radio { label: String, selected: bool },
    Separator,
    Text(String),
}

/// Declarative per-node or per-screen state override block (`state active { fill: ... }`).
#[derive(Debug, Clone)]
pub struct StateBlockDef {
    pub name: String,
    pub props: Vec<PropAssign>,
    pub span: Span,
}

/// Declarative keyframe animation track (`animate opacity { 0s: 0.0 linear, 0.3s: 1.0 ease_out }`).
#[derive(Debug, Clone)]
pub struct AnimateTrackDef {
    pub channel: String,
    pub samples: Vec<(f64, f64, String)>,
    pub span: Span,
}

/// Declarative event handler (`on click { emit("..."); navigate(detail); }`).
#[derive(Debug, Clone)]
pub struct EventHandlerDef {
    pub event_name: String,
    pub filter: Option<String>,
    pub guard: Option<Expr>,
    pub actions: Vec<ActionStmt>,
    pub span: Span,
}

/// Action statement executed inside event handlers, transitions, or context menu items.
#[derive(Debug, Clone)]
pub enum ActionStmt {
    Emit {
        event: String,
        payload: Vec<(String, Expr)>,
        span: Span,
    },
    Navigate {
        target: String,
        span: Span,
    },
    NavigateBack {
        span: Span,
    },
    NavigateForward {
        span: Span,
    },
    PushModal {
        target: String,
        span: Span,
    },
    PopModal {
        span: Span,
    },
    SetVar {
        name: String,
        value: Expr,
        span: Span,
    },
    SetProp {
        selector: Option<String>,
        prop: String,
        value: Expr,
        span: Span,
    },
    AddClass {
        selector: Option<String>,
        class_name: String,
        span: Span,
    },
    RemoveClass {
        selector: Option<String>,
        class_name: String,
        span: Span,
    },
    RespondCorrelation {
        payload: Vec<(String, Expr)>,
        span: Span,
    },
    CallCustom {
        name: String,
        args: Vec<Expr>,
        span: Span,
    },
}

/// Declarative contextual menu entry attached to any of the 5 runtime scopes.
#[derive(Debug, Clone)]
pub struct ContextMenuItemDef {
    pub label: String,
    pub id: String,
    pub icon: Option<String>,
    pub shortcut: Option<String>,
    pub when_guard: Option<Expr>,
    pub action: Option<ActionStmt>,
    pub span: Span,
}

/// Runtime scope tier (`Runtime > Application > Viewport > Group > Element`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ScopeLevel {
    Runtime = 0,
    Application = 1,
    Viewport = 2,
    Group = 3,
    Element = 4,
}

impl ScopeLevel {
    pub const ALL: [Self; 5] = [
        Self::Runtime,
        Self::Application,
        Self::Viewport,
        Self::Group,
        Self::Element,
    ];

    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Runtime => "runtime",
            Self::Application => "application",
            Self::Viewport => "viewport",
            Self::Group => "group",
            Self::Element => "element",
        }
    }

    #[inline]
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "runtime" => Some(Self::Runtime),
            "application" | "app" => Some(Self::Application),
            "viewport" => Some(Self::Viewport),
            "group" => Some(Self::Group),
            "element" => Some(Self::Element),
            _ => None,
        }
    }
}

/// Top-level `context <scope> [target: "..."] { ... }` block.
#[derive(Debug, Clone)]
pub struct ContextDecl {
    pub scope: ScopeLevel,
    pub target: Option<String>,
    pub provides: Vec<PropAssign>,
    pub events: Vec<EventHandlerDef>,
    pub context_menu: Vec<ContextMenuItemDef>,
    pub span: Span,
}

/// Global viewport navigation state machine declaration (`navigation app_nav initial: home { ... }`).
#[derive(Debug, Clone)]
pub struct NavigationDecl {
    pub id: String,
    pub initial_viewport: Option<String>,
    pub viewports: Vec<ViewportDecl>,
    pub global_transitions: Vec<NavTransitionDef>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ViewportDecl {
    pub id: String,
    pub header_props: Vec<PropAssign>,
    pub props: Vec<PropAssign>,
    pub transitions: Vec<NavTransitionDef>,
    pub context_menu: Vec<ContextMenuItemDef>,
    pub provides: Vec<PropAssign>,
    pub on_enter: Vec<ActionStmt>,
    pub on_leave: Vec<ActionStmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct NavTransitionDef {
    pub trigger: String,
    pub target: String,
    pub guard: Option<Expr>,
    pub actions: Vec<ActionStmt>,
    pub span: Span,
}

/// Declarative headless equation-based customer journey or UI test block.
#[derive(Debug, Clone)]
pub struct JourneyDecl {
    pub name: String,
    pub is_journey: bool,
    pub steps: Vec<TestStep>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TestStep {
    pub verb: String,
    pub args: Vec<Expr>,
    pub named_args: Vec<(String, Expr)>,
    pub span: Span,
}
