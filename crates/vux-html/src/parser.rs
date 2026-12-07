//! Strictly iterative (`#![no_std]` + `alloc`, zero recursion) WHATWG-subset HTML5 / SVG / MathML
//! tokenizer, DOM tree builder, and deterministic `VUX-CSS-3D` style parser & cascade solver
//! (`VUX-SPEC-03` §3.4.1).
//!
//! Survives adversarial depth-10,000+ HTML nesting, misnested tags (`<b><i></b></i>`),
//! NUL bytes (`\0`), and non-finite CSS literals (`width: 1e309px`) with zero panics and
//! zero stack overflow.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vux_font::TextDirection;
use vux_math::{
    Mat3, OklchColor, PI, Srgb8, Transform3D, Vec3, VuxDiagnostic, VuxError, VuxWarningCode,
    srgb8_to_oklch,
};

use crate::tags::{HtmlTag, InputType, InteractiveApiFlag, MathCoreTag, SvgCoreTag};

/// Maximum HTML DOM nesting depth before deterministic sibling clamping (`VUX-SPEC-03` §3.4.1).
pub const MAX_DOM_DEPTH: usize = 10_000;

/// Maximum `<iframe>` portal recursion depth (`VUX-SPEC-03` §3.4.1).
pub const MAX_IFRAME_DEPTH: u8 = 8;

/// Maximum SVG `<use>` reference nesting depth (`VUX-SPEC-03` §3.4.1).
pub const MAX_SVG_USE_DEPTH: u8 = 16;

/// WHATWG table `colspan`/`rowspan` hard ceiling (`DEF-P2-09`).
pub const MAX_TABLE_SPAN: u16 = 1_000;

/// Maximum CSS Grid track count allowed from `grid-template-columns`/`rows` (`DEF-RT-2A-06`).
pub const MAX_GRID_TRACKS: usize = 256;

/// Bounded finite CSS layout length ceiling preventing `+Inf`/`NaN` downstream arithmetic (`DEF-RT-2A-01`, `DEF-RT-2A-09`).
pub(crate) const MAX_CSS_LENGTH: f64 = 1.0e9;

/// Stable node handle indexing into `DomTree::nodes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct NodeId(pub u32);

impl NodeId {
    #[inline]
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }

    #[inline]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// Discriminated DOM node payload supporting HTML, SVG 2.0 Core, MathML Core, and text nodes.
#[derive(Debug, Clone, PartialEq)]
pub enum DomNodeKind {
    Document,
    Element {
        tag: HtmlTag,
        raw_tag: String,
        attrs: BTreeMap<String, String>,
    },
    SvgElement {
        tag: SvgCoreTag,
        raw_tag: String,
        attrs: BTreeMap<String, String>,
    },
    MathElement {
        tag: MathCoreTag,
        raw_tag: String,
        attrs: BTreeMap<String, String>,
    },
    Text(String),
}

/// Arena-allocated DOM node inside `DomTree` (flat indexed tree, zero `Rc`/recursion).
#[derive(Debug, Clone, PartialEq)]
pub struct DomNode {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub kind: DomNodeKind,
}

impl DomNode {
    /// Returns the `HtmlTag` if this node is an HTML element.
    #[inline]
    pub fn html_tag(&self) -> Option<HtmlTag> {
        match self.kind {
            DomNodeKind::Element { tag, .. } => Some(tag),
            _ => None,
        }
    }

    /// Returns the `SvgCoreTag` if this node is an SVG element.
    #[inline]
    pub fn svg_tag(&self) -> Option<SvgCoreTag> {
        match self.kind {
            DomNodeKind::SvgElement { tag, .. } => Some(tag),
            _ => None,
        }
    }

    /// Returns the `MathCoreTag` if this node is a MathML element.
    #[inline]
    pub fn math_tag(&self) -> Option<MathCoreTag> {
        match self.kind {
            DomNodeKind::MathElement { tag, .. } => Some(tag),
            _ => None,
        }
    }

    /// Returns the raw authored tag string if this node is an element.
    #[inline]
    pub fn raw_tag(&self) -> Option<&str> {
        match &self.kind {
            DomNodeKind::Element { raw_tag, .. }
            | DomNodeKind::SvgElement { raw_tag, .. }
            | DomNodeKind::MathElement { raw_tag, .. } => Some(raw_tag.as_str()),
            _ => None,
        }
    }

    /// Returns the deterministic attribute map if this node is an element.
    #[inline]
    pub fn attrs(&self) -> Option<&BTreeMap<String, String>> {
        match &self.kind {
            DomNodeKind::Element { attrs, .. }
            | DomNodeKind::SvgElement { attrs, .. }
            | DomNodeKind::MathElement { attrs, .. } => Some(attrs),
            _ => None,
        }
    }

