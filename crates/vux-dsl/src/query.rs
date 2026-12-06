//! jQuery-Style Fluent Selector & Real-Time Vector/Construct Manipulation Engine (`VUX-SPEC-08` FR-DSL-04).
//!
//! Zero external crates, `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`.
//! Supports full CSS/UX selectors:
//! - Simple selectors: `#id`, `.class`, `kind`, `*`, `[attr]`, `[attr=val]`, `[attr>num]`, `[attr<num]`
//! - Pseudo-selectors: `:visible`, `:hidden`, `:focused`, `:hovered`, `:active`, `:disabled`,
//!   `:enabled`, `:first-child`, `:last-child`, `:in-viewport(name)`
//! - Combinators: descendant (`A B`), direct child (`A > B`), adjacent sibling (`A + B`),
//!   general sibling (`A ~ B`), comma union (`A, B`)
//! - Fluent chainable mutations on `QuerySet`: `.translate()`, `.move_to()`, `.scale()`,
//!   `.set_fill()`, `.set_stroke()`, `.set_opacity()`, `.set_text()`, `.add_class()`,
//!   `.remove_class()`, `.toggle_class()`, `.set_attr()`, `.show()`, `.hide()`, `.focus()`,
//!   `.morph_geom()`, `.attach_spring()`, `.attach_field()`, `.emit()`, `.destroy()`.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use vux_math::{Aabb3, OklchColor, PaintStyle, PrimitiveGeom, Vec3};
use vux_render::{SpringBinding, SpringPreset, VectorFieldSpec};

use crate::ast::DslValue;
use crate::events::EventKind;
use crate::runtime::{Entity, RuntimeWorld, translate_primitive_geom};

/// Hard selector complexity cap (`NFR-DSL-05`).
pub const MAX_SELECTOR_DEPTH: usize = 32;

#[derive(Debug, Clone, PartialEq)]
enum AttrOp {
    Exists,
    Eq(String),
    NotEq(String),
    Gt(f64),
    GtEq(f64),
    Lt(f64),
    LtEq(f64),
}

#[derive(Debug, Clone, PartialEq)]
enum PseudoSel {
    Visible,
    Hidden,
    Focused,
    Hovered,
    Active,
    Disabled,
    Enabled,
    FirstChild,
    LastChild,
    InViewport(String),
}

#[derive(Debug, Clone, Default)]
struct CompoundSelector {
    any: bool,
    invalid: bool,
    kind: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, AttrOp)>,
    pseudos: Vec<PseudoSel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Combinator {
    Descendant,      // A B
    DirectChild,     // A > B
    AdjacentSibling, // A + B
    GeneralSibling,  // A ~ B
}

#[derive(Debug, Clone)]
struct ComplexSelector {
    /// Ordered left-to-right; `combinators.len() == parts.len() - 1`.
    parts: Vec<CompoundSelector>,
    combinators: Vec<Combinator>,
}

/// Evaluates a comma-separated CSS/UX selector string against `world`, returning deterministic entity IDs.
pub fn match_selector(world: &RuntimeWorld, selector: &str) -> Vec<u32> {
    let groups = parse_selector_list(selector);
    let mut matched = Vec::new();
    for &eid in &world.entity_order {
        if groups.iter().any(|cx| matches_complex(world, eid, cx)) {
            matched.push(eid);
        }
    }
    matched
}

fn parse_selector_list(src: &str) -> Vec<ComplexSelector> {
    let mut list = Vec::new();
    for part in split_top_level(src, ',') {
        let trimmed = part.trim();
        if !trimmed.is_empty()
            && let Some(cx) = parse_complex(trimmed) {
                list.push(cx);
            }
    }
    list
}