    /// Looks up a lowercased attribute value by name.
    #[inline]
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs()?.get(name).map(String::as_str)
    }

    /// Returns `true` if the named attribute (including boolean attributes) is present.
    #[inline]
    pub fn has_attr(&self, name: &str) -> bool {
        self.attrs().is_some_and(|m| m.contains_key(name))
    }

    /// Returns the text payload if this node is a `DomNodeKind::Text`.
    #[inline]
    pub fn text(&self) -> Option<&str> {
        match &self.kind {
            DomNodeKind::Text(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Detects active 2025/2026 interactive HTML API flags on this node.
    pub fn interactive_flags(&self) -> InteractiveApiFlag {
        match &self.kind {
            DomNodeKind::Element { tag, attrs, .. } => {
                InteractiveApiFlag::from_html_attrs(*tag, attrs)
            }
            _ => InteractiveApiFlag::NONE,
        }
    }

    /// Returns the resolved `InputType` when this node is an HTML `<input>`.
    pub fn input_type(&self) -> Option<InputType> {
        match &self.kind {
            DomNodeKind::Element {
                tag: HtmlTag::Input,
                attrs,
                ..
            } => Some(InputType::from_attr(
                attrs.get("type").map_or("text", String::as_str),
            )),
            _ => None,
        }
    }

    /// Returns `true` when this element has the HTML `popover` attribute and is NOT currently open.
    #[inline]
    pub(crate) fn is_closed_popover(&self) -> bool {
        self.attrs().is_some_and(is_closed_popover_attrs)
    }
}

/// Returns `true` when a `popover` attribute map indicates an actively open popover.
#[inline]
pub(crate) fn is_popover_open_attrs(attrs: &BTreeMap<String, String>) -> bool {
    attrs.contains_key("open")
        || attrs
            .get("data-popover-open")
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
        || attrs
            .get("aria-expanded")
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

/// Returns `true` when an element declares `popover` without an open indicator.
#[inline]
pub(crate) fn is_closed_popover_attrs(attrs: &BTreeMap<String, String>) -> bool {
    attrs.contains_key("popover") && !is_popover_open_attrs(attrs)
}

/// Simple parsed `<style>` rule (`selector { declarations }`).
#[derive(Debug, Clone, PartialEq)]
pub struct CssRule {
    pub selector: String,
    pub declarations: String,
}

/// Flat arena DOM document (`DomTree` / `DomDocument`).
#[derive(Debug, Clone, PartialEq)]
pub struct DomTree {
    pub nodes: Vec<DomNode>,
    pub root: NodeId,
    /// Deterministic `#id -> NodeId` index for `<label for>`, `commandfor`, `popovertarget`, `<use href>`.
    pub id_index: BTreeMap<String, NodeId>,
    /// Maximum element depth observed during iterative parsing.
    pub max_depth_observed: usize,
    /// Parsed `<style>` stylesheet rules in document order.
    pub stylesheet_rules: Vec<CssRule>,
}

/// Canonical alias matching parser contract naming (`DomDocument == DomTree`).
pub type DomDocument = DomTree;

impl DomTree {
    /// Fetches a node by `NodeId`.
    #[inline]
    pub fn get(&self, id: NodeId) -> Option<&DomNode> {
        self.nodes.get(id.as_usize())
    }

    /// Fetches the first element matching HTML `id="..."` (strips optional leading `#`).
    #[inline]
    pub fn get_by_html_id(&self, html_id: &str) -> Option<&DomNode> {
        let key = html_id.strip_prefix('#').unwrap_or(html_id);
        let id = *self.id_index.get(key)?;
        self.get(id)
    }

    /// Returns the direct child slice for `id`.
    #[inline]
    pub fn children_of(&self, id: NodeId) -> &[NodeId] {
        self.get(id).map_or(&[], |n| n.children.as_slice())
    }

    /// Iteratively concatenates all descendant `DomNodeKind::Text` payloads (zero recursion!).
    pub fn collect_text_content(&self, root_id: NodeId) -> String {
        let mut out = String::new();
        let mut stack: Vec<NodeId> = Vec::with_capacity(16);
        stack.push(root_id);

        while let Some(cur) = stack.pop() {
            let Some(node) = self.get(cur) else {
                continue;
            };
            match &node.kind {
                DomNodeKind::Text(t) => out.push_str(t),
                DomNodeKind::Element {
                    tag: HtmlTag::Script | HtmlTag::Style | HtmlTag::Template,
                    ..
                } if cur != root_id => {}
                _ => {
                    for &child in node.children.iter().rev() {
                        stack.push(child);
                    }
                }
            }
        }
        out
    }

    /// Redacts the `value` attribute of every `<input type="password">` node in-place using
    /// equal-character-count `'•'` (`U+2022`) masks so zero cleartext password bytes survive
    /// anywhere in `SceneIr::dom` (`DEF-RT-2A-07`).
    pub fn redact_password_values(&mut self) {
        for node in &mut self.nodes {
            if let DomNodeKind::Element {
                tag: HtmlTag::Input,
                attrs,
                ..
            } = &mut node.kind
                && InputType::from_attr(attrs.get("type").map_or("text", String::as_str))
                    == InputType::Password
                && let Some(val) = attrs.get_mut("value")
            {
                *val = crate::aria::VuxAriaNode::mask_password_str(val);
            }
        }
    }
}

// ============================================================================
// Strictly Iterative HTML5 / SVG / MathML Tokenizer & Tree Builder
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Namespace {
    Html,
    Svg,
    Math,
}

#[derive(Debug, Clone)]
struct OpenElement {
    node_id: NodeId,
    raw_tag_lower: String,
    ns: Namespace,
}

/// Parses an HTML5 / SVG / MathML document strictly iteratively (zero recursion!).
pub fn parse_html(input: &str) -> Result<DomDocument, VuxError> {
    let mut diag = Vec::new();
    parse_html_with_diagnostics(input, &mut diag)
}

/// Parses an HTML5 / SVG / MathML document strictly iteratively, recording non-fatal
/// diagnostics (such as `DepthCapExceeded` beyond `MAX_DOM_DEPTH`).
pub fn parse_html_with_diagnostics(
    input: &str,
    diag: &mut Vec<VuxDiagnostic>,
) -> Result<DomTree, VuxError> {
    let mut nodes: Vec<DomNode> = Vec::with_capacity(64);
    let root = NodeId(0);
    nodes.push(DomNode {
        id: root,
        parent: None,
        children: Vec::new(),
        kind: DomNodeKind::Document,
    });

    let mut id_index: BTreeMap<String, NodeId> = BTreeMap::new();
    let mut stylesheet_rules: Vec<CssRule> = Vec::new();
    let mut open_stack: Vec<OpenElement> = Vec::with_capacity(64);
    let mut open_tag_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut template_depth: usize = 0;
    let mut max_depth_observed: usize = 0;
    let mut depth_cap_reported = false;

    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;

    while pos < len {
        // Check if current open element is raw-text (<script>/<style>) or RCDATA (<title>/<textarea>)
        if let Some(top) = open_stack.last()
            && top.ns == Namespace::Html
            && let Some(top_tag) = HtmlTag::try_from_str_lowercase(&top.raw_tag_lower)
            && (top_tag.is_raw_text() || top_tag.is_rcdata())
        {
            let close_tag = top.raw_tag_lower.clone();
            let top_node_id = top.node_id;
            let raw_start = pos;
            let end_pos = find_closing_tag_ci(input, pos, &close_tag);
            let raw_slice = match end_pos {
                Some((tag_start, after_tag)) => {
                    pos = after_tag;
                    &input[raw_start..tag_start]
                }
                None => {
                    pos = len;
                    &input[raw_start..len]
                }
            };
            let cleaned = if top_tag.is_rcdata() {
                decode_html_entities(&sanitize_nul(raw_slice))
            } else {
                sanitize_nul(raw_slice)
            };
            if !cleaned.is_empty() {
                // DEF-RT-2A-05: Strict `<template>` inertness — never harvest `<style>` rules inside `<template>`.
                if top_tag == HtmlTag::Style && template_depth == 0 {
                    parse_stylesheet_rules(&cleaned, &mut stylesheet_rules);
                }
                let text_id = push_node(&mut nodes, top_node_id, DomNodeKind::Text(cleaned))?;
                let _ = text_id;
            }
            if end_pos.is_some()
                && let Some(popped) = open_stack.pop()
            {
                if let Some(cnt) = open_tag_counts.get_mut(&popped.raw_tag_lower) {
                    *cnt = cnt.saturating_sub(1);
                    if *cnt == 0 {
                        open_tag_counts.remove(&popped.raw_tag_lower);
                    }
                }
                if popped.ns == Namespace::Html && popped.raw_tag_lower == "template" {
                    template_depth = template_depth.saturating_sub(1);
                }
            }
            continue;
        }

        if bytes[pos] == b'<' {
            // Comment: <!-- ... -->
            if input[pos..].starts_with("<!--") {
                if let Some(end_rel) = input[pos + 4..].find("-->") {
                    pos = pos + 4 + end_rel + 3;
                } else {
                    pos = len;
                }
                continue;
            }

            // CDATA: <![CDATA[ ... ]]>
            if input[pos..].starts_with("<![CDATA[") {
                let cdata_start = pos + 9;
                let text = if let Some(end_rel) = input[cdata_start..].find("]]>") {
                    pos = cdata_start + end_rel + 3;
                    sanitize_nul(&input[cdata_start..cdata_start + end_rel])
                } else {
                    pos = len;
                    sanitize_nul(&input[cdata_start..len])
                };
                if !text.is_empty() {
                    let parent = open_stack.last().map_or(root, |e| e.node_id);
                    push_node(&mut nodes, parent, DomNodeKind::Text(text))?;
                }
                continue;
            }

            // DOCTYPE / XML processing instruction / bogus <!...> or <?...>
            if pos + 1 < len && (bytes[pos + 1] == b'!' || bytes[pos + 1] == b'?') {
                if let Some(gt_rel) = input[pos + 2..].find('>') {
                    pos = pos + 2 + gt_rel + 1;
                } else {
                    pos = len;
                }
                continue;
            }

            // Closing tag: </tagname ...>
            if pos + 1 < len && bytes[pos + 1] == b'/' {
                let mut cur = pos + 2;
                while cur < len && bytes[cur].is_ascii_whitespace() {
                    cur += 1;
                }
                let name_start = cur;
                while cur < len
                    && !bytes[cur].is_ascii_whitespace()
                    && bytes[cur] != b'>'
                    && bytes[cur] != b'/'
                {
                    cur += 1;
                }
                let close_lower = ascii_lowercase(&input[name_start..cur]);
                // Advance to '>'
                while cur < len && bytes[cur] != b'>' {
                    cur += 1;
                }
                pos = if cur < len { cur + 1 } else { len };

                if !close_lower.is_empty() && open_tag_counts.get(&close_lower).copied().unwrap_or(0) > 0 {
                    // O(1)-guarded unwind: only scan open_stack when close_lower is actually open
                    // (eliminates O(N^2) CPU DoS from thousands of unmatched closing tags).
                    if let Some(new_len) = open_stack
                        .iter()
                        .rposition(|e| e.raw_tag_lower == close_lower)
                    {
                        for popped in open_stack.drain(new_len..) {
                            if let Some(cnt) = open_tag_counts.get_mut(&popped.raw_tag_lower) {
                                *cnt = cnt.saturating_sub(1);
                                if *cnt == 0 {
                                    open_tag_counts.remove(&popped.raw_tag_lower);
                                }
                            }
                            if popped.ns == Namespace::Html && popped.raw_tag_lower == "template" {
                                template_depth = template_depth.saturating_sub(1);
                            }
                        }
                    }
                }
                continue;
            }

            // Opening tag: <tagname attr="val" ... [/]>
            if pos + 1 < len && is_tag_name_start(bytes[pos + 1]) {
                let mut cur = pos + 1;
                let name_start = cur;
                while cur < len
                    && !bytes[cur].is_ascii_whitespace()
                    && bytes[cur] != b'>'
                    && bytes[cur] != b'/'
                {
                    cur += 1;
                }
                let raw_tag = sanitize_nul(&input[name_start..cur]);
                let raw_tag_lower = ascii_lowercase(&raw_tag);

                let (attrs, self_closing, next_pos) = parse_attributes(input, cur);
                pos = next_pos;

                let active_ns = open_stack.last().map_or(Namespace::Html, |e| e.ns);

                // Determine node kind & child namespace
                let (kind, child_ns, is_void_html) = match active_ns {
                    Namespace::Html => {
                        let html_tag = HtmlTag::from_str_lowercase(&raw_tag_lower);
                        let next_ns = match html_tag {
                            HtmlTag::Svg => Namespace::Svg,
                            HtmlTag::Math => Namespace::Math,
                            _ => Namespace::Html,
                        };
                        let void_flag = html_tag.is_void();
                        (
                            DomNodeKind::Element {
                                tag: html_tag,
                                raw_tag: raw_tag.clone(),
                                attrs,
                            },
                            next_ns,
                            void_flag,
                        )
                    }
                    Namespace::Svg => {
                        if raw_tag_lower == "foreignobject" {
                            let html_tag = HtmlTag::Div;
                            (
                                DomNodeKind::Element {
                                    tag: html_tag,
                                    raw_tag: raw_tag.clone(),
                                    attrs,
                                },
                                Namespace::Html,
                                false,
                            )
                        } else if let Some(svg_tag) = SvgCoreTag::from_str_case_insensitive(&raw_tag)
                        {
                            (
                                DomNodeKind::SvgElement {
                                    tag: svg_tag,
                                    raw_tag: raw_tag.clone(),
                                    attrs,
                                },
                                Namespace::Svg,
                                false,
                            )
                        } else {
                            // Unrecognized SVG child (e.g. <filter>/<feGaussianBlur>) preserved as HTML custom/span
                            // or SVG container so w5 can emit UnsupportedPixelFilter cleanly.
                            (
                                DomNodeKind::Element {
                                    tag: HtmlTag::from_str_lowercase(&raw_tag_lower),
                                    raw_tag: raw_tag.clone(),
                                    attrs,
                                },
                                Namespace::Svg,
                                false,
                            )
                        }
                    }
                    Namespace::Math => {
                        if let Some(math_tag) = MathCoreTag::from_str_lowercase(&raw_tag_lower) {
                            (
                                DomNodeKind::MathElement {
                                    tag: math_tag,
                                    raw_tag: raw_tag.clone(),
                                    attrs,
                                },
                                Namespace::Math,
                                false,
                            )
                        } else {
                            (
                                DomNodeKind::Element {
                                    tag: HtmlTag::from_str_lowercase(&raw_tag_lower),
                                    raw_tag: raw_tag.clone(),
                                    attrs,
                                },
                                Namespace::Math,
                                false,
                            )
                        }
                    }
                };

                // Handle implicit close for common HTML elements like <p> before block, <li> inside <li>, <option> inside <option>
                if active_ns == Namespace::Html
                    && let Some(top) = open_stack.last()
                    && top.ns == Namespace::Html
                    && should_implicitly_close(&top.raw_tag_lower, &raw_tag_lower)
                    && let Some(popped) = open_stack.pop()
                {
                    if let Some(cnt) = open_tag_counts.get_mut(&popped.raw_tag_lower) {
                        *cnt = cnt.saturating_sub(1);
                        if *cnt == 0 {
                            open_tag_counts.remove(&popped.raw_tag_lower);
                        }
                    }
                    if popped.ns == Namespace::Html && popped.raw_tag_lower == "template" {
                        template_depth = template_depth.saturating_sub(1);
                    }
                }

                // Enforce MAX_DOM_DEPTH without stack overflow
                let parent_id = if open_stack.len() >= MAX_DOM_DEPTH {
                    if !depth_cap_reported {
                        depth_cap_reported = true;
                        diag.push(VuxDiagnostic {
                            code: VuxWarningCode::DepthCapExceeded,
                            node_id: open_stack.last().map_or(0, |e| e.node_id.0),
                            metric_a: (open_stack.len() + 1) as f64,
                            metric_b: MAX_DOM_DEPTH as f64,
                        });
                    }
                    // Attach as sibling of deepest allowed element
                    if open_stack.len() >= 2 {
                        open_stack[MAX_DOM_DEPTH - 1].node_id
                    } else {
                        root
                    }
                } else {
                    open_stack.last().map_or(root, |e| e.node_id)
                };

                // Record `#id` in deterministic BTreeMap index (first occurrence wins).
                // DEF-RT-2A-05: Never register `#id` attributes from inert `<template>` descendants!
                // (The `<template id="...">` element itself sits at `template_depth == 0` so it remains addressable.)
                let html_id_attr = if template_depth == 0 {
                    match &kind {
                        DomNodeKind::Element { attrs, .. }
                        | DomNodeKind::SvgElement { attrs, .. }
                        | DomNodeKind::MathElement { attrs, .. } => attrs.get("id").cloned(),
                        _ => None,
                    }
                } else {
                    None
                };

                let node_id = push_node(&mut nodes, parent_id, kind)?;

                if let Some(id_val) = html_id_attr
                    && !id_val.is_empty()
                {
                    id_index.entry(id_val).or_insert(node_id);
                }

                let should_push = !self_closing && !is_void_html && open_stack.len() < MAX_DOM_DEPTH;
                if should_push {
                    if child_ns == Namespace::Html && raw_tag_lower == "template" {
                        template_depth = template_depth.saturating_add(1);
                    }
                    *open_tag_counts.entry(raw_tag_lower.clone()).or_insert(0) += 1;
                    open_stack.push(OpenElement {
                        node_id,
                        raw_tag_lower,
                        ns: child_ns,
                    });
                    if open_stack.len() > max_depth_observed {
                        max_depth_observed = open_stack.len();
                    }
                } else if open_stack.len() + 1 > max_depth_observed {
                    max_depth_observed = (open_stack.len() + 1).min(MAX_DOM_DEPTH);
                }
                continue;
            }
        }

        // Text token up to next '<' (or single '<' if stray)
        let text_start = pos;
        if bytes[pos] == b'<' {
            pos += 1;
        }
        while pos < len && bytes[pos] != b'<' {
            pos += 1;
        }
        let raw_text = &input[text_start..pos];
        let decoded = decode_html_entities(&sanitize_nul(raw_text));
        if !decoded.is_empty() {
            let parent_id = open_stack.last().map_or(root, |e| e.node_id);
            push_node(&mut nodes, parent_id, DomNodeKind::Text(decoded))?;
        }
    }

    Ok(DomTree {
        nodes,
        root,
        id_index,
        max_depth_observed,
        stylesheet_rules,
    })
}

const MAX_DOM_NODES: usize = 65_536;

fn push_node(
    nodes: &mut Vec<DomNode>,
    parent_id: NodeId,
    kind: DomNodeKind,
) -> Result<NodeId, VuxError> {
    if nodes.len() >= MAX_DOM_NODES {
        return Err(VuxError::ResourceLimitExceeded {
            limit: MAX_DOM_NODES,
            requested: nodes.len() + 1,
        });
    }
    let raw_id = u32::try_from(nodes.len()).map_err(|_| VuxError::ResourceLimitExceeded {
        limit: MAX_DOM_NODES,
        requested: nodes.len(),
    })?;
    let id = NodeId(raw_id);
    nodes.push(DomNode {
        id,
        parent: Some(parent_id),
        children: Vec::new(),
        kind,
    });
    if let Some(parent) = nodes.get_mut(parent_id.as_usize()) {
        parent.children.push(id);
    }
    Ok(id)
}

#[inline]
fn is_tag_name_start(b: u8) -> bool {
    b.is_ascii_alphabetic()
}

fn should_implicitly_close(open_tag: &str, next_tag: &str) -> bool {
    match open_tag {
        "li" => next_tag == "li",
        "option" => next_tag == "option" || next_tag == "optgroup",
        "dt" | "dd" => next_tag == "dt" || next_tag == "dd",
        "tr" => next_tag == "tr",
        "td" | "th" => next_tag == "td" || next_tag == "th" || next_tag == "tr",
        "p" => matches!(
            next_tag,
            "address"
                | "article"
                | "aside"
                | "blockquote"
                | "details"
                | "div"
                | "dl"
                | "fieldset"
                | "figcaption"
                | "figure"
                | "footer"
                | "form"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "header"
                | "hgroup"
                | "hr"
                | "main"
                | "menu"
                | "nav"
                | "ol"
                | "p"
                | "pre"
                | "search"
                | "section"
                | "table"
                | "ul"
        ),
        _ => false,
    }
}

fn find_closing_tag_ci(input: &str, start: usize, tag_lower: &str) -> Option<(usize, usize)> {
    let bytes = input.as_bytes();
    let tag_bytes = tag_lower.as_bytes();
    let tlen = tag_bytes.len();
    let len = bytes.len();
    let mut i = start;
    while i + 2 + tlen <= len {
        if bytes[i] == b'<' && bytes[i + 1] == b'/' {
            let mut matched = true;
            for k in 0..tlen {
                if bytes[i + 2 + k].to_ascii_lowercase() != tag_bytes[k] {
                    matched = false;
                    break;
                }
            }
            if matched {
                let after_name = i + 2 + tlen;
                if after_name < len
                    && (bytes[after_name] == b'>'
                        || bytes[after_name].is_ascii_whitespace()
                        || bytes[after_name] == b'/')
                {
                    let mut gt = after_name;
                    while gt < len && bytes[gt] != b'>' {
                        gt += 1;
                    }
                    let next = if gt < len { gt + 1 } else { len };
                    return Some((i, next));
                }
            }
        }
        i += 1;
    }
    None
}

fn parse_attributes(input: &str, start: usize) -> (BTreeMap<String, String>, bool, usize) {
    let mut attrs = BTreeMap::new();
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut cur = start;
    let mut self_closing = false;

    while cur < len {
        while cur < len && bytes[cur].is_ascii_whitespace() {
            cur += 1;
        }
        if cur >= len {
            break;
        }
        if bytes[cur] == b'>' {
            cur += 1;
            break;
        }
        if bytes[cur] == b'/' {
            self_closing = true;
            cur += 1;
            if cur < len && bytes[cur] == b'>' {
                cur += 1;
                break;
            }
            continue;
        }

        // Attribute name
        let name_start = cur;
        while cur < len
            && !bytes[cur].is_ascii_whitespace()
            && bytes[cur] != b'='
            && bytes[cur] != b'>'
            && bytes[cur] != b'/'
        {
            cur += 1;
        }
        let name = ascii_lowercase(&sanitize_nul(&input[name_start..cur]));
        if name.is_empty() {
            cur += 1;
            continue;
        }

        while cur < len && bytes[cur].is_ascii_whitespace() {
            cur += 1;
        }

        let value = if cur < len && bytes[cur] == b'=' {
            cur += 1;
            while cur < len && bytes[cur].is_ascii_whitespace() {
                cur += 1;
            }
            if cur < len && (bytes[cur] == b'"' || bytes[cur] == b'\'') {
                let quote = bytes[cur];
                cur += 1;
                let v_start = cur;
                while cur < len && bytes[cur] != quote {
                    cur += 1;
                }
                let raw_val = &input[v_start..cur];
                if cur < len {
                    cur += 1;
                }
                decode_html_entities(&sanitize_nul(raw_val))
            } else {
                let v_start = cur;
                while cur < len
                    && !bytes[cur].is_ascii_whitespace()
                    && bytes[cur] != b'>'
                {
                    if bytes[cur] == b'/' && cur + 1 < len && bytes[cur + 1] == b'>' {
                        break;
                    }
                    cur += 1;
                }
                decode_html_entities(&sanitize_nul(&input[v_start..cur]))
            }
        } else {
            // Boolean attribute present with empty string value per WHATWG
            String::new()
        };

        attrs.entry(name).or_insert(value);
    }

    (attrs, self_closing, cur)
}

fn sanitize_nul(s: &str) -> String {
    if !s.as_bytes().contains(&0) {
        return String::from(s);
    }
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch == '\0' {
            out.push('\u{FFFD}');
        } else {
            out.push(ch);
        }
    }
    out
}

fn ascii_lowercase(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        out.push(ch.to_ascii_lowercase());
    }
    out
}

/// Decodes common HTML5 named & numeric character references safely (zero panic on malformed `&`).
pub fn decode_html_entities(s: &str) -> String {
    if !s.as_bytes().contains(&b'&') {
        return String::from(s);
    }
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        if bytes[i] == b'&' {
            // Bounded O(1) scan of at most 13 bytes (eliminates O(N^2) CPU DoS on `"&".repeat(262_144)`)
            let scan_end = (i + 1 + 13).min(len);
            if let Some(semi_rel) = bytes[i + 1..scan_end].iter().position(|&b| b == b';')
                && semi_rel <= 12
                && let Ok(entity) = core::str::from_utf8(&bytes[i + 1..i + 1 + semi_rel])
                && let Some(ch) = resolve_entity(entity)
            {
                out.push(ch);
                i += semi_rel + 2;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap_or('\u{FFFD}');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn resolve_entity(entity: &str) -> Option<char> {
    if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
        let cp = u32::from_str_radix(hex, 16).ok()?;
        if cp == 0 {
            return Some('\u{FFFD}');
        }
        return char::from_u32(cp);
    }
    if let Some(dec) = entity.strip_prefix('#') {
        let cp = dec.parse::<u32>().ok()?;
        if cp == 0 {
            return Some('\u{FFFD}');
        }
        return char::from_u32(cp);
    }
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{00A0}'),
        "mdash" => Some('\u{2014}'),
        "ndash" => Some('\u{2013}'),
        "hellip" => Some('\u{2026}'),
        "times" => Some('\u{00D7}'),
        "divide" => Some('\u{00F7}'),
        "plusmn" => Some('\u{00B1}'),
        "deg" => Some('\u{00B0}'),
        "infin" => Some('\u{221E}'),
        "pi" => Some('\u{03C0}'),
        _ => None,
    }
}

/// Strips CSS `/* ... */` comments iteratively while preserving quoted strings (e.g. `content: "/*"`).
/// Strips CSS `/* ... */` comments outside quoted strings.
///
/// - `emit_space_always = true` (declarations): replaces each comment with `' '` so adjacent
///   tokens like `10px/*c*/20px`, `10px/*c*/.5em`, or `120px/*c*/!important` never fuse.
/// - `emit_space_always = false` (selector preludes): omits synthetic whitespace before compound
///   selector punctuation (`.`, `#`, `:`, `[`, `,`, `{`, `;`, `)`) so `div/*card*/.box` stays
///   compound `div.box`, while emitting `' '` between adjacent ident tokens (`div/*c*/span`).
fn strip_css_comments(css: &str, emit_space_always: bool) -> String {
    let mut cleaned = String::with_capacity(css.len());
    let bytes = css.as_bytes();
    let mut i = 0usize;
    let mut quote: u8 = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == b'\\' && i + 1 < bytes.len() {
                cleaned.push('\\');
                i += 1;
                let ch = css[i..].chars().next().unwrap_or(' ');
                cleaned.push(ch);
                i += ch.len_utf8();
                continue;
            }
            if b == quote {
                quote = 0;
            }
            let ch = css[i..].chars().next().unwrap_or(' ');
            cleaned.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = b;
            cleaned.push(b as char);
            i += 1;
        } else if i + 1 < bytes.len() && b == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            if emit_space_always {
                cleaned.push(' ');
            } else {
                // Consume contiguous `/*...*/` comments before inspecting the next non-comment
                // byte so `div/*a*//*b*/.box` stays compound `div.box` while `div/*a*/ /*b*/.box`
                // preserves the real intervening whitespace.
                while i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    i += 2;
                    while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                        i += 1;
                    }
                    i = (i + 2).min(bytes.len());
                }
                let prev_no_space = cleaned.is_empty()
                    || cleaned.as_bytes().last().is_some_and(|&p| {
                        p.is_ascii_whitespace()
                            || matches!(
                                p,
                                b'.' | b'#' | b':' | b'[' | b',' | b'{' | b';' | b'(' | b'>' | b'+' | b'~'
                            )
                    });
                let next_no_space = bytes.get(i).is_none_or(|&nb| {
                    nb.is_ascii_whitespace()
                        || matches!(
                            nb,
                            b'.' | b'#' | b':' | b'[' | b',' | b'{' | b';' | b')' | b'>' | b'+' | b'~'
                        )
                });
                if !prev_no_space && !next_no_space {
                    cleaned.push(' ');
                }
            }
        } else {
            let ch = css[i..].chars().next().unwrap_or(' ');
            cleaned.push(ch);
            i += ch.len_utf8();
        }
    }
    cleaned
}

fn parse_stylesheet_rules(css: &str, out: &mut Vec<CssRule>) {
    // Brace-depth-aware, quote-aware, comment-aware CSS parser cleanly handling semicolon `@`-rules
    // (`@charset`, `@import`, `@layer a, b;`), quoted braces (`content: "}"`), comments in compound
    // selectors (`div/*card*/.box`), and nested `@media`/`@supports`/`@layer`.
    fn parse_rules_inner(src: &str, out: &mut Vec<CssRule>, depth: u8) {
        if depth > 8 {
            return;
        }
        let bytes = src.as_bytes();
        let mut pos = 0usize;
        while pos < bytes.len() {
            while pos < bytes.len() {
                if bytes[pos].is_ascii_whitespace() {
                    pos += 1;
                } else if pos + 1 < bytes.len() && bytes[pos] == b'/' && bytes[pos + 1] == b'*' {
                    pos += 2;
                    while pos + 1 < bytes.len() && !(bytes[pos] == b'*' && bytes[pos + 1] == b'/') {
                        pos += 1;
                    }
                    pos = (pos + 2).min(bytes.len());
                } else {
                    break;
                }
            }
            if pos >= bytes.len() {
                break;
            }
            // Scan prelude respecting quoted strings and `/*...*/` comments so `;` terminates
            // statement at-rules (`@charset "UTF-8";`, `@import ...;`, `@layer reset, base;`).
            let is_at_rule = bytes[pos] == b'@';
            let mut cur = pos;
            let mut quote: u8 = 0;
            let mut open_idx = None;
            let mut semi_end = None;
            while cur < bytes.len() {
                let b = bytes[cur];
                if quote != 0 {
                    if b == b'\\' && cur + 1 < bytes.len() {
                        cur += 2;
                        continue;
                    }
                    if b == quote {
                        quote = 0;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = b;
                } else if cur + 1 < bytes.len() && b == b'/' && bytes[cur + 1] == b'*' {
                    cur += 2;
                    while cur + 1 < bytes.len() && !(bytes[cur] == b'*' && bytes[cur + 1] == b'/') {
                        cur += 1;
                    }
                    cur = (cur + 2).min(bytes.len());
                    continue;
                } else if b == b'{' {
                    open_idx = Some(cur);
                    break;
                } else if is_at_rule && b == b';' {
                    semi_end = Some(cur);
                    break;
                }
                cur += 1;
            }
            if let Some(semi) = semi_end {
                pos = semi + 1;
                continue;
            }
            let Some(open_idx) = open_idx else {
                break;
            };
            let header_clean = strip_css_comments(&src[pos..open_idx], false);
            let header = header_clean.trim();
            // Find matching closing '}' respecting nested braces, quoted strings, and `/*...*/` comments
            let mut bdepth = 1usize;
            let mut cur = open_idx + 1;
            let mut close_idx = None;
            let mut bquote: u8 = 0;
            while cur < bytes.len() {
                let b = bytes[cur];
                if bquote != 0 {
                    if b == b'\\' && cur + 1 < bytes.len() {
                        cur += 2;
                        continue;
                    }
                    if b == bquote {
                        bquote = 0;
                    }
                } else if b == b'"' || b == b'\'' {
                    bquote = b;
                } else if cur + 1 < bytes.len() && b == b'/' && bytes[cur + 1] == b'*' {
                    cur += 2;
                    while cur + 1 < bytes.len() && !(bytes[cur] == b'*' && bytes[cur + 1] == b'/') {
                        cur += 1;
                    }
                    cur = (cur + 2).min(bytes.len());
                    continue;
                } else if b == b'{' {
                    bdepth += 1;
                } else if b == b'}' {
                    bdepth -= 1;
                    if bdepth == 0 {
                        close_idx = Some(cur);
                        break;
                    }
                }
                cur += 1;
            }
            let Some(c_idx) = close_idx else {
                break;
            };
            let raw_body = src[open_idx + 1..c_idx].trim();
            if header.starts_with('@') {
                // Unwrap conditional blocks like `@media` / `@supports`; skip `@keyframes` / `@font-face`
                let h_low = ascii_lowercase(header);
                if h_low.starts_with("@media")
                    || h_low.starts_with("@supports")
                    || h_low.starts_with("@layer")
                {
                    parse_rules_inner(raw_body, out, depth + 1);
                }
            } else if !header.is_empty() && !raw_body.is_empty() {
                let body_clean = strip_css_comments(raw_body, true);
                let body = body_clean.trim();
                if !body.is_empty() {
                    for sel in header.split(',') {
                        let s = sel.trim();
                        if !s.is_empty() {
                            out.push(CssRule {
                                selector: String::from(s),
                                declarations: String::from(body),
                            });
                        }
                    }
                }
            }
            pos = c_idx + 1;
        }
    }
    parse_rules_inner(css, out, 0);
}

// ============================================================================
// Frozen VUX-CSS-3D Computed Style Model & Deterministic Parser
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CssDisplay {
    Block,
    Inline,
    InlineBlock,
    Flex,
    Grid,
    Table,
    None,
    Contents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CssVisibility {
    Visible,
    Hidden,
    Collapse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexDirection {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexWrap {
    NoWrap,
    Wrap,
    WrapReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignItems {
    Stretch,
    FlexStart,
    FlexEnd,
    Center,
    Baseline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JustifyContent {
    FlexStart,
    FlexEnd,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderStyle {
    None,
    Solid,
    Dashed,
    Dotted,
    Double,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Start,
    End,
    Left,
    Right,
    Center,
    Justify,
}

/// Complete normative `VUX-CSS-3D` computed style per DOM node (`VUX-SPEC-03` §3.4.1).
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedStyle3D {
    pub display: CssDisplay,
    pub visibility: CssVisibility,
    pub flex_dir: FlexDirection,
    pub flex_wrap: FlexWrap,
    pub flex_grow: f64,
    pub flex_shrink: f64,
    /// Track widths: positive = px/em fixed width, negative = `-fr` proportional track.
    pub grid_template_cols: Vec<f64>,
    pub grid_template_rows: Vec<f64>,
    pub align_items: AlignItems,
    pub justify_content: JustifyContent,
    pub gap: [f64; 2],
    pub size: [Option<f64>; 2],
    /// Percentage `[width%, height%]` resolved dynamically against parent containing block in `layout3d`.
    pub size_pct: [Option<f64>; 2],
    pub depth: Option<f64>,
    pub min_size: [Option<f64>; 2],
    pub min_size_pct: [Option<f64>; 2],
    pub max_size: [Option<f64>; 2],
    pub max_size_pct: [Option<f64>; 2],
    /// `[top, right, bottom, left]` in logical px.
    pub margin: [f64; 4],
    /// `[top, right, bottom, left]` in logical px.
    pub padding: [f64; 4],
    pub border_width: f64,
    pub border_radius: f64,
    pub border_style: BorderStyle,
    pub border_color: OklchColor,
    pub color: OklchColor,
    pub background: OklchColor,
    pub opacity: f64,
    pub font_size: f64,
    pub font_weight: u16,
    pub slant_rad: f64,
    pub line_height: f64,
    pub letter_spacing: f64,
    pub text_align: TextAlign,
    pub direction: TextDirection,
    pub z_index: i32,
    /// Custom `--vux-depth` / `depth` volumetric extrusion thickness.
    pub vux_depth: f64,
    /// Explicit Z translation (`translate-z` / `translateZ`).
    pub translate_z: f64,
    /// Explicit Euler XYZ rotations in radians (`rotate-x`, `rotate-y`, `rotate-z`).
    pub rotate_xyz_rad: [f64; 3],
    /// Composed local 3D transform matrix.
    pub transform: Transform3D,
}

impl Default for ComputedStyle3D {
    fn default() -> Self {
        Self {
            display: CssDisplay::Block,
            visibility: CssVisibility::Visible,
            flex_dir: FlexDirection::Row,
            flex_wrap: FlexWrap::NoWrap,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            grid_template_cols: Vec::new(),
            grid_template_rows: Vec::new(),
            align_items: AlignItems::Stretch,
            justify_content: JustifyContent::FlexStart,
            gap: [0.0, 0.0],
            size: [None, None],
            size_pct: [None, None],
            depth: None,
            min_size: [None, None],
            min_size_pct: [None, None],
            max_size: [None, None],
            max_size_pct: [None, None],
            margin: [0.0; 4],
            padding: [0.0; 4],
            border_width: 0.0,
            border_radius: 0.0,
            border_style: BorderStyle::None,
            border_color: OklchColor::new(0.55, 0.02, 4.4, 1.0),
            color: OklchColor::new(0.95, 0.01, 0.0, 1.0),
            background: OklchColor::new(0.0, 0.0, 0.0, 0.0),
            opacity: 1.0,
            font_size: 16.0,
            font_weight: 400,
            slant_rad: 0.0,
            line_height: 1.35,
            letter_spacing: 0.0,
            text_align: TextAlign::Start,
            direction: TextDirection::Auto,
            z_index: 0,
            vux_depth: 2.0,
            translate_z: 0.0,
            rotate_xyz_rad: [0.0; 3],
            transform: Transform3D::IDENTITY,
        }
    }
}

impl ComputedStyle3D {
    /// Creates an inherited child baseline from `parent` (inheriting typography, color, direction, visibility).
    pub fn inherit_from(parent: &Self) -> Self {
        Self {
            visibility: parent.visibility,
            color: parent.color,
            font_size: parent.font_size,
            font_weight: parent.font_weight,
            slant_rad: parent.slant_rad,
            line_height: parent.line_height,
            letter_spacing: parent.letter_spacing,
            text_align: parent.text_align,
            direction: parent.direction,
            ..Self::default()
        }
    }

    /// Recomputes `self.transform` from `translate_z` and `rotate_xyz_rad` cleanly.
    pub fn rebuild_transform_from_components(&mut self) {
        let mut rot = Mat3::IDENTITY;
        if self.rotate_xyz_rad[2] != 0.0
            && let Ok(rz) = Mat3::from_axis_angle(Vec3::Z, self.rotate_xyz_rad[2])
        {
            rot = rot.mul_mat(&rz);
        }
        if self.rotate_xyz_rad[1] != 0.0
            && let Ok(ry) = Mat3::from_axis_angle(Vec3::Y, self.rotate_xyz_rad[1])
        {
            rot = rot.mul_mat(&ry);
        }
        if self.rotate_xyz_rad[0] != 0.0
            && let Ok(rx) = Mat3::from_axis_angle(Vec3::X, self.rotate_xyz_rad[0])
        {
            rot = rot.mul_mat(&rx);
        }
        if let Ok(m) = Transform3D::from_mat3_translation(&rot, Vec3::new(0.0, 0.0, self.translate_z))
        {
            self.transform = m;
        }
    }
}

/// Parses a semicolon-separated inline `VUX-CSS-3D` declaration block onto `base`,
/// emitting `UnsupportedCssProperty` diagnostics for out-of-subset properties.
pub fn parse_inline_style(
    decl_list: &str,
    base: &ComputedStyle3D,
    node_id: NodeId,
    diag: &mut Vec<VuxDiagnostic>,
) -> ComputedStyle3D {
    let mut style = base.clone();
    apply_declarations_filtered(decl_list, &mut style, node_id, diag, false);
    apply_declarations_filtered(decl_list, &mut style, node_id, diag, true);
    style
}

/// Computes cascaded `ComputedStyle3D` for every node in `dom` strictly iteratively (zero recursion!).
pub fn compute_styles(dom: &DomTree, diag: &mut Vec<VuxDiagnostic>) -> Vec<ComputedStyle3D> {
    let mut styles = vec![ComputedStyle3D::default(); dom.nodes.len()];
    if dom.nodes.is_empty() {
        return styles;
    }

    let mut stack: Vec<NodeId> = Vec::with_capacity(64);
    stack.push(dom.root);

    while let Some(id) = stack.pop() {
        let Some(node) = dom.get(id) else {
            continue;
        };

        let mut style = match node.parent {
            Some(pid) => ComputedStyle3D::inherit_from(&styles[pid.as_usize()]),
            None => ComputedStyle3D::default(),
        };

        match &node.kind {
            DomNodeKind::Document => {
                style.display = CssDisplay::Block;
                style.background = OklchColor::new(0.14, 0.015, 4.5, 1.0);
                style.color = OklchColor::new(0.95, 0.01, 0.0, 1.0);
            }
            DomNodeKind::Element { tag, raw_tag, attrs } => {
                apply_ua_defaults(*tag, attrs, &mut style);
                apply_presentational_attrs(*tag, attrs, &mut style);
                // CSS Cascade Level 4 §6.1 strict 4-pass order:
                // 1. Normal stylesheet rules (sorted by specificity, source order)
                // 2. Normal inline `style="..."` declarations
                // 3. `!important` stylesheet rules (sorted by specificity, source order)
                // 4. `!important` inline `style="..."` declarations
                apply_matching_stylesheet_rules_pass(dom, raw_tag, attrs, &mut style, id, diag, false);
                if let Some(inline) = attrs.get("style") {
                    apply_declarations_filtered(inline, &mut style, id, diag, false);
                }
                apply_matching_stylesheet_rules_pass(dom, raw_tag, attrs, &mut style, id, diag, true);
                if let Some(inline) = attrs.get("style") {
                    apply_declarations_filtered(inline, &mut style, id, diag, true);
                }
            }
            DomNodeKind::SvgElement { raw_tag, attrs, .. }
            | DomNodeKind::MathElement { raw_tag, attrs, .. } => {
                style.display = CssDisplay::InlineBlock;
                apply_matching_stylesheet_rules_pass(dom, raw_tag, attrs, &mut style, id, diag, false);
                if let Some(inline) = attrs.get("style") {
                    apply_declarations_filtered(inline, &mut style, id, diag, false);
                }
                apply_matching_stylesheet_rules_pass(dom, raw_tag, attrs, &mut style, id, diag, true);
                if let Some(inline) = attrs.get("style") {
                    apply_declarations_filtered(inline, &mut style, id, diag, true);
                }
            }
            DomNodeKind::Text(_) => {
                style.display = CssDisplay::Inline;
            }
        }

        styles[id.as_usize()] = style;

        for &child in node.children.iter().rev() {
            stack.push(child);
        }
    }

    styles
}

fn apply_ua_defaults(
    tag: HtmlTag,
    attrs: &BTreeMap<String, String>,
    style: &mut ComputedStyle3D,
) {
    // Hidden global attribute hides element across all tags
    if attrs.contains_key("hidden") {
        style.display = CssDisplay::None;
        return;
    }

    // DEF-RT-2A-04: Closed `popover` elements are non-rendered (`display: none`) until opened.
    if is_closed_popover_attrs(attrs) {
        style.display = CssDisplay::None;
        return;
    }

    match tag {
        HtmlTag::Head
        | HtmlTag::Title
        | HtmlTag::Base
        | HtmlTag::Link
        | HtmlTag::Meta
        | HtmlTag::Style
        | HtmlTag::Script
        | HtmlTag::Template
        | HtmlTag::Datalist
        | HtmlTag::Source
        | HtmlTag::Track
        | HtmlTag::Col
        | HtmlTag::Colgroup => {
            style.display = CssDisplay::None;
        }
        HtmlTag::Dialog => {
            if !attrs.contains_key("open") {
                style.display = CssDisplay::None;
            } else {
                style.display = CssDisplay::Block;
                style.padding = [16.0, 20.0, 16.0, 20.0];
                style.border_radius = 10.0;
                style.border_width = 1.5;
                style.border_style = BorderStyle::Solid;
                style.vux_depth = 12.0;
            }
        }
        HtmlTag::H1 => {
            style.font_size = 32.0;
            style.font_weight = 700;
            style.margin = [16.0, 0.0, 12.0, 0.0];
        }
        HtmlTag::H2 => {
            style.font_size = 26.0;
            style.font_weight = 700;
            style.margin = [14.0, 0.0, 10.0, 0.0];
        }
        HtmlTag::H3 => {
            style.font_size = 22.0;
            style.font_weight = 600;
            style.margin = [12.0, 0.0, 8.0, 0.0];
        }
        HtmlTag::H4 => {
            style.font_size = 18.0;
            style.font_weight = 600;
            style.margin = [10.0, 0.0, 6.0, 0.0];
        }
        HtmlTag::H5 => {
            style.font_size = 15.0;
            style.font_weight = 600;
            style.margin = [8.0, 0.0, 4.0, 0.0];
        }
        HtmlTag::H6 => {
            style.font_size = 13.0;
            style.font_weight = 600;
            style.margin = [6.0, 0.0, 4.0, 0.0];
        }
        HtmlTag::P | HtmlTag::Blockquote | HtmlTag::Pre | HtmlTag::Ul | HtmlTag::Ol | HtmlTag::Dl => {
            style.display = CssDisplay::Block;
            style.margin = [8.0, 0.0, 8.0, 0.0];
            if matches!(tag, HtmlTag::Ul | HtmlTag::Ol | HtmlTag::Blockquote) {
                style.padding[3] = 20.0;
            }
        }
        HtmlTag::Table => {
            style.display = CssDisplay::Table;
            style.border_width = 1.0;
            style.border_style = BorderStyle::Solid;
        }
        HtmlTag::Strong | HtmlTag::B | HtmlTag::Th => {
            style.display = if tag == HtmlTag::Th {
                CssDisplay::Block
            } else {
                CssDisplay::Inline
            };
            style.font_weight = 700;
        }
        HtmlTag::Em | HtmlTag::I | HtmlTag::Cite | HtmlTag::Dfn | HtmlTag::Var => {
            style.display = CssDisplay::Inline;
            style.slant_rad = 0.22;
        }
        HtmlTag::Small | HtmlTag::Sub | HtmlTag::Sup | HtmlTag::Rt | HtmlTag::Rp => {
            style.display = CssDisplay::Inline;
            style.font_size = (style.font_size * 0.78).max(8.0);
        }
        HtmlTag::A
        | HtmlTag::Abbr
        | HtmlTag::Bdi
        | HtmlTag::Bdo
        | HtmlTag::Br
        | HtmlTag::Code
        | HtmlTag::Data
        | HtmlTag::Del
        | HtmlTag::Ins
        | HtmlTag::Kbd
        | HtmlTag::Mark
        | HtmlTag::Q
        | HtmlTag::Ruby
        | HtmlTag::S
        | HtmlTag::Samp
        | HtmlTag::Span
        | HtmlTag::Time
        | HtmlTag::U
        | HtmlTag::Wbr
        | HtmlTag::Label
        | HtmlTag::Output => {
            style.display = CssDisplay::Inline;
        }
        HtmlTag::Input => {
            let input_ty = InputType::from_attr(attrs.get("type").map_or("text", String::as_str));
            if input_ty == InputType::Hidden {
                style.display = CssDisplay::None;
            } else {
                style.display = CssDisplay::InlineBlock;
                style.padding = [6.0, 10.0, 6.0, 10.0];
                style.border_width = 1.5;
                style.border_radius = 6.0;
                style.border_style = BorderStyle::Solid;
                style.vux_depth = 4.0;
            }
        }
        HtmlTag::Button
        | HtmlTag::Select
        | HtmlTag::Textarea
        | HtmlTag::Progress
        | HtmlTag::Meter
        | HtmlTag::Img
        | HtmlTag::Canvas
        | HtmlTag::Video
        | HtmlTag::Audio
        | HtmlTag::Iframe
        | HtmlTag::Embed
        | HtmlTag::Object
        | HtmlTag::Svg
        | HtmlTag::Math => {
            style.display = CssDisplay::InlineBlock;
            if matches!(tag, HtmlTag::Button | HtmlTag::Select | HtmlTag::Textarea) {
                style.padding = [6.0, 12.0, 6.0, 12.0];
                style.border_width = 1.5;
                style.border_radius = 6.0;
                style.border_style = BorderStyle::Solid;
                style.vux_depth = 5.0;
            }
        }
        HtmlTag::Hr => {
            style.display = CssDisplay::Block;
            style.size[1] = Some(2.0);
            style.margin = [8.0, 0.0, 8.0, 0.0];
        }
        _ => {
            style.display = CssDisplay::Block;
        }
    }
}

fn apply_presentational_attrs(
    tag: HtmlTag,
    attrs: &BTreeMap<String, String>,
    style: &mut ComputedStyle3D,
) {
    if let Some(dir) = attrs.get("dir") {
        if dir.eq_ignore_ascii_case("ltr") {
            style.direction = TextDirection::Ltr;
        } else if dir.eq_ignore_ascii_case("rtl") {
            style.direction = TextDirection::Rtl;
        } else if dir.eq_ignore_ascii_case("auto") {
            style.direction = TextDirection::Auto;
        }
    }

    if matches!(
        tag,
        HtmlTag::Img
            | HtmlTag::Canvas
            | HtmlTag::Video
            | HtmlTag::Iframe
            | HtmlTag::Embed
            | HtmlTag::Object
            | HtmlTag::Svg
            | HtmlTag::Table
    ) {
        if let Some(w_str) = attrs.get("width")
            && let Some(w) = parse_css_length(w_str, style.font_size)
            && w >= 0.0
        {
            style.size[0] = Some(w);
        }
        if let Some(h_str) = attrs.get("height")
            && let Some(h) = parse_css_length(h_str, style.font_size)
            && h >= 0.0
        {
            style.size[1] = Some(h);
        }
    }
}

/// Matches a simple or compound CSS selector (`*`, `tag`, `#id`, `.class`, `tag.c1.c2#id`)
/// and returns its W3C specificity tuple `(id_count, class_count, tag_count)` when matched.
fn match_compound_selector(
    sel: &str,
    raw_tag: &str,
    id_attr: Option<&str>,
    class_attr: Option<&str>,
) -> Option<(u16, u16, u16)> {
    let s = sel.trim();
    if s.is_empty() {
        return None;
    }
    if s == "*" {
        return Some((0, 0, 0));
    }
    if s.bytes().any(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'+' | b'~' | b'[' | b':')) {
        return None;
    }
    let bytes = s.as_bytes();
    let mut pos = 0usize;
    let mut ids = 0u16;
    let mut classes = 0u16;
    let mut tags = 0u16;
    while pos < bytes.len() {
        let marker = bytes[pos];
        let start = if marker == b'#' || marker == b'.' {
            pos += 1;
            pos
        } else {
            pos
        };
        while pos < bytes.len() && bytes[pos] != b'#' && bytes[pos] != b'.' {
            pos += 1;
        }
        let token = &s[start..pos];
        if token.is_empty() {
            return None;
        }
        if marker == b'#' {
            if id_attr != Some(token) {
                return None;
            }
            ids = ids.saturating_add(1);
        } else if marker == b'.' {
            let has_cls = class_attr
                .is_some_and(|cl| cl.split_ascii_whitespace().any(|c| c == token));
            if !has_cls {
                return None;
            }
            classes = classes.saturating_add(1);
        } else {
            if token == "*" {
                // Universal wildcard inside compound selector (e.g. `*.card`, `*#hero`): 0 specificity
            } else {
                if !token.eq_ignore_ascii_case(raw_tag) {
                    return None;
                }
                tags = tags.saturating_add(1);
            }
        }
    }
    Some((ids, classes, tags))
}

fn apply_matching_stylesheet_rules_pass(
    dom: &DomTree,
    raw_tag: &str,
    attrs: &BTreeMap<String, String>,
    style: &mut ComputedStyle3D,
    node_id: NodeId,
    diag: &mut Vec<VuxDiagnostic>,
    only_important: bool,
) {
    if dom.stylesheet_rules.is_empty() {
        return;
    }
    let id_attr = attrs.get("id").map(String::as_str);
    let class_attr = attrs.get("class").map(String::as_str);

    let mut matched_rules: Vec<((u16, u16, u16), usize, &str)> = Vec::new();
    for (idx, rule) in dom.stylesheet_rules.iter().enumerate() {
        let mut best_spec: Option<(u16, u16, u16)> = None;
        for part in rule.selector.split(',') {
            if let Some(spec) = match_compound_selector(part, raw_tag, id_attr, class_attr) {
                best_spec = Some(match best_spec {
                    Some(prev) => prev.max(spec),
                    None => spec,
                });
            }
        }
        if let Some(spec) = best_spec {
            matched_rules.push((spec, idx, &rule.declarations));
        }
    }
    matched_rules.sort_by_key(|&(spec, idx, _)| (spec, idx));
    for &(_, _, decls) in &matched_rules {
        apply_declarations_filtered(decls, style, node_id, diag, only_important);
    }
}

/// Parses case-insensitive `!important` (including optional whitespace `! important`) per CSS Syntax §5.
fn strip_css_important(val: &str) -> (&str, bool) {
    let trimmed = val.trim();
    if let Some(bang_idx) = trimmed.rfind('!') {
        let after = trimmed[bang_idx + 1..].trim();
        if after.eq_ignore_ascii_case("important") {
            return (trimmed[..bang_idx].trim(), true);
        }
    }
    (trimmed, false)
}

fn split_css_declarations(decl_list: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = decl_list.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut quote: u8 = 0;
    let mut paren_depth: usize = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == quote {
                quote = 0;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = b,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b';' if paren_depth == 0 => {
                out.push(&decl_list[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start < decl_list.len() {
        out.push(&decl_list[start..]);
    }
    out
}

fn apply_declarations_filtered(
    decl_list: &str,
    style: &mut ComputedStyle3D,
    node_id: NodeId,
    diag: &mut Vec<VuxDiagnostic>,
    only_important: bool,
) {
    let mut transform_dirty = false;
    let mut explicit_transform: Option<Transform3D> = None;
    let owned_clean;
    let effective_decl = if decl_list.contains("/*") {
        owned_clean = strip_css_comments(decl_list, true);
        owned_clean.as_str()
    } else {
        decl_list
    };

    for raw_decl in split_css_declarations(effective_decl) {
        let trimmed = raw_decl.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(colon) = trimmed.find(':') else {
            continue;
        };
        let prop = ascii_lowercase(trimmed[..colon].trim());
        let raw_val = trimmed[colon + 1..].trim();
        if prop.is_empty() || raw_val.is_empty() {
            continue;
        }
        let (val, is_important) = strip_css_important(raw_val);
        if is_important != only_important {
            continue;
        }

        match prop.as_str() {
            "display" => {
                let lv = ascii_lowercase(val);
                style.display = match lv.as_str() {
                    "block" => CssDisplay::Block,
                    "inline" => CssDisplay::Inline,
                    "inline-block" => CssDisplay::InlineBlock,
                    "flex" | "inline-flex" => CssDisplay::Flex,
                    "grid" | "inline-grid" => CssDisplay::Grid,
                    "table" => CssDisplay::Table,
                    "none" => CssDisplay::None,
                    "contents" => CssDisplay::Contents,
                    _ => style.display,
                };
            }
            "visibility" => {
                let lv = ascii_lowercase(val);
                style.visibility = match lv.as_str() {
                    "visible" => CssVisibility::Visible,
                    "hidden" => CssVisibility::Hidden,
                    "collapse" => CssVisibility::Collapse,
                    _ => style.visibility,
                };
            }
            "width" => {
                if val.eq_ignore_ascii_case("auto") {
                    style.size[0] = None;
                    style.size_pct[0] = None;
                } else if let Some(pct_str) = val.strip_suffix('%')
                    && let Some(p) = parse_finite_f64(pct_str)
                    && p >= 0.0
                {
                    let cp = p.min(MAX_CSS_LENGTH);
                    style.size_pct[0] = Some(cp);
                    style.size[0] = Some(((cp / 100.0) * 1280.0).min(MAX_CSS_LENGTH));
                } else if let Some(v) = parse_css_length_with_basis(val, style.font_size, 1280.0)
                    && v >= 0.0
                {
                    style.size_pct[0] = None;
                    style.size[0] = Some(v);
                }
            }
            "height" => {
                if val.eq_ignore_ascii_case("auto") {
                    style.size[1] = None;
                    style.size_pct[1] = None;
                } else if let Some(pct_str) = val.strip_suffix('%')
                    && let Some(p) = parse_finite_f64(pct_str)
                    && p >= 0.0
                {
                    let cp = p.min(MAX_CSS_LENGTH);
                    style.size_pct[1] = Some(cp);
                    style.size[1] = Some(((cp / 100.0) * 720.0).min(MAX_CSS_LENGTH));
                } else if let Some(v) = parse_css_length_with_basis(val, style.font_size, 720.0)
                    && v >= 0.0
                {
                    style.size_pct[1] = None;
                    style.size[1] = Some(v);
                }
            }
            "depth" | "--vux-depth" => {
                if let Some(v) = parse_css_length(val, style.font_size)
                    && v >= 0.0
                {
                    style.depth = Some(v);
                    style.vux_depth = v;
                }
            }
            "min-width" => {
                if val.eq_ignore_ascii_case("auto") {
                    style.min_size_pct[0] = None;
                    style.min_size[0] = None;
                } else if let Some(pct_str) = val.strip_suffix('%')
                    && let Some(p) = parse_finite_f64(pct_str)
                    && p >= 0.0
                {
                    let cp = p.min(MAX_CSS_LENGTH);
                    style.min_size_pct[0] = Some(cp);
                    style.min_size[0] = Some(((cp / 100.0) * 1280.0).min(MAX_CSS_LENGTH));
                } else if let Some(v) = parse_css_length_with_basis(val, style.font_size, 1280.0)
                    && v >= 0.0
                {
                    style.min_size_pct[0] = None;
                    style.min_size[0] = Some(v);
                }
            }
            "max-width" => {
                if val.eq_ignore_ascii_case("none") {
                    style.max_size_pct[0] = None;
                    style.max_size[0] = None;
                } else if let Some(pct_str) = val.strip_suffix('%')
                    && let Some(p) = parse_finite_f64(pct_str)
                    && p >= 0.0
                {
                    let cp = p.min(MAX_CSS_LENGTH);
                    style.max_size_pct[0] = Some(cp);
                    style.max_size[0] = Some(((cp / 100.0) * 1280.0).min(MAX_CSS_LENGTH));
                } else if let Some(v) = parse_css_length_with_basis(val, style.font_size, 1280.0)
                    && v >= 0.0
                {
                    style.max_size_pct[0] = None;
                    style.max_size[0] = Some(v);
                }
            }
            "min-height" => {
                if val.eq_ignore_ascii_case("auto") {
                    style.min_size_pct[1] = None;
                    style.min_size[1] = None;
                } else if let Some(pct_str) = val.strip_suffix('%')
                    && let Some(p) = parse_finite_f64(pct_str)
                    && p >= 0.0
                {
                    let cp = p.min(MAX_CSS_LENGTH);
                    style.min_size_pct[1] = Some(cp);
                    style.min_size[1] = Some(((cp / 100.0) * 720.0).min(MAX_CSS_LENGTH));
                } else if let Some(v) = parse_css_length_with_basis(val, style.font_size, 720.0)
                    && v >= 0.0
                {
                    style.min_size_pct[1] = None;
                    style.min_size[1] = Some(v);
                }
            }
            "max-height" => {
                if val.eq_ignore_ascii_case("none") {
                    style.max_size_pct[1] = None;
                    style.max_size[1] = None;
                } else if let Some(pct_str) = val.strip_suffix('%')
                    && let Some(p) = parse_finite_f64(pct_str)
                    && p >= 0.0
                {
                    let cp = p.min(MAX_CSS_LENGTH);
                    style.max_size_pct[1] = Some(cp);
                    style.max_size[1] = Some(((cp / 100.0) * 720.0).min(MAX_CSS_LENGTH));
                } else if let Some(v) = parse_css_length_with_basis(val, style.font_size, 720.0)
                    && v >= 0.0
                {
                    style.max_size_pct[1] = None;
                    style.max_size[1] = Some(v);
                }
            }
            "padding" => {
                if let Some(edges) = parse_four_edges(val, style.font_size) {
                    style.padding = edges;
                }
            }
            "padding-top" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.padding[0] = v.max(0.0);
                }
            }
            "padding-right" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.padding[1] = v.max(0.0);
                }
            }
            "padding-bottom" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.padding[2] = v.max(0.0);
                }
            }
            "padding-left" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.padding[3] = v.max(0.0);
                }
            }
            "margin" => {
                if let Some(edges) = parse_four_edges(val, style.font_size) {
                    style.margin = edges;
                }
            }
            "margin-top" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.margin[0] = v;
                }
            }
            "margin-right" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.margin[1] = v;
                }
            }
            "margin-bottom" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.margin[2] = v;
                }
            }
            "margin-left" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.margin[3] = v;
                }
            }
            "flex-direction" => {
                style.flex_dir = match ascii_lowercase(val).as_str() {
                    "row" => FlexDirection::Row,
                    "row-reverse" => FlexDirection::RowReverse,
                    "column" => FlexDirection::Column,
                    "column-reverse" => FlexDirection::ColumnReverse,
                    _ => style.flex_dir,
                };
            }
            "flex-wrap" => {
                style.flex_wrap = match ascii_lowercase(val).as_str() {
                    "nowrap" => FlexWrap::NoWrap,
                    "wrap" => FlexWrap::Wrap,
                    "wrap-reverse" => FlexWrap::WrapReverse,
                    _ => style.flex_wrap,
                };
            }
            "flex-grow" => {
                if let Some(v) = parse_finite_f64(val)
                    && v >= 0.0
                {
                    style.flex_grow = v.min(1.0e6);
                }
            }
            "flex-shrink" => {
                if let Some(v) = parse_finite_f64(val)
                    && v >= 0.0
                {
                    style.flex_shrink = v.min(1.0e6);
                }
            }
            "align-items" => {
                style.align_items = match ascii_lowercase(val).as_str() {
                    "stretch" => AlignItems::Stretch,
                    "flex-start" | "start" => AlignItems::FlexStart,
                    "flex-end" | "end" => AlignItems::FlexEnd,
                    "center" => AlignItems::Center,
                    "baseline" => AlignItems::Baseline,
                    _ => style.align_items,
                };
            }
            "justify-content" => {
                style.justify_content = match ascii_lowercase(val).as_str() {
                    "flex-start" | "start" => JustifyContent::FlexStart,
                    "flex-end" | "end" => JustifyContent::FlexEnd,
                    "center" => JustifyContent::Center,
                    "space-between" => JustifyContent::SpaceBetween,
                    "space-around" => JustifyContent::SpaceAround,
                    "space-evenly" => JustifyContent::SpaceEvenly,
                    _ => style.justify_content,
                };
            }
            "gap" => {
                let parts: Vec<&str> = val.split_ascii_whitespace().collect();
                if let Some(g0) = parts.first().and_then(|s| parse_css_length(s, style.font_size)) {
                    let g1 = parts
                        .get(1)
                        .and_then(|s| parse_css_length(s, style.font_size))
                        .unwrap_or(g0);
                    style.gap = [g0.max(0.0), g1.max(0.0)];
                }
            }
            "row-gap" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.gap[0] = v.max(0.0);
                }
            }
            "column-gap" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.gap[1] = v.max(0.0);
                }
            }
            "grid-template-columns" => {
                style.grid_template_cols = parse_grid_tracks(val, style.font_size);
            }
            "grid-template-rows" => {
                style.grid_template_rows = parse_grid_tracks(val, style.font_size);
            }
            "color" => {
                if let Some(c) = parse_css_color(val) {
                    style.color = c;
                }
            }
            "background-color" | "background" => {
                if let Some(c) = parse_css_color(val) {
                    style.background = c;
                }
            }
            "border" => {
                for tok in val.split_ascii_whitespace() {
                    if let Some(c) = parse_css_color(tok) {
                        style.border_color = c;
                    } else if let Some(bs) = parse_border_style(tok) {
                        style.border_style = bs;
                    } else if let Some(w) = parse_css_length(tok, style.font_size) {
                        style.border_width = w.max(0.0);
                    }
                }
            }
            "border-width" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.border_width = v.max(0.0);
                    if style.border_width > 0.0 && style.border_style == BorderStyle::None {
                        style.border_style = BorderStyle::Solid;
                    }
                }
            }
            "border-radius" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.border_radius = v.max(0.0);
                }
            }
            "border-style" => {
                if let Some(bs) = parse_border_style(val) {
                    style.border_style = bs;
                }
            }
            "border-color" => {
                if let Some(c) = parse_css_color(val) {
                    style.border_color = c;
                }
            }
            "font-size" => {
                if let Some(v) = parse_css_length(val, style.font_size)
                    && v > 0.0
                {
                    style.font_size = v;
                }
            }
            "font-weight" => {
                let lv = ascii_lowercase(val);
                if lv == "bold" || lv == "bolder" {
                    style.font_weight = 700;
                } else if lv == "normal" {
                    style.font_weight = 400;
                } else if lv == "lighter" {
                    style.font_weight = 300;
                } else if let Ok(w) = lv.parse::<u16>() {
                    style.font_weight = w.clamp(100, 900);
                }
            }
            "font-style" => {
                let lv = ascii_lowercase(val);
                if lv == "italic" || lv.starts_with("oblique") {
                    style.slant_rad = 0.22;
                } else if lv == "normal" {
                    style.slant_rad = 0.0;
                }
            }
            "line-height" => {
                if let Some(v) = parse_finite_f64(val)
                    && v > 0.0
                {
                    style.line_height = v.clamp(0.01, 1.0e4);
                } else if let Some(px) = parse_css_length(val, style.font_size)
                    && px > 0.0
                    && style.font_size > 0.0
                {
                    let ratio = px / style.font_size;
                    if ratio.is_finite() {
                        style.line_height = ratio.clamp(0.01, 1.0e4);
                    }
                }
            }
            "letter-spacing" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.letter_spacing = v;
                }
            }
            "text-align" => {
                style.text_align = match ascii_lowercase(val).as_str() {
                    "start" => TextAlign::Start,
                    "end" => TextAlign::End,
                    "left" => TextAlign::Left,
                    "right" => TextAlign::Right,
                    "center" => TextAlign::Center,
                    "justify" => TextAlign::Justify,
                    _ => style.text_align,
                };
            }
            "direction" => {
                style.direction = match ascii_lowercase(val).as_str() {
                    "ltr" => TextDirection::Ltr,
                    "rtl" => TextDirection::Rtl,
                    _ => TextDirection::Auto,
                };
            }
            "z-index" => {
                if let Ok(z) = val.parse::<i32>() {
                    style.z_index = z;
                }
            }
            "translate-z" => {
                if let Some(v) = parse_css_length(val, style.font_size) {
                    style.translate_z = v;
                    transform_dirty = true;
                }
            }
            "rotate-x" => {
                if let Some(r) = parse_css_angle_rad(val) {
                    style.rotate_xyz_rad[0] = r;
                    transform_dirty = true;
                }
            }
            "rotate-y" => {
                if let Some(r) = parse_css_angle_rad(val) {
                    style.rotate_xyz_rad[1] = r;
                    transform_dirty = true;
                }
            }
            "rotate-z" => {
                if let Some(r) = parse_css_angle_rad(val) {
                    style.rotate_xyz_rad[2] = r;
                    transform_dirty = true;
                }
            }
            "transform" => {
                if let Some(m) = parse_css_transform(val, style.font_size) {
                    explicit_transform = Some(m);
                }
            }
            "opacity" => {
                if let Some(v) = parse_finite_f64(val) {
                    style.opacity = v.clamp(0.0, 1.0);
                }
            }
            _ => {
                diag.push(VuxDiagnostic {
                    code: VuxWarningCode::UnsupportedCssProperty,
                    node_id: node_id.0,
                    metric_a: prop.len() as f64,
                    metric_b: 0.0,
                });
            }
        }
    }

    if transform_dirty {
        style.rebuild_transform_from_components();
    }
    if let Some(m) = explicit_transform {
        // Cascade override: explicit `transform:` replaces prior rule's `transform:` cleanly
        if transform_dirty {
            style.transform = style.transform.mul_mat(&m);
        } else {
            style.transform = m;
        }
    }
}