fn split_top_level(src: &str, delim: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth_sq = 0usize;
    let mut depth_pa = 0usize;
    let mut in_quote = false;
    let mut start = 0usize;
    for (idx, ch) in src.char_indices() {
        match ch {
            '"' | '\'' => in_quote = !in_quote,
            '[' if !in_quote => depth_sq += 1,
            ']' if !in_quote => depth_sq = depth_sq.saturating_sub(1),
            '(' if !in_quote => depth_pa += 1,
            ')' if !in_quote => depth_pa = depth_pa.saturating_sub(1),
            c if c == delim && !in_quote && depth_sq == 0 && depth_pa == 0 => {
                out.push(&src[start..idx]);
                start = idx + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&src[start..]);
    out
}

fn parse_complex(src: &str) -> Option<ComplexSelector> {
    let mut parts = Vec::new();
    let mut combinators = Vec::new();
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len && parts.len() < MAX_SELECTOR_DEPTH {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        if !parts.is_empty() {
            let comb = match bytes[i] {
                b'>' => {
                    i += 1;
                    Combinator::DirectChild
                }
                b'+' => {
                    i += 1;
                    Combinator::AdjacentSibling
                }
                b'~' => {
                    i += 1;
                    Combinator::GeneralSibling
                }
                _ => Combinator::Descendant,
            };
            combinators.push(comb);
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            // Reject dangling trailing combinator (`"panel >"`) or consecutive combinators (`"panel > > button"`)!
            if i >= len || matches!(bytes[i], b'>' | b'+' | b'~') {
                return None;
            }
        } else if matches!(bytes[i], b'>' | b'+' | b'~') {
            // Reject leading combinator (`"> button"`)!
            return None;
        }
        let start = i;
        let mut depth_sq = 0usize;
        let mut depth_pa = 0usize;
        let mut in_q = false;
        while i < len {
            let b = bytes[i];
            if b == b'"' || b == b'\'' {
                in_q = !in_q;
            } else if !in_q {
                match b {
                    b'[' => depth_sq += 1,
                    b']' => depth_sq = depth_sq.saturating_sub(1),
                    b'(' => depth_pa += 1,
                    b')' => depth_pa = depth_pa.saturating_sub(1),
                    b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'+' | b'~'
                        if depth_sq == 0 && depth_pa == 0 =>
                    {
                        break;
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        let chunk = &src[start..i];
        if chunk.is_empty() {
            return None;
        }
        parts.push(parse_compound(chunk));
    }

    if parts.is_empty() || combinators.len() != parts.len().saturating_sub(1) {
        None
    } else {
        Some(ComplexSelector { parts, combinators })
    }
}

fn parse_compound(chunk: &str) -> CompoundSelector {
    let mut sel = CompoundSelector::default();
    let bytes = chunk.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        match bytes[i] {
            b'*' => {
                sel.any = true;
                i += 1;
            }
            b'#' => {
                i += 1;
                let s = i;
                while i < len && is_sel_ident(bytes[i]) {
                    i += 1;
                }
                if i == s {
                    sel.invalid = true;
                } else {
                    sel.id = Some(String::from(&chunk[s..i]));
                }
            }
            b'.' => {
                i += 1;
                let s = i;
                while i < len && is_sel_ident(bytes[i]) {
                    i += 1;
                }
                if i == s {
                    sel.invalid = true;
                } else {
                    sel.classes.push(String::from(&chunk[s..i]));
                }
            }
            b'[' => {
                i += 1;
                let s = i;
                while i < len && bytes[i] != b']' {
                    i += 1;
                }
                if i >= len {
                    sel.invalid = true;
                    break;
                }
                let inner = chunk[s..i].trim();
                i += 1; // consume ']'
                if let Some((k, v)) = inner.split_once("!=") {
                    sel.attrs.push((
                        String::from(k.trim()),
                        AttrOp::NotEq(trim_quotes(v.trim())),
                    ));
                } else if let Some((k, v)) = inner.split_once(">=") {
                    if let Ok(n) = v.trim().parse::<f64>() {
                        sel.attrs.push((String::from(k.trim()), AttrOp::GtEq(n)));
                    } else {
                        sel.invalid = true;
                    }
                } else if let Some((k, v)) = inner.split_once("<=") {
                    if let Ok(n) = v.trim().parse::<f64>() {
                        sel.attrs.push((String::from(k.trim()), AttrOp::LtEq(n)));
                    } else {
                        sel.invalid = true;
                    }
                } else if let Some((k, v)) = inner.split_once('=') {
                    sel.attrs
                        .push((String::from(k.trim()), AttrOp::Eq(trim_quotes(v.trim()))));
                } else if let Some((k, v)) = inner.split_once('>') {
                    if let Ok(n) = v.trim().parse::<f64>() {
                        sel.attrs.push((String::from(k.trim()), AttrOp::Gt(n)));
                    } else {
                        sel.invalid = true;
                    }
                } else if let Some((k, v)) = inner.split_once('<') {
                    if let Ok(n) = v.trim().parse::<f64>() {
                        sel.attrs.push((String::from(k.trim()), AttrOp::Lt(n)));
                    } else {
                        sel.invalid = true;
                    }
                } else if !inner.is_empty() {
                    sel.attrs.push((String::from(inner), AttrOp::Exists));
                } else {
                    sel.invalid = true;
                }
            }
            b':' => {
                i += 1;
                let s = i;
                while i < len && is_sel_ident(bytes[i]) {
                    i += 1;
                }
                let pname = &chunk[s..i];
                let mut arg = None;
                if i < len && bytes[i] == b'(' {
                    i += 1;
                    let a_s = i;
                    while i < len && bytes[i] != b')' {
                        i += 1;
                    }
                    if i >= len {
                        sel.invalid = true;
                        break;
                    }
                    arg = Some(trim_quotes(chunk[a_s..i].trim()));
                    i += 1; // consume ')'
                }
                match pname {
                    "visible" => sel.pseudos.push(PseudoSel::Visible),
                    "hidden" => sel.pseudos.push(PseudoSel::Hidden),
                    "focused" => sel.pseudos.push(PseudoSel::Focused),
                    "hovered" => sel.pseudos.push(PseudoSel::Hovered),
                    "active" => sel.pseudos.push(PseudoSel::Active),
                    "disabled" => sel.pseudos.push(PseudoSel::Disabled),
                    "enabled" => sel.pseudos.push(PseudoSel::Enabled),
                    "first-child" => sel.pseudos.push(PseudoSel::FirstChild),
                    "last-child" => sel.pseudos.push(PseudoSel::LastChild),
                    "in-viewport" => {
                        if let Some(vp) = arg {
                            sel.pseudos.push(PseudoSel::InViewport(vp));
                        } else {
                            sel.invalid = true;
                        }
                    }
                    _ => {
                        sel.invalid = true;
                    }
                }
            }
            _ => {
                let s = i;
                while i < len && is_sel_ident(bytes[i]) {
                    i += 1;
                }
                if i > s {
                    sel.kind = Some(String::from(&chunk[s..i]));
                } else {
                    sel.invalid = true;
                    let step = chunk[i..].chars().next().map(char::len_utf8).unwrap_or(1);
                    i += step;
                }
            }
        }
    }
    sel
}

fn is_sel_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn trim_quotes(s: &str) -> String {
    let t = s
        .strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .or_else(|| s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
        .unwrap_or(s);
    String::from(t)
}

fn matches_complex(world: &RuntimeWorld, eid: u32, cx: &ComplexSelector) -> bool {
    let last_idx = cx.parts.len() - 1;
    matches_complex_at(world, eid, cx, last_idx)
}

fn matches_complex_at(
    world: &RuntimeWorld,
    eid: u32,
    cx: &ComplexSelector,
    part_idx: usize,
) -> bool {
    let Some(ent) = world.entities.get(&eid) else {
        return false;
    };
    if !matches_compound(world, ent, &cx.parts[part_idx]) {
        return false;
    }
    if part_idx == 0 {
        return true;
    }
    let comb = cx.combinators[part_idx - 1];
    match comb {
        Combinator::DirectChild => {
            if let Some(pid) = ent.parent {
                matches_complex_at(world, pid, cx, part_idx - 1)
            } else {
                false
            }
        }
        Combinator::Descendant => {
            let mut cur = ent.parent;
            let mut guard = 0usize;
            while let Some(pid) = cur {
                if matches_complex_at(world, pid, cx, part_idx - 1) {
                    return true;
                }
                guard += 1;
                if guard > world.entities.len() {
                    break;
                }
                cur = world.entities.get(&pid).and_then(|p| p.parent);
            }
            false
        }
        Combinator::AdjacentSibling => {
            let sibs = siblings_of(world, ent);
            if let Some(pos) = sibs.iter().position(|&id| id == eid)
                && pos > 0 {
                    return matches_complex_at(world, sibs[pos - 1], cx, part_idx - 1);
                }
            false
        }
        Combinator::GeneralSibling => {
            let sibs = siblings_of(world, ent);
            if let Some(pos) = sibs.iter().position(|&id| id == eid) {
                for &prev in &sibs[..pos] {
                    if matches_complex_at(world, prev, cx, part_idx - 1) {
                        return true;
                    }
                }
            }
            false
        }
    }
}

fn siblings_of(world: &RuntimeWorld, ent: &Entity) -> Vec<u32> {
    if let Some(pid) = ent.parent {
        world
            .entities
            .get(&pid)
            .map(|p| p.children.clone())
            .unwrap_or_default()
    } else {
        world
            .entity_order
            .iter()
            .copied()
            .filter(|id| world.entities.get(id).map(|e| e.parent.is_none()).unwrap_or(false))
            .collect()
    }
}

fn matches_compound(world: &RuntimeWorld, ent: &Entity, sel: &CompoundSelector) -> bool {
    if sel.invalid {
        return false;
    }
    if !sel.any
        && sel.kind.is_none()
        && sel.id.is_none()
        && sel.classes.is_empty()
        && sel.attrs.is_empty()
        && sel.pseudos.is_empty()
    {
        return false;
    }
    if let Some(ref k) = sel.kind
        && ent.kind != *k {
            return false;
        }
    if let Some(ref id) = sel.id
        && ent.dom_id != *id {
            return false;
        }
    for cls in &sel.classes {
        if !ent.classes.contains(cls) {
            return false;
        }
    }
    for (attr, op) in &sel.attrs {
        let actual: Option<DslValue> = match attr.as_str() {
            "role" => Some(DslValue::Text(ent.node.role.clone())),
            "aria_label" => Some(DslValue::Text(ent.node.aria_label.clone())),
            "focusable" => Some(DslValue::Bool(ent.node.focusable)),
            "z" => Some(DslValue::Number(ent.node.layout.depth_z())),
            "text" => ent.node.text.as_ref().map(|t| DslValue::Text(t.content.clone())),
            other => ent.attrs.get(other).cloned(),
        };
        let ok = match (op, actual) {
            (AttrOp::Exists, Some(_)) => true,
            (AttrOp::Eq(want), Some(v)) => {
                if let (Some(a), Ok(b)) = (v.as_f64(), want.parse::<f64>())
                    && a.is_finite()
                    && b.is_finite()
                {
                    vux_math::abs_f64(a - b) <= 1.0e-9
                } else {
                    v.to_display_string() == *want
                }
            }
            (AttrOp::NotEq(want), Some(v)) => {
                if let (Some(a), Ok(b)) = (v.as_f64(), want.parse::<f64>())
                    && a.is_finite()
                    && b.is_finite()
                {
                    vux_math::abs_f64(a - b) > 1.0e-9
                } else {
                    v.to_display_string() != *want
                }
            }
            (AttrOp::Gt(n), Some(v)) => v.as_f64().map(|x| x > *n).unwrap_or(false),
            (AttrOp::GtEq(n), Some(v)) => v.as_f64().map(|x| x >= *n).unwrap_or(false),
            (AttrOp::Lt(n), Some(v)) => v.as_f64().map(|x| x < *n).unwrap_or(false),
            (AttrOp::LtEq(n), Some(v)) => v.as_f64().map(|x| x <= *n).unwrap_or(false),
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    for ps in &sel.pseudos {
        let ok = match ps {
            PseudoSel::Visible => ent.visible,
            PseudoSel::Hidden => !ent.visible,
            PseudoSel::Focused => ent.focused,
            PseudoSel::Hovered => ent.hovered,
            PseudoSel::Active => ent.active,
            PseudoSel::Disabled => !ent.enabled,
            PseudoSel::Enabled => ent.enabled,
            PseudoSel::FirstChild => siblings_of(world, ent).first().copied() == Some(ent.id),
            PseudoSel::LastChild => siblings_of(world, ent).last().copied() == Some(ent.id),
            PseudoSel::InViewport(vp) => world.nav.pointer.viewport_id == *vp,
        };
        if !ok {
            return false;
        }
    }
    true
}

// ============================================================================
// jQuery-Style Fluent QuerySet API (`world.select("...").translate(...)...`)
// ============================================================================

/// Fluent batch manipulator over a live selection of VectorUX entities (`FR-DSL-04`).
pub struct QuerySet<'w> {
    world: &'w mut RuntimeWorld,
    ids: Vec<u32>,
}

impl RuntimeWorld {
    /// Selects all matching entities using CSS/UX selectors for fluent real-time manipulation!
    pub fn select(&mut self, selector: &str) -> QuerySet<'_> {
        let ids = match_selector(self, selector);
        QuerySet { world: self, ids }
    }
}

impl<'w> QuerySet<'w> {
    #[inline]
    pub fn count(&self) -> usize {
        self.ids.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    #[inline]
    pub fn ids(&self) -> &[u32] {
        &self.ids
    }

    #[inline]
    pub fn first_id(&self) -> Option<u32> {
        self.ids.first().copied()
    }

    /// Computes union 3D analytical AABB across all matched entities.
    pub fn bounds(&self) -> Option<Aabb3> {
        let segs = self.world.contour_segs();
        let mut union: Option<Aabb3> = None;
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get(&id) {
                let b = ent.aabb_3d(segs);
                union = Some(match union {
                    None => b,
                    Some(u) => Aabb3 {
                        min: Vec3::new(u.min.x.min(b.min.x), u.min.y.min(b.min.y), u.min.z.min(b.min.z)),
                        max: Vec3::new(u.max.x.max(b.max.x), u.max.y.max(b.max.y), u.max.z.max(b.max.z)),
                    },
                });
            }
        }
        union
    }

    /// Translates all matched entities by `(dx, dy, dz)` in real time.
    pub fn translate(self, dx: f64, dy: f64, dz: f64) -> Self {
        if !dx.is_finite() || !dy.is_finite() || !dz.is_finite() {
            return self;
        }
        let delta = Vec3::new(dx, dy, dz);
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                if let Some(g) = ent.node.geom {
                    if matches!(g, vux_math::PrimitiveGeom::ClosedContour2D { .. }) {
                        ent.node.transform.m[0][3] += dx;
                        ent.node.transform.m[1][3] += dy;
                    }
                    ent.node.geom = Some(translate_primitive_geom(g, delta));
                } else {
                    ent.node.transform.m[0][3] += dx;
                    ent.node.transform.m[1][3] += dy;
                    ent.node.transform.m[2][3] += dz;
                }
                match &mut ent.node.layout {
                    vux_render::LayoutRule::Fixed { x, y, depth_z, .. }
                    | vux_render::LayoutRule::StackRow { x, y, depth_z, .. }
                    | vux_render::LayoutRule::StackCol { x, y, depth_z, .. } => {
                        *x += dx;
                        *y += dy;
                        *depth_z += dz;
                    }
                    _ => {}
                }
            }
            let path = self.world.scope_path_for_entity(id);
            let enr = self.world.current_nav_enrichment(&path);
            let dom = self.world.entities.get(&id).map(|e| e.dom_id.clone());
            self.world.events.publish(
                EventKind::GeometryChanged,
                Some(id),
                dom,
                path,
                BTreeMap::new(),
                enr,
                None,
                None,
            );
        }
        self.world.pump_all();
        self
    }

    /// Moves all matched entities' top-left origin to `(x, y, z)`.
    pub fn move_to(self, x: f64, y: f64, z: f64) -> Self {
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return self;
        }
        let segs = self.world.contour_segs().to_vec();
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get(&id) {
                let aabb = ent.aabb_3d(&segs);
                let delta = Vec3::new(x - aabb.min.x, y - aabb.min.y, z - (aabb.min.z + aabb.max.z) * 0.5);
                if let Some(e) = self.world.entities.get_mut(&id) {
                    if let Some(g) = e.node.geom {
                        if matches!(g, vux_math::PrimitiveGeom::ClosedContour2D { .. }) {
                            e.node.transform.m[0][3] += delta.x;
                            e.node.transform.m[1][3] += delta.y;
                        }
                        e.node.geom = Some(translate_primitive_geom(g, delta));
                    } else {
                        e.node.transform.m[0][3] += delta.x;
                        e.node.transform.m[1][3] += delta.y;
                        e.node.transform.m[2][3] += delta.z;
                    }
                    match &mut e.node.layout {
                        vux_render::LayoutRule::Fixed { x: lx, y: ly, depth_z, .. }
                        | vux_render::LayoutRule::StackRow { x: lx, y: ly, depth_z, .. }
                        | vux_render::LayoutRule::StackCol { x: lx, y: ly, depth_z, .. } => {
                            *lx = x;
                            *ly = y;
                            *depth_z = z;
                        }
                        _ => {}
                    }
                }
                let path = self.world.scope_path_for_entity(id);
                let enr = self.world.current_nav_enrichment(&path);
                let dom = self.world.entities.get(&id).map(|e| e.dom_id.clone());
                self.world.events.publish(
                    EventKind::GeometryChanged,
                    Some(id),
                    dom,
                    path,
                    BTreeMap::new(),
                    enr,
                    None,
                    None,
                );
            }
        }
        self.world.pump_all();
        self
    }

    /// Applies non-uniform 3D scale `(sx, sy, sz)` to all matched entities.
    pub fn scale(self, sx: f64, sy: f64, sz: f64) -> Self {
        if !sx.is_finite() || !sy.is_finite() || !sz.is_finite() {
            return self;
        }
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                ent.node.transform.m[0][0] = sx.clamp(0.01, 100.0);
                ent.node.transform.m[1][1] = sy.clamp(0.01, 100.0);
                ent.node.transform.m[2][2] = sz.clamp(0.01, 100.0);
            }
            let path = self.world.scope_path_for_entity(id);
            let enr = self.world.current_nav_enrichment(&path);
            let dom = self.world.entities.get(&id).map(|e| e.dom_id.clone());
            self.world.events.publish(
                EventKind::GeometryChanged,
                Some(id),
                dom,
                path,
                BTreeMap::new(),
                enr,
                None,
                None,
            );
        }
        self.world.pump_all();
        self
    }

    /// Updates OKLCH fill paint across all matched entities.
    pub fn set_fill(self, color: OklchColor) -> Self {
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                ent.node.material.fill = PaintStyle::Solid(color);
                ent.node.material.opaque = color.a >= 0.999;
            }
        }
        self
    }

    /// Updates OKLCH stroke paint and stroke width across all matched entities.
    pub fn set_stroke(self, color: OklchColor, width: f64) -> Self {
        if !width.is_finite() {
            return self;
        }
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                ent.node.material.stroke = PaintStyle::Solid(color);
                ent.node.material.stroke_width = width.max(0.0);
            }
        }
        self
    }

    pub fn set_opacity(self, alpha: f64) -> Self {
        if !alpha.is_finite() {
            return self;
        }
        for &id in &self.ids {
            self.world
                .apply_entity_prop(id, "opacity", &DslValue::Number(alpha));
        }
        self
    }

    pub fn set_text(self, text: &str) -> Self {
        let v = DslValue::Text(String::from(text));
        for &id in &self.ids {
            self.world.apply_entity_prop(id, "text", &v);
        }
        self
    }

    pub fn add_class(self, class_name: &str) -> Self {
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id)
                && !ent.classes.iter().any(|c| c == class_name) {
                    ent.classes.push(String::from(class_name));
                }
        }
        self
    }

    pub fn remove_class(self, class_name: &str) -> Self {
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                ent.classes.retain(|c| c != class_name);
            }
        }
        self
    }

    pub fn toggle_class(self, class_name: &str) -> Self {
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                if ent.classes.iter().any(|c| c == class_name) {
                    ent.classes.retain(|c| c != class_name);
                } else {
                    ent.classes.push(String::from(class_name));
                }
            }
        }
        self
    }

    pub fn set_attr(self, key: &str, val: DslValue) -> Self {
        for &id in &self.ids {
            self.world.apply_entity_prop(id, key, &val);
        }
        self
    }

    pub fn show(self) -> Self {
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                ent.visible = true;
            }
        }
        self
    }

    pub fn hide(self) -> Self {
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                ent.visible = false;
            }
        }
        self
    }

    pub fn focus(self) -> Self {
        for ent in self.world.entities.values_mut() {
            ent.focused = false;
        }
        if let Some(&first) = self.ids.first() {
            if let Some(ent) = self.world.entities.get_mut(&first) {
                ent.focused = true;
                self.world.nav.pointer.focused_entity = Some(ent.dom_id.clone());
            }
            self.world
                .dispatch_event(EventKind::Focus, Some(first), BTreeMap::new());
        }
        self
    }

    pub fn morph_geom(self, geom: PrimitiveGeom) -> Self {
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                ent.node.geom = Some(geom);
            }
        }
        self
    }

    pub fn attach_spring(self, preset: SpringPreset, initial_offset: f64) -> Self {
        let init_st = vux_math::SpringState::new(Vec3::new(initial_offset, 0.0, 0.0), Vec3::ZERO);
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                ent.node.spring = Some(SpringBinding::from_preset(preset, init_st));
                ent.spring_state = Some(init_st);
                ent.spring_elapsed_s = 0.0;
                ent.spring_settled = false;
            }
        }
        self
    }

    pub fn attach_field(self, field: VectorFieldSpec) -> Self {
        for &id in &self.ids {
            if let Some(ent) = self.world.entities.get_mut(&id) {
                ent.node.field = Some(field);
            }
        }
        self
    }

    pub fn emit(self, kind: EventKind, payload: BTreeMap<String, DslValue>) -> Self {
        let ids = self.ids.clone();
        for id in ids {
            self.world
                .dispatch_event(kind.clone(), Some(id), payload.clone());
        }
        self
    }

    pub fn destroy(self) -> usize {
        let ids = self.ids.clone();
        let mut removed = 0usize;
        for id in ids {
            if self.world.destroy_entity(id) {
                removed += 1;
            }
        }
        removed
    }
}