fn parse_border_style(tok: &str) -> Option<BorderStyle> {
    match ascii_lowercase(tok).as_str() {
        "none" => Some(BorderStyle::None),
        "solid" => Some(BorderStyle::Solid),
        "dashed" => Some(BorderStyle::Dashed),
        "dotted" => Some(BorderStyle::Dotted),
        "double" => Some(BorderStyle::Double),
        _ => None,
    }
}

/// Parses a finite `f64` literal (rejecting `NaN`, `Inf`, `1e309`, etc.).
pub fn parse_finite_f64(s: &str) -> Option<f64> {
    let v = s.trim().parse::<f64>().ok()?;
    if v.is_finite() { Some(v) } else { None }
}

/// Parses a CSS length (`px`, `em`, `rem`, `pt`, `%`, unitless) into bounded logical px (`f64`).
///
/// Rejects non-finite literals (`NaN`, `Inf`, `1e309`) with `None`, and clamps valid finite
/// lengths to `[-MAX_CSS_LENGTH, MAX_CSS_LENGTH]` to prevent downstream arithmetic overflow.
pub fn parse_css_length(s: &str, font_size_px: f64) -> Option<f64> {
    parse_css_length_with_basis(s, font_size_px, font_size_px)
}

/// Parses a CSS length resolving `%` against an explicit containing-block basis (`pct_basis_px`).
pub fn parse_css_length_with_basis(s: &str, font_size_px: f64, pct_basis_px: f64) -> Option<f64> {
    let t = s.trim();
    let safe_fs = if font_size_px.is_finite() {
        font_size_px.clamp(0.0, MAX_CSS_LENGTH)
    } else {
        16.0
    };
    let safe_basis = if pct_basis_px.is_finite() && pct_basis_px > 0.0 {
        pct_basis_px.clamp(0.0, MAX_CSS_LENGTH)
    } else {
        safe_fs
    };
    let raw = if let Some(n) = t.strip_suffix("px") {
        parse_finite_f64(n)?
    } else if let Some(n) = t.strip_suffix("rem") {
        parse_finite_f64(n)?.clamp(-MAX_CSS_LENGTH, MAX_CSS_LENGTH) * 16.0
    } else if let Some(n) = t.strip_suffix("em") {
        parse_finite_f64(n)?.clamp(-MAX_CSS_LENGTH, MAX_CSS_LENGTH) * safe_fs
    } else if let Some(n) = t.strip_suffix("pt") {
        parse_finite_f64(n)?.clamp(-MAX_CSS_LENGTH, MAX_CSS_LENGTH) * (4.0 / 3.0)
    } else if let Some(n) = t.strip_suffix('%') {
        (parse_finite_f64(n)?.clamp(-MAX_CSS_LENGTH, MAX_CSS_LENGTH) / 100.0) * safe_basis
    } else {
        parse_finite_f64(t)?
    };
    if raw.is_finite() {
        Some(raw.clamp(-MAX_CSS_LENGTH, MAX_CSS_LENGTH))
    } else {
        Some(if raw.is_sign_negative() {
            -MAX_CSS_LENGTH
        } else {
            MAX_CSS_LENGTH
        })
    }
}

/// Parses a CSS angle (`deg`, `grad`, `rad`, `turn`, or bare radians) into radians.
pub fn parse_css_angle_rad(s: &str) -> Option<f64> {
    let t = s.trim();
    if let Some(n) = t.strip_suffix("deg") {
        parse_finite_f64(n)
            .map(|v| v * (PI / 180.0))
            .filter(|v| v.is_finite())
    } else if let Some(n) = t.strip_suffix("grad") {
        parse_finite_f64(n)
            .map(|v| v * (PI / 200.0))
            .filter(|v| v.is_finite())
    } else if let Some(n) = t.strip_suffix("turn") {
        parse_finite_f64(n)
            .map(|v| v * (2.0 * PI))
            .filter(|v| v.is_finite())
    } else if let Some(n) = t.strip_suffix("rad") {
        parse_finite_f64(n)
    } else {
        parse_finite_f64(t)
    }
}

/// Parses a CSS Color 4 `<hue>` token (`deg`, `grad`, `rad`, `turn`, or unitless degrees) into radians.
fn parse_css_hue_rad(s: &str) -> Option<f64> {
    let t = s.trim();
    if let Some(n) = t.strip_suffix("deg") {
        parse_finite_f64(n)
            .map(|v| v * (PI / 180.0))
            .filter(|v| v.is_finite())
    } else if let Some(n) = t.strip_suffix("grad") {
        parse_finite_f64(n)
            .map(|v| v * (PI / 200.0))
            .filter(|v| v.is_finite())
    } else if let Some(n) = t.strip_suffix("turn") {
        parse_finite_f64(n)
            .map(|v| v * (2.0 * PI))
            .filter(|v| v.is_finite())
    } else if let Some(n) = t.strip_suffix("rad") {
        parse_finite_f64(n)
    } else {
        // Per CSS Color 4 §9.1: unitless numeric hue in `oklch()` is degrees.
        parse_finite_f64(t)
            .map(|deg| deg * (PI / 180.0))
            .filter(|v| v.is_finite())
    }
}

fn parse_four_edges(val: &str, font_size: f64) -> Option<[f64; 4]> {
    let mut vals = [0.0f64; 4];
    let mut count = 0usize;
    for tok in val.split_ascii_whitespace() {
        if count >= 4 {
            break;
        }
        vals[count] = parse_css_length(tok, font_size)?;
        count += 1;
    }
    match count {
        1 => Some([vals[0], vals[0], vals[0], vals[0]]),
        2 => Some([vals[0], vals[1], vals[0], vals[1]]),
        3 => Some([vals[0], vals[1], vals[2], vals[1]]),
        4 => Some(vals),
        _ => None,
    }
}

fn parse_single_grid_track(tok: &str, font_size: f64) -> Option<f64> {
    if let Some(fr_str) = tok.strip_suffix("fr") {
        let fr = parse_finite_f64(fr_str)?;
        if fr > 0.0 {
            Some(-fr.min(1.0e6))
        } else {
            None
        }
    } else {
        let px = parse_css_length(tok, font_size)?;
        if px >= 0.0 { Some(px) } else { None }
    }
}

/// Strictly iterative CSS Grid track list parser (`DEF-RT-2A-06`).
///
/// Forbids nested `repeat()` per CSS Grid Level 1 and caps total tracks at `MAX_GRID_TRACKS = 256`
/// in O(N) time and O(1) stack space, defeating exponential `repeat(256, repeat(256, ...))` bombs.
fn parse_grid_tracks(val: &str, font_size: f64) -> Vec<f64> {
    let mut tracks = Vec::new();
    let trimmed = val.trim();
    let bytes = trimmed.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;

    while pos < len && tracks.len() < MAX_GRID_TRACKS {
        while pos < len && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= len {
            break;
        }

        if len - pos >= 7 && bytes[pos..pos + 7].eq_ignore_ascii_case(b"repeat(") {
            let inner_start = pos + 7;
            let mut cur = inner_start;
            let mut depth = 1usize;
            while cur < len && depth > 0 {
                match bytes[cur] {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
                cur += 1;
            }
            let inner_end = if depth == 0 { cur - 1 } else { len };
            let inner = &trimmed[inner_start..inner_end];
            pos = cur;

            // CSS Grid Level 1 forbids nested `repeat()` inside `repeat()`.
            if let Some((count_str, track_str)) = inner.split_once(',') {
                let track_lower = ascii_lowercase(track_str);
                if track_lower.contains("repeat(") {
                    continue;
                }
                if let Ok(n) = count_str.trim().parse::<usize>()
                    && n > 0
                {
                    let mut sub = Vec::new();
                    for tok in track_str.split_ascii_whitespace() {
                        if sub.len() >= MAX_GRID_TRACKS {
                            break;
                        }
                        if let Some(t) = parse_single_grid_track(tok, font_size) {
                            sub.push(t);
                        }
                    }
                    if !sub.is_empty() {
                        let rem_cap = MAX_GRID_TRACKS.saturating_sub(tracks.len());
                        let capped_repeats = n.min(rem_cap.div_ceil(sub.len()));
                        'outer: for _ in 0..capped_repeats {
                            for &t in &sub {
                                if tracks.len() >= MAX_GRID_TRACKS {
                                    break 'outer;
                                }
                                tracks.push(t);
                            }
                        }
                    }
                }
            }
            continue;
        }

        let tok_start = pos;
        while pos < len && !bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let tok = &trimmed[tok_start..pos];
        if let Some(t) = parse_single_grid_track(tok, font_size) {
            tracks.push(t);
        }
    }

    tracks
}

/// Parses CSS color values (`#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`, `rgb()`, `rgba()`,
/// `oklch()`, `transparent`, and standard named colors) into deterministic `OklchColor`.
pub fn parse_css_color(val: &str) -> Option<OklchColor> {
    let t = val.trim();
    if t.eq_ignore_ascii_case("transparent") {
        return Some(OklchColor::new(0.0, 0.0, 0.0, 0.0));
    }

    if let Some(hex) = t.strip_prefix('#') {
        let bytes = hex.as_bytes();
        let (r, g, b, a) = match bytes.len() {
            3 => (
                hex_nibble(bytes[0])? * 17,
                hex_nibble(bytes[1])? * 17,
                hex_nibble(bytes[2])? * 17,
                255u8,
            ),
            4 => (
                hex_nibble(bytes[0])? * 17,
                hex_nibble(bytes[1])? * 17,
                hex_nibble(bytes[2])? * 17,
                hex_nibble(bytes[3])? * 17,
            ),
            6 => (
                hex_byte(bytes[0], bytes[1])?,
                hex_byte(bytes[2], bytes[3])?,
                hex_byte(bytes[4], bytes[5])?,
                255u8,
            ),
            8 => (
                hex_byte(bytes[0], bytes[1])?,
                hex_byte(bytes[2], bytes[3])?,
                hex_byte(bytes[4], bytes[5])?,
                hex_byte(bytes[6], bytes[7])?,
            ),
            _ => return None,
        };
        return Some(srgb8_to_oklch(Srgb8::new(r, g, b, a)));
    }

    let lower = ascii_lowercase(t);
    if let Some(inner) = lower
        .strip_prefix("oklch(")
        .and_then(|r| r.strip_suffix(')'))
    {
        let (lch_part, alpha_part) = match inner.split_once('/') {
            Some((a, b)) => (a.trim(), Some(b.trim())),
            None => (inner.trim(), None),
        };
        let toks: Vec<&str> = lch_part.split_ascii_whitespace().collect();
        if toks.len() >= 3 {
            let l_raw = toks[0];
            let l = if let Some(p) = l_raw.strip_suffix('%') {
                parse_finite_f64(p)? / 100.0
            } else {
                parse_finite_f64(l_raw)?
            };
            let c = parse_finite_f64(toks[1])?;
            let h = parse_css_hue_rad(toks[2])?;
            let a = match alpha_part {
                Some(ap) => {
                    if let Some(p) = ap.strip_suffix('%') {
                        parse_finite_f64(p)? / 100.0
                    } else {
                        parse_finite_f64(ap)?
                    }
                }
                None => 1.0,
            };
            return Some(OklchColor::new(
                l.clamp(0.0, 1.0),
                c.max(0.0),
                h,
                a.clamp(0.0, 1.0),
            ));
        }
    }

    if let Some(inner) = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))
        .and_then(|r| r.strip_suffix(')'))
    {
        let nums: Vec<f64> = inner
            .split(|c: char| c == ',' || c == '/' || c.is_ascii_whitespace())
            .filter(|s| !s.is_empty())
            .filter_map(parse_finite_f64)
            .collect();
        if nums.len() >= 3 {
            let r = nums[0].clamp(0.0, 255.0) as u8;
            let g = nums[1].clamp(0.0, 255.0) as u8;
            let b = nums[2].clamp(0.0, 255.0) as u8;
            let a = if nums.len() >= 4 {
                (nums[3].clamp(0.0, 1.0) * 255.0) as u8
            } else {
                255u8
            };
            return Some(srgb8_to_oklch(Srgb8::new(r, g, b, a)));
        }
    }

    let named = match lower.as_str() {
        "black" => Some(Srgb8::new(0, 0, 0, 255)),
        "white" => Some(Srgb8::new(255, 255, 255, 255)),
        "red" => Some(Srgb8::new(255, 0, 0, 255)),
        "lime" => Some(Srgb8::new(0, 255, 0, 255)),
        "green" => Some(Srgb8::new(0, 128, 0, 255)),
        "blue" => Some(Srgb8::new(0, 0, 255, 255)),
        "yellow" => Some(Srgb8::new(255, 255, 0, 255)),
        "cyan" | "aqua" => Some(Srgb8::new(0, 255, 255, 255)),
        "magenta" | "fuchsia" => Some(Srgb8::new(255, 0, 255, 255)),
        "gray" | "grey" => Some(Srgb8::new(128, 128, 128, 255)),
        "silver" => Some(Srgb8::new(192, 192, 192, 255)),
        "maroon" => Some(Srgb8::new(128, 0, 0, 255)),
        "olive" => Some(Srgb8::new(128, 128, 0, 255)),
        "purple" => Some(Srgb8::new(128, 0, 128, 255)),
        "teal" => Some(Srgb8::new(0, 128, 128, 255)),
        "navy" => Some(Srgb8::new(0, 0, 128, 255)),
        "orange" => Some(Srgb8::new(255, 165, 0, 255)),
        "pink" => Some(Srgb8::new(255, 192, 203, 255)),
        "rebeccapurple" => Some(Srgb8::new(102, 51, 153, 255)),
        _ => None,
    };
    named.map(srgb8_to_oklch)
}

#[inline]
fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[inline]
fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

fn parse_css_transform(val: &str, font_size: f64) -> Option<Transform3D> {
    let mut acc = Transform3D::IDENTITY;
    let mut any = false;
    let mut rest = val.trim();

    while let Some(open) = rest.find('(') {
        let func = ascii_lowercase(rest[..open].trim());
        let after = &rest[open + 1..];
        let Some(close) = after.find(')') else {
            break;
        };
        let args_str = after[..close].trim();
        let args: Vec<&str> = args_str
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        let mat = match func.as_str() {
            "translate3d" if args.len() == 3 => {
                let x = parse_css_length(args[0], font_size)?;
                let y = parse_css_length(args[1], font_size)?;
                let z = parse_css_length(args[2], font_size)?;
                Transform3D::translation(Vec3::new(x, y, z)).ok()?
            }
            "translate" if !args.is_empty() => {
                let x = parse_css_length(args[0], font_size)?;
                let y = args
                    .get(1)
                    .and_then(|s| parse_css_length(s, font_size))
                    .unwrap_or(0.0);
                Transform3D::translation(Vec3::new(x, y, 0.0)).ok()?
            }
            "translatez" if args.len() == 1 => {
                let z = parse_css_length(args[0], font_size)?;
                Transform3D::translation(Vec3::new(0.0, 0.0, z)).ok()?
            }
            "scale3d" if args.len() == 3 => {
                let sx = parse_finite_f64(args[0])?;
                let sy = parse_finite_f64(args[1])?;
                let sz = parse_finite_f64(args[2])?;
                Transform3D::scaling(Vec3::new(sx, sy, sz)).ok()?
            }
            "scale" if !args.is_empty() => {
                let sx = parse_finite_f64(args[0])?;
                let sy = args.get(1).and_then(|s| parse_finite_f64(s)).unwrap_or(sx);
                Transform3D::scaling(Vec3::new(sx, sy, 1.0)).ok()?
            }
            "rotatex" if args.len() == 1 => {
                let a = parse_css_angle_rad(args[0])?;
                let r = Mat3::from_axis_angle(Vec3::X, a).ok()?;
                Transform3D::from_mat3_translation(&r, Vec3::ZERO).ok()?
            }
            "rotatey" if args.len() == 1 => {
                let a = parse_css_angle_rad(args[0])?;
                let r = Mat3::from_axis_angle(Vec3::Y, a).ok()?;
                Transform3D::from_mat3_translation(&r, Vec3::ZERO).ok()?
            }
            "rotatez" | "rotate" if args.len() == 1 => {
                let a = parse_css_angle_rad(args[0])?;
                let r = Mat3::from_axis_angle(Vec3::Z, a).ok()?;
                Transform3D::from_mat3_translation(&r, Vec3::ZERO).ok()?
            }
            "rotate3d" if args.len() == 4 => {
                let ax = parse_finite_f64(args[0])?;
                let ay = parse_finite_f64(args[1])?;
                let az = parse_finite_f64(args[2])?;
                let a = parse_css_angle_rad(args[3])?;
                let r = Mat3::from_axis_angle(Vec3::new(ax, ay, az), a).ok()?;
                Transform3D::from_mat3_translation(&r, Vec3::ZERO).ok()?
            }
            "matrix3d" if args.len() == 16 => {
                let mut v = [0.0f64; 16];
                for (i, a) in args.iter().enumerate() {
                    v[i] = parse_finite_f64(a)?;
                }
                // CSS matrix3d is column-major; transpose into row-major Transform3D
                Transform3D::from_rows([
                    [v[0], v[4], v[8], v[12]],
                    [v[1], v[5], v[9], v[13]],
                    [v[2], v[6], v[10], v[14]],
                    [v[3], v[7], v[11], v[15]],
                ])
            }
            _ => {
                rest = &after[close + 1..];
                continue;
            }
        };

        acc = acc.mul_mat(&mat);
        any = true;
        rest = &after[close + 1..];
    }

    if any && acc.is_finite() {
        Some(acc)
    } else {
        None
    }
}

#[cfg(test)]
mod round2_css_and_flex_tests {
    use crate::{compute_layout_3d, compute_styles, parse_html_with_diagnostics};
    use vux_math::Viewport;

    #[test]
    fn stylesheet_handles_semicolon_at_rules_and_quoted_braces() {
        let html = r#"<html><head><style>
            @charset "UTF-8";
            @import url("other.css");
            @layer reset, base;
            .quote { content: "}"; width: 120px; }
            #target { width: 240px; height: 80px; }
        </style></head><body><div class="quote"></div><div id="target">ok</div></body></html>"#;
        let mut diags = alloc::vec::Vec::new();
        let dom = parse_html_with_diagnostics(html, &mut diags).expect("parse ok");
        let styles = compute_styles(&dom, &mut diags);
        let boxes = compute_layout_3d(&dom, &styles, Viewport::new(1280, 720, 1.0, 24));
        let target_id = dom
            .nodes
            .iter()
            .position(|n| n.attr("id") == Some("target"))
            .expect("target node");
        let b = &boxes[target_id];
        assert!(
            (b.width - 240.0).abs() < 1.0 && (b.height - 80.0).abs() < 1.0,
            "target must keep 240x80 despite @charset/@import/quoted brace, got {}x{}",
            b.width,
            b.height
        );
    }

    #[test]
    fn flex_children_honor_percentage_width_and_clamp_huge_percent() {
        let html = r#"<html><body style="margin:0;padding:0;width:400px;">
            <div style="display:flex;width:400px;height:100px;">
                <div id="half" style="width:50%;height:50px;"></div>
                <div id="huge" style="width:2e307%;height:50px;"></div>
            </div>
        </body></html>"#;
        let mut diags = alloc::vec::Vec::new();
        let dom = parse_html_with_diagnostics(html, &mut diags).expect("parse ok");
        let styles = compute_styles(&dom, &mut diags);
        let boxes = compute_layout_3d(&dom, &styles, Viewport::new(1280, 720, 1.0, 24));
        let half_id = dom
            .nodes
            .iter()
            .position(|n| n.attr("id") == Some("half"))
            .expect("half node");
        let huge_id = dom
            .nodes
            .iter()
            .position(|n| n.attr("id") == Some("huge"))
            .expect("huge node");
        assert!(
            (boxes[half_id].width - 200.0).abs() < 1.0,
            "50% of 400px flex row must be 200px, got {}",
            boxes[half_id].width
        );
        assert!(
            boxes[huge_id].width.is_finite(),
            "2e307% width must clamp to finite MAX_CSS_LENGTH, got {}",
            boxes[huge_id].width
        );
    }

    #[test]
    fn round3_quoted_css_comments_semicolons_and_flex_min_max_precedence() {
        let html = r#"<html><head><style>
            .a { content: "/*"; }
            .b { width: 120px; content: "x; width: 999px; y"; }
            #min_wins { min-width: 200px; max-width: 100px; height: 20px; }
        </style></head><body style="margin:0;padding:0;width:600px;">
            <div class="a"></div>
            <div id="b" class="b"></div>
            <div id="min_wins"></div>
            <div style="display:flex;width:400px;height:100px;">
                <div id="grow_cap" style="flex-grow:1;max-width:150px;max-height:40px;"></div>
            </div>
        </body></html>"#;
        let mut diags = alloc::vec::Vec::new();
        let dom = parse_html_with_diagnostics(html, &mut diags).expect("parse ok");
        let styles = compute_styles(&dom, &mut diags);
        let boxes = compute_layout_3d(&dom, &styles, Viewport::new(1280, 720, 1.0, 24));
        let find = |id: &str| {
            dom.nodes
                .iter()
                .position(|n| n.attr("id") == Some(id))
                .expect("node exists")
        };
        let b_box = &boxes[find("b")];
        assert!(
            (b_box.width - 120.0).abs() < 1.0,
            "quoted /* and quoted ; must keep .b width=120px, got {}",
            b_box.width
        );
        let min_box = &boxes[find("min_wins")];
        assert!(
            (min_box.width - 200.0).abs() < 1.0,
            "CSS min-width (200px) must override max-width (100px), got {}",
            min_box.width
        );
        let grow_box = &boxes[find("grow_cap")];
        assert!(
            (grow_box.width - 150.0).abs() < 1.0 && (grow_box.height - 40.0).abs() < 1.0,
            "flex-grow & stretch must honor max-width=150 & max-height=40, got {}x{}",
            grow_box.width,
            grow_box.height
        );

        // Round 4: inline style /* comments */, max-width:none cascade clear, flex min-width/redistribute & grid min/max!
        let r4_html = r#"<html><head><style>
            .cap { max-width: 100px; }
        </style></head><body style="margin:0;padding:0;width:600px;">
            <div id="c1" style="width: 100px; /* ; width: 999px; */ height: 20px;"></div>
            <div id="c2" style="/* note */ width: 200px; height: 20px;"></div>
            <div id="clr" class="cap" style="width: 300px; max-width: none; height: 20px;"></div>
            <div style="display:flex;width:400px;height:100px;">
                <div id="fa" style="min-width:300px;height:50px;"></div>
                <div id="fb" style="flex-grow:1;height:50px;"></div>
            </div>
            <div style="display:flex;width:400px;height:100px;">
                <div id="ga" style="width:100px;flex-grow:1;max-width:150px;"></div>
                <div id="gb" style="width:100px;flex-grow:1;"></div>
            </div>
            <div style="display:grid;grid-template-columns:1fr;grid-template-rows:100px;width:400px;height:100px;">
                <div id="grid_c" style="max-width:150px;max-height:40px;"></div>
            </div>
        </body></html>"#;
        let mut r4_diags = alloc::vec::Vec::new();
        let r4_dom = parse_html_with_diagnostics(r4_html, &mut r4_diags).expect("r4 parse ok");
        let r4_styles = compute_styles(&r4_dom, &mut r4_diags);
        let r4_boxes = compute_layout_3d(&r4_dom, &r4_styles, Viewport::new(1280, 720, 1.0, 24));
        let r4_find = |id: &str| {
            r4_dom.nodes
                .iter()
                .position(|n| n.attr("id") == Some(id))
                .expect("r4 node exists")
        };
        assert!((r4_boxes[r4_find("c1")].width - 100.0).abs() < 1.0);
        assert!((r4_boxes[r4_find("c2")].width - 200.0).abs() < 1.0);
        assert!((r4_boxes[r4_find("clr")].width - 300.0).abs() < 1.0);
        assert!((r4_boxes[r4_find("fa")].width - 300.0).abs() < 1.0);
        assert!((r4_boxes[r4_find("fb")].width - 100.0).abs() < 1.0);
        assert!((r4_boxes[r4_find("ga")].width - 150.0).abs() < 1.0);
        assert!((r4_boxes[r4_find("gb")].width - 250.0).abs() < 1.0);
        assert!((r4_boxes[r4_find("grid_c")].width - 150.0).abs() < 1.0);
        assert!((r4_boxes[r4_find("grid_c")].height - 40.0).abs() < 1.0);

        // Round 5: CSS comment token separation, multi-item flex-shrink clamping redistribution,
        // and CSS Grid % min/max resolved against track cell size (`col_w`/`row_h`), not container!
        let r5_html = r#"<html><head><style>
            div/*c*/span { width: 999px; }
        </style></head><body style="margin:0;padding:0;width:600px;">
            <div id="pad_c" style="width: 200px; height: 100px; padding: 10px/*c*/20px; width: 120px/*c*/!important;"></div>
            <div style="display:flex;width:300px;height:100px;">
                <div id="sa" style="min-width:250px;height:40px;"></div>
                <div id="sb" style="flex-shrink:10;height:40px;"></div>
                <div id="sc" style="flex-shrink:1;height:40px;"></div>
            </div>
            <div style="display:grid;grid-template-columns:200px 200px;grid-template-rows:100px;width:400px;height:100px;">
                <div id="gp" style="max-width:50%;max-height:50%;"></div>
            </div>
        </body></html>"#;
        let mut r5_diags = alloc::vec::Vec::new();
        let r5_dom = parse_html_with_diagnostics(r5_html, &mut r5_diags).expect("r5 parse ok");
        let r5_styles = compute_styles(&r5_dom, &mut r5_diags);
        let r5_boxes = compute_layout_3d(&r5_dom, &r5_styles, Viewport::new(1280, 720, 1.0, 24));
        let r5_find = |id: &str| {
            r5_dom.nodes
                .iter()
                .position(|n| n.attr("id") == Some(id))
                .expect("r5 node exists")
        };
        let pad_id = r5_find("pad_c");
        assert!(
            (r5_styles[pad_id].padding[0] - 10.0).abs() < 1e-6
                && (r5_styles[pad_id].padding[1] - 20.0).abs() < 1e-6,
            "10px/*c*/20px must parse as [10, 20, 10, 20], got {:?}",
            r5_styles[pad_id].padding
        );
        assert!(
            (r5_boxes[pad_id].width - 120.0).abs() < 1.0,
            "120px/*c*/!important must stay 120px, got {}",
            r5_boxes[pad_id].width
        );
        assert!(
            (r5_boxes[r5_find("sa")].width - 250.0).abs() < 1.0
                && r5_boxes[r5_find("sb")].width.abs() < 1.0
                && (r5_boxes[r5_find("sc")].width - 50.0).abs() < 1.0,
            "flex-shrink clamping at 0 must freeze #sb and redistribute remaining overflow to #sc (got a={}, b={}, c={})",
            r5_boxes[r5_find("sa")].width,
            r5_boxes[r5_find("sb")].width,
            r5_boxes[r5_find("sc")].width
        );
        assert!(
            (r5_boxes[r5_find("gp")].width - 100.0).abs() < 1.0
                && (r5_boxes[r5_find("gp")].height - 50.0).abs() < 1.0,
            "Grid item max-width:50%/max-height:50% must resolve against 200x100 track cell -> 100x50, got {}x{}",
            r5_boxes[r5_find("gp")].width,
            r5_boxes[r5_find("gp")].height
        );

        // Round 6: Compound selectors with inline comments (`div/*card*/.box`) MUST still match,
        // AND implicit/auto CSS Grid rows must NOT double-clamp or compound `%` min/max-height!
        let r6_html = r#"<html><head><style>
            @media/*c*/screen {
                div/*card*/.box { width: 200px; height: 24px; }
                .a/*c*/#hero { width: 180px; height: 24px; }
                div/*a*//*b*/.multi { width: 160px; height: 24px; }
                div./*c*/postdot { width: 140px; height: 24px; }
            }
        </style></head><body style="margin:0;padding:0;width:600px;">
            <div id="cmp_box" class="box"></div>
            <div id="hero" class="a"></div>
            <div id="cmp_multi" class="multi"></div>
            <div id="cmp_postdot" class="postdot"></div>
            <div style="display:grid;grid-template-columns:200px;width:200px;height:200px;">
                <div id="r0" style="height:80px;max-height:50%;"></div>
            </div>
            <div style="display:grid;grid-template-columns:200px;width:200px;height:200px;">
                <div id="g0" style="min-height:150%;">row0</div>
                <div id="g1" style="height:40px;">row1</div>
            </div>
        </body></html>"#;
        let mut r6_diags = alloc::vec::Vec::new();
        let r6_dom = parse_html_with_diagnostics(r6_html, &mut r6_diags).expect("r6 parse ok");
        let r6_styles = compute_styles(&r6_dom, &mut r6_diags);
        let r6_boxes = compute_layout_3d(&r6_dom, &r6_styles, Viewport::new(1280, 720, 1.0, 24));
        let r6_find = |id: &str| {
            r6_dom.nodes
                .iter()
                .position(|n| n.attr("id") == Some(id))
                .expect("r6 node exists")
        };
        assert!(
            (r6_boxes[r6_find("cmp_box")].width - 200.0).abs() < 1.0,
            "div/*card*/.box must match <div class=box> with width=200px, got {}",
            r6_boxes[r6_find("cmp_box")].width
        );
        assert!(
            (r6_boxes[r6_find("hero")].width - 180.0).abs() < 1.0,
            ".a/*c*/#hero must match with width=180px, got {}",
            r6_boxes[r6_find("hero")].width
        );
        assert!(
            (r6_boxes[r6_find("cmp_multi")].width - 160.0).abs() < 1.0,
            "div/*a*//*b*/.multi must stay compound with width=160px, got {}",
            r6_boxes[r6_find("cmp_multi")].width
        );
        assert!(
            (r6_boxes[r6_find("cmp_postdot")].width - 140.0).abs() < 1.0,
            "div./*c*/postdot must stay compound with width=140px, got {}",
            r6_boxes[r6_find("cmp_postdot")].width
        );
        assert!(
            (r6_boxes[r6_find("r0")].height - 80.0).abs() < 1.0,
            "Auto grid row height:80px max-height:50% (of 200px) must stay 80px, not double-clamp to 40px, got {}",
            r6_boxes[r6_find("r0")].height
        );
        let g0 = &r6_boxes[r6_find("g0")];
        let g1 = &r6_boxes[r6_find("g1")];
        assert!(
            (g0.height - 300.0).abs() < 1.0 && g1.top() <= g0.y + 1.0e-6,
            "Auto grid row min-height:150% must stay 300px without overlapping row1 (g0.y={}, g0.h={}, g1.top={})",
            g0.y,
            g0.height,
            g1.top()
        );
    }
}
