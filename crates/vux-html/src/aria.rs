//! `#![forbid(unsafe_code)]` schema-validated `VuxAriaTree` accessibility projection,
//! `<input type="password">` zero-cleartext guard, clamped WCAG 2.1 contrast auditing,
//! and deterministic canonical JSON serialization for Studio ARIA mirror & AI Agent consumers
//! (`VUX-SPEC-03` §3.4.1, FR-04).

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vux_math::{Aabb3D, OklchColor, VuxError, wcag_contrast_ratio};

use crate::layout3d::LayoutBox3D;
use crate::parser::{
    ComputedStyle3D, CssDisplay, CssVisibility, DomNode, DomNodeKind, DomTree, NodeId,
};
use crate::scene_ir::{FormControlValue, FormState, SceneIr};
use crate::tags::{HtmlTag, InputType};

/// Canonical schema version stamped into every serialized `VuxAriaTree`.
pub const VUX_ARIA_SCHEMA_VERSION: &str = "vux-aria/1.0";

/// Unicode bullet character (`U+2022`) used exclusively to mask `<input type="password">` values.
pub const PASSWORD_MASK_CHAR: char = '\u{2022}';

/// Normalized WAI-ARIA 1.2 / HTML-AAM state flags for a `VuxAriaNode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AriaStates {
    pub focusable: bool,
    pub expanded: Option<bool>,
    pub checked: Option<bool>,
    pub selected: Option<bool>,
    pub disabled: bool,
    pub invalid: bool,
    pub required: bool,
    pub readonly: bool,
    pub modal: bool,
    pub pressed: Option<bool>,
    pub hidden: bool,
}

/// Canonical accessibility tree node mapped 1:1 to UIA / AXUIElement / AT-SPI / WAI-ARIA semantics.
#[derive(Debug, Clone, PartialEq)]
pub struct VuxAriaNode {
    pub dom_node_id: NodeId,
    pub role: &'static str,
    pub name: String,
    pub value: String,
    pub states: AriaStates,
    pub bounds_3d: Aabb3D,
    pub tab_index: Option<i32>,
    pub live_region: Option<&'static str>,
    /// Strictly `true` for `<input type="password">`: enforces zero cleartext leakage in both IR and JSON.
    pub is_password_masked: bool,
    pub wcag_contrast: Option<f64>,
    /// Indices of child nodes inside `VuxAriaTree::nodes`.
    pub children: Vec<u32>,
}

impl VuxAriaNode {
    /// Masks any raw password text into an equal-char-count string of `'•'` (`U+2022`),
    /// guaranteeing zero cleartext bytes survive.
    pub fn mask_password_str(raw: &str) -> String {
        let count = raw.chars().count();
        let mut out = String::with_capacity(count * PASSWORD_MASK_CHAR.len_utf8());
        for _ in 0..count {
            out.push(PASSWORD_MASK_CHAR);
        }
        out
    }

    /// Enforces password masking in place whenever `self.is_password_masked` is set.
    pub fn enforce_password_mask(&mut self) {
        if self.is_password_masked {
            self.value = Self::mask_password_str(&self.value);
        }
    }

    #[inline]
    pub const fn focusable(&self) -> bool {
        self.states.focusable
    }

    #[inline]
    pub const fn expanded(&self) -> Option<bool> {
        self.states.expanded
    }

    #[inline]
    pub const fn checked(&self) -> Option<bool> {
        self.states.checked
    }

    #[inline]
    pub const fn disabled(&self) -> bool {
        self.states.disabled
    }

    #[inline]
    pub const fn modal(&self) -> bool {
        self.states.modal
    }
}

/// Schema-validated deterministic accessibility tree (`VuxAriaTree`).
#[derive(Debug, Clone, PartialEq)]
pub struct VuxAriaTree {
    pub schema_version: &'static str,
    pub nodes: Vec<VuxAriaNode>,
    pub root_indices: Vec<u32>,
    pub focus_order: Vec<NodeId>,
}

impl Default for VuxAriaTree {
    fn default() -> Self {
        Self {
            schema_version: VUX_ARIA_SCHEMA_VERSION,
            nodes: Vec::new(),
            root_indices: Vec::new(),
            focus_order: Vec::new(),
        }
    }
}

impl VuxAriaTree {
    /// Validates structural, geometric, WCAG, and `<input type="password">` zero-cleartext invariants.
    pub fn validate(&self) -> Result<(), VuxError> {
        let count = self.nodes.len();
        for &r in &self.root_indices {
            if (r as usize) >= count {
                return Err(VuxError::CorruptStream);
            }
        }
        for node in &self.nodes {
            if node.role.is_empty() {
                return Err(VuxError::InvalidFormat);
            }
            node.bounds_3d.min.require_finite()?;
            node.bounds_3d.max.require_finite()?;
            if node.bounds_3d.min.x > node.bounds_3d.max.x
                || node.bounds_3d.min.y > node.bounds_3d.max.y
                || node.bounds_3d.min.z > node.bounds_3d.max.z
            {
                return Err(VuxError::InvalidDimension);
            }
            if node.is_password_masked
                && !node.value.chars().all(|c| c == PASSWORD_MASK_CHAR)
            {
                return Err(VuxError::InvalidFormat);
            }
            if let Some(cr) = node.wcag_contrast
                && (!cr.is_finite() || !(1.0..=21.0).contains(&cr))
            {
                return Err(VuxError::InvalidDimension);
            }
            for &c in &node.children {
                if (c as usize) >= count {
                    return Err(VuxError::CorruptStream);
                }
            }
        }
        Ok(())
    }

    /// Serializes this `VuxAriaTree` to deterministic RFC 8259 canonical JSON for the Studio
    /// ARIA mirror and AI Agent consumers, re-enforcing `<input type="password">` masking on output.
    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(self.nodes.len() * 192 + 128);
        out.push_str("{\"schema_version\":");
        push_json_str(&mut out, self.schema_version);
        out.push_str(",\"root_indices\":[");
        for (i, &r) in self.root_indices.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!("{r}"));
        }
        out.push_str("],\"focus_order\":[");
        for (i, &fid) in self.focus_order.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!("{}", fid.0));
        }
        out.push_str("],\"nodes\":[");

        for (i, node) in self.nodes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let safe_value = if node.is_password_masked {
                VuxAriaNode::mask_password_str(&node.value)
            } else {
                node.value.clone()
            };
            out.push_str(&format!("{{\"dom_node_id\":{},\"role\":", node.dom_node_id.0));
            push_json_str(&mut out, node.role);
            out.push_str(",\"name\":");
            push_json_str(&mut out, &node.name);
            out.push_str(",\"value\":");
            push_json_str(&mut out, &safe_value);
            out.push_str(",\"is_password_masked\":");
            out.push_str(if node.is_password_masked { "true" } else { "false" });
            out.push_str(",\"tab_index\":");
            match node.tab_index {
                Some(t) => out.push_str(&format!("{t}")),
                None => out.push_str("null"),
            }
            out.push_str(",\"live_region\":");
            match node.live_region {
                Some(lr) => push_json_str(&mut out, lr),
                None => out.push_str("null"),
            }
            out.push_str(",\"wcag_contrast\":");
            match node.wcag_contrast {
                Some(cr) if cr.is_finite() => out.push_str(&format!("{cr:.4}")),
                _ => out.push_str("null"),
            }
            out.push_str(",\"states\":{");
            out.push_str(&format!(
                "\"focusable\":{},\"expanded\":{},\"checked\":{},\"selected\":{},\"disabled\":{},\"invalid\":{},\"required\":{},\"readonly\":{},\"modal\":{},\"pressed\":{},\"hidden\":{}",
                node.states.focusable,
                opt_bool_json(node.states.expanded),
                opt_bool_json(node.states.checked),
                opt_bool_json(node.states.selected),
                node.states.disabled,
                node.states.invalid,
                node.states.required,
                node.states.readonly,
                node.states.modal,
                opt_bool_json(node.states.pressed),
                node.states.hidden,
            ));
            out.push_str("},\"bounds_3d\":{\"min\":[");
            out.push_str(&format!(
                "{:.4},{:.4},{:.4}],\"max\":[{:.4},{:.4},{:.4}]}}",
                finite_or_zero(node.bounds_3d.min.x),
                finite_or_zero(node.bounds_3d.min.y),
                finite_or_zero(node.bounds_3d.min.z),
                finite_or_zero(node.bounds_3d.max.x),
                finite_or_zero(node.bounds_3d.max.y),
                finite_or_zero(node.bounds_3d.max.z),
            ));
            out.push_str(",\"children\":[");
            for (ci, &cidx) in node.children.iter().enumerate() {
                if ci > 0 {
                    out.push(',');
                }
                out.push_str(&format!("{cidx}"));
            }
            out.push_str("]}");
        }

        out.push_str("]}");
        out
    }
}

/// Projects a compiled `SceneIr` into its canonical, password-safe `VuxAriaTree`.
pub fn build_aria_tree(scene: &SceneIr) -> VuxAriaTree {
    build_aria_tree_from_parts(
        &scene.dom,
        &scene.styles,
        &scene.layout_boxes,
        &scene.forms,
        scene.background,
    )
}

/// Strictly iterative (`zero recursion`) ARIA tree builder from DOM, cascaded styles, 3D boxes,
/// and form control states (`VUX-SPEC-03` §3.4.1).
pub fn build_aria_tree_from_parts(
    dom: &DomTree,
    styles: &[ComputedStyle3D],
    boxes: &[LayoutBox3D],
    forms: &BTreeMap<NodeId, FormState>,
    scene_bg: OklchColor,
) -> VuxAriaTree {
    build_aria_tree_with_options(dom, styles, boxes, forms, scene_bg, true)
}

/// Strictly iterative (`zero recursion`) ARIA tree builder respecting `scripting_enabled`,
/// visibility, inertness, closed `<details>`/`<dialog>`/`popover`, `<template>` inertness,
/// and `<fieldset disabled>` with first-`<legend>` exemption (`DEF-RT-2A-03`, `DEF-RT-2A-05`).
pub(crate) fn build_aria_tree_with_options(
    dom: &DomTree,
    styles: &[ComputedStyle3D],
    boxes: &[LayoutBox3D],
    forms: &BTreeMap<NodeId, FormState>,
    scene_bg: OklchColor,
    scripting_enabled: bool,
) -> VuxAriaTree {
    let mut tree = VuxAriaTree::default();
    if dom.nodes.is_empty() {
        return tree;
    }

    // DEF-RT-2A-05: Index `<label for="target_id">` -> label text strictly iteratively,
    // skipping inert `<template>` subtrees!
    let mut label_for_index: BTreeMap<String, String> = BTreeMap::new();
    {
        let mut lstack: Vec<NodeId> = Vec::with_capacity(64);
        lstack.push(dom.root);
        while let Some(lid) = lstack.pop() {
            let Some(node) = dom.get(lid) else {
                continue;
            };
            if node.html_tag() == Some(HtmlTag::Template) {
                continue;
            }
            if let DomNodeKind::Element {
                tag: HtmlTag::Label,
                attrs,
                ..
            } = &node.kind
                && let Some(target) = attrs.get("for")
                && !target.is_empty()
            {
                let txt = dom.collect_text_content(node.id);
                let trimmed = txt.trim();
                if !trimmed.is_empty() {
                    label_for_index
                        .entry(target.clone())
                        .or_insert_with(|| String::from(trimmed));
                }
            }
            for &cid in node.children.iter().rev() {
                lstack.push(cid);
            }
        }
    }

    // Flatten FormState control values & errors by control NodeId for O(log N) lookup
    let mut control_values: BTreeMap<NodeId, &FormControlValue> = BTreeMap::new();
    let mut control_errors: BTreeMap<NodeId, bool> = BTreeMap::new();
    for fs in forms.values() {
        for (&cid, val) in &fs.controls {
            control_values.insert(cid, val);
        }
        for &cid in fs.validation_errors.keys() {
            control_errors.insert(cid, true);
        }
    }

    // Iterative pre-order walk tracking active visibility / fieldset-disabled / optgroup-disabled state
    struct WalkFrame {
        id: NodeId,
        parent_aria: Option<u32>,
        effective_bg: OklchColor,
        fieldset_disabled: bool,
        optgroup_disabled: bool,
    }

    let mut stack: Vec<WalkFrame> = Vec::with_capacity(64);
    stack.push(WalkFrame {
        id: dom.root,
        parent_aria: None,
        effective_bg: scene_bg,
        fieldset_disabled: false,
        optgroup_disabled: false,
    });

    let mut positive_tab_focus: Vec<(i32, usize, NodeId)> = Vec::new();
    let mut normal_tab_focus: Vec<NodeId> = Vec::new();
    let mut doc_ord: usize = 0;

    while let Some(frame) = stack.pop() {
        let Some(node) = dom.get(frame.id) else {
            continue;
        };
        let style = styles.get(frame.id.as_usize());
        let lbox = boxes
            .get(frame.id.as_usize())
            .copied()
            .unwrap_or_default();

        // Skip non-rendered, hidden, inert, closed-dialog, closed-popover, and active-script `<noscript>` subtrees
        let aria_hidden = node
            .attr("aria-hidden")
            .is_some_and(|v| v.eq_ignore_ascii_case("true"));
        if aria_hidden || node.has_attr("hidden") || node.has_attr("inert") || node.is_closed_popover() {
            continue;
        }
        if let Some(st) = style
            && st.display == CssDisplay::None
            && !matches!(node.kind, DomNodeKind::Document)
        {
            continue;
        }
        if let Some(tag) = node.html_tag() {
            if matches!(
                tag,
                HtmlTag::Head
                    | HtmlTag::Style
                    | HtmlTag::Script
                    | HtmlTag::Template
                    | HtmlTag::Meta
                    | HtmlTag::Link
                    | HtmlTag::Base
                    | HtmlTag::Title
                    | HtmlTag::Datalist
                    | HtmlTag::Source
                    | HtmlTag::Track
                    | HtmlTag::Col
                    | HtmlTag::Colgroup
            ) {
                continue;
            }
            if tag == HtmlTag::Dialog && !node.has_attr("open") {
                continue;
            }
            if tag == HtmlTag::Noscript && scripting_enabled {
                continue;
            }
        }

        let effective_bg = match style {
            Some(st) if st.background.a > 0.05 => st.background,
            _ => frame.effective_bg,
        };

        // CSS `visibility: hidden` / `collapse` hides this node from AT & focus (descendants with
        // explicit `visibility: visible` may still appear when walked).
        let is_css_invisible = !matches!(node.kind, DomNodeKind::Document)
            && style.is_some_and(|st| st.visibility != CssVisibility::Visible);

        let mut next_parent = frame.parent_aria;

        if !is_css_invisible
            && let Some(mut aria_node) = project_aria_node(
                dom,
                node,
                style,
                lbox,
                effective_bg,
                frame.fieldset_disabled,
                frame.optgroup_disabled,
                &label_for_index,
                &control_values,
                &control_errors,
            )
        {
            aria_node.enforce_password_mask();
            let my_idx = tree.nodes.len() as u32;
            if aria_node.states.focusable && !aria_node.states.disabled && !aria_node.states.hidden
            {
                match aria_node.tab_index {
                    Some(ti) if ti > 0 => positive_tab_focus.push((ti, doc_ord, node.id)),
                    Some(ti) if ti < 0 => {}
                    _ => normal_tab_focus.push(node.id),
                }
                doc_ord += 1;
            }
            if let Some(pidx) = frame.parent_aria {
                tree.nodes[pidx as usize].children.push(my_idx);
            } else {
                tree.root_indices.push(my_idx);
            }
            tree.nodes.push(aria_node);
            next_parent = Some(my_idx);
        }

        // DEF-RT-2A-03: Closed `<details>` exposes ONLY its first direct `<summary>` child!
        if node.html_tag() == Some(HtmlTag::Details) && !node.has_attr("open") {
            if let Some(first_summary) = node.children.iter().copied().find(|&cid| {
                dom.get(cid)
                    .is_some_and(|c| c.html_tag() == Some(HtmlTag::Summary))
            }) {
                stack.push(WalkFrame {
                    id: first_summary,
                    parent_aria: next_parent,
                    effective_bg,
                    fieldset_disabled: frame.fieldset_disabled,
                    optgroup_disabled: frame.optgroup_disabled,
                });
            }
            continue;
        }

        // DEF-RT-2A-03: `<fieldset disabled>` disables all descendants EXCEPT those inside its first direct `<legend>`.
        let fieldset_disables_here =
            node.html_tag() == Some(HtmlTag::Fieldset) && node.has_attr("disabled");
        let first_legend_id = if fieldset_disables_here {
            node.children.iter().copied().find(|&cid| {
                dom.get(cid)
                    .is_some_and(|c| c.html_tag() == Some(HtmlTag::Legend))
            })
        } else {
            None
        };
        let next_optgroup_disabled = frame.optgroup_disabled
            || (node.html_tag() == Some(HtmlTag::Optgroup) && node.has_attr("disabled"));

        for &child_id in node.children.iter().rev() {
            let child_fieldset_disabled = frame.fieldset_disabled
                || (fieldset_disables_here && first_legend_id != Some(child_id));
            stack.push(WalkFrame {
                id: child_id,
                parent_aria: next_parent,
                effective_bg,
                fieldset_disabled: child_fieldset_disabled,
                optgroup_disabled: next_optgroup_disabled,
            });
        }
    }

    // Deterministic keyboard tab focus order: positive tabindex ascending (doc order tie-break), then 0/native
    positive_tab_focus.sort_by_key(|&(ti, ord, _)| (ti, ord));
    tree.focus_order
        .extend(positive_tab_focus.into_iter().map(|(_, _, id)| id));
    tree.focus_order.extend(normal_tab_focus);

    tree
}

/// Strictly iterative predicate verifying whether `id` is eligible to participate in sequential
/// keyboard focus order (`DEF-RT-2A-03`).
///
/// Rejects: `tabindex < 0`, `disabled`, `aria-disabled="true"`, `<fieldset disabled>` (respecting
/// first-`<legend>` exemption), `<optgroup disabled>` on `<option>`, `hidden`, `inert`,
/// `display:none`, `visibility:hidden`/`collapse`, closed `<details>` non-first-`<summary>` body,
/// closed `<dialog>`, closed `popover`, active-script `<noscript>`, `<template>`, and metadata tags.
pub(crate) fn is_focusable_eligible(
    dom: &DomTree,
    styles: &[ComputedStyle3D],
    id: NodeId,
    scripting_enabled: bool,
) -> bool {
    let Some(node) = dom.get(id) else {
        return false;
    };
    let Some(attrs) = node.attrs() else {
        return false;
    };

    // Negative tabindex is explicitly excluded from sequential keyboard tab order.
    if parse_tab_index(attrs).is_some_and(|t| t < 0) {
        return false;
    }

    // Self-level disabled / hidden / inert / closed popover / invisible / metadata checks.
    if attrs.contains_key("disabled")
        || attrs
            .get("aria-disabled")
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
        || attrs.contains_key("hidden")
        || attrs.contains_key("inert")
        || node.is_closed_popover()
    {
        return false;
    }
    if let Some(st) = styles.get(id.as_usize())
        && (st.display == CssDisplay::None || st.visibility != CssVisibility::Visible)
    {
        return false;
    }
    if let Some(tag) = node.html_tag() {
        if node.input_type() == Some(InputType::Hidden) {
            return false;
        }
        if matches!(
            tag,
            HtmlTag::Head
                | HtmlTag::Style
                | HtmlTag::Script
                | HtmlTag::Template
                | HtmlTag::Meta
                | HtmlTag::Link
                | HtmlTag::Base
                | HtmlTag::Title
                | HtmlTag::Datalist
                | HtmlTag::Source
                | HtmlTag::Track
                | HtmlTag::Col
                | HtmlTag::Colgroup
        ) {
            return false;
        }
        if tag == HtmlTag::Dialog && !attrs.contains_key("open") {
            return false;
        }
        if tag == HtmlTag::Noscript && scripting_enabled {
            return false;
        }
    }

    let is_fieldset_affected = matches!(
        node.html_tag(),
        Some(
            HtmlTag::Input
                | HtmlTag::Button
                | HtmlTag::Select
                | HtmlTag::Textarea
                | HtmlTag::Fieldset
                | HtmlTag::Option
                | HtmlTag::Optgroup
        )
    );
    let is_option = node.html_tag() == Some(HtmlTag::Option);

    // Strictly iterative ancestor walk bounded by `dom.nodes.len()` (cycle-safe, zero recursion).
    let mut prev = id;
    let mut cur_opt = node.parent;
    let max_steps = dom.nodes.len();
    let mut steps = 0usize;

    while let Some(anc_id) = cur_opt {
        if steps >= max_steps {
            break;
        }
        steps += 1;
        let Some(anc) = dom.get(anc_id) else {
            break;
        };
        if anc.has_attr("hidden") || anc.has_attr("inert") || anc.is_closed_popover() {
            return false;
        }
        if !matches!(anc.kind, DomNodeKind::Document)
            && styles
                .get(anc_id.as_usize())
                .is_some_and(|st| st.display == CssDisplay::None)
        {
            return false;
        }
        if let Some(anc_tag) = anc.html_tag() {
            if matches!(
                anc_tag,
                HtmlTag::Head
                    | HtmlTag::Style
                    | HtmlTag::Script
                    | HtmlTag::Template
                    | HtmlTag::Datalist
            ) {
                return false;
            }
            if anc_tag == HtmlTag::Noscript && scripting_enabled {
                return false;
            }
            if anc_tag == HtmlTag::Dialog && !anc.has_attr("open") {
                return false;
            }
            if anc_tag == HtmlTag::Details && !anc.has_attr("open") {
                let first_summary = anc.children.iter().copied().find(|&cid| {
                    dom.get(cid)
                        .is_some_and(|c| c.html_tag() == Some(HtmlTag::Summary))
                });
                if first_summary != Some(prev) {
                    return false;
                }
            }
            if is_fieldset_affected && anc_tag == HtmlTag::Fieldset && anc.has_attr("disabled") {
                let first_legend = anc.children.iter().copied().find(|&cid| {
                    dom.get(cid)
                        .is_some_and(|c| c.html_tag() == Some(HtmlTag::Legend))
                });
                if first_legend != Some(prev) {
                    return false;
                }
            }
            if is_option && anc_tag == HtmlTag::Optgroup && anc.has_attr("disabled") {
                return false;
            }
        }
        prev = anc_id;
        cur_opt = anc.parent;
    }

    true
}

/// Merges element-specific `VuxAriaNode` overrides emitted by `w1..w5` into the canonical
/// `VuxAriaTree` by `dom_node_id` (`DEF-RT-2A-08`), preserving tree hierarchy, visibility/inertness
/// exclusions, disabled/tabindex guards, and `<input type="password">` zero-cleartext masking.
pub(crate) fn merge_aria_overrides(
    tree: &mut VuxAriaTree,
    overrides: &[VuxAriaNode],
    dom: &DomTree,
    styles: &[ComputedStyle3D],
    scripting_enabled: bool,
) {
    if overrides.is_empty() || tree.nodes.is_empty() {
        return;
    }

    let mut id_to_idx: BTreeMap<NodeId, usize> = BTreeMap::new();
    for (idx, node) in tree.nodes.iter().enumerate() {
        id_to_idx.entry(node.dom_node_id).or_insert(idx);
    }

    for ov in overrides {
        let Some(&idx) = id_to_idx.get(&ov.dom_node_id) else {
            // Hidden, inert, metadata, or closed-container nodes excluded from `tree` remain excluded.
            continue;
        };
        let existing = &mut tree.nodes[idx];

        let has_explicit_author_role = dom
            .get(ov.dom_node_id)
            .and_then(|n| n.attr("role"))
            .and_then(normalize_known_aria_role)
            .is_some();
        if !has_explicit_author_role && !ov.role.is_empty() {
            existing.role = ov.role;
        }

        if existing.name.is_empty() && !ov.name.is_empty() {
            existing.name = ov.name.clone();
        }
        if existing.value.is_empty() && !ov.value.is_empty() {
            existing.value = ov.value.clone();
        }

        existing.is_password_masked |= ov.is_password_masked;
        existing.enforce_password_mask();

        existing.states.disabled |= ov.states.disabled;
        existing.states.hidden |= ov.states.hidden;
        existing.states.invalid |= ov.states.invalid;
        existing.states.required |= ov.states.required;
        existing.states.readonly |= ov.states.readonly;
        existing.states.modal |= ov.states.modal;
        if ov.states.expanded.is_some() {
            existing.states.expanded = ov.states.expanded;
        }
        if ov.states.checked.is_some() {
            existing.states.checked = ov.states.checked;
        }
        if ov.states.selected.is_some() {
            existing.states.selected = ov.states.selected;
        }
        if ov.states.pressed.is_some() {
            existing.states.pressed = ov.states.pressed;
        }
        if existing.tab_index.is_none() {
            existing.tab_index = ov.tab_index;
        }
        if ov.live_region.is_some() {
            existing.live_region = ov.live_region;
        }
        if let Some(cr) = ov.wcag_contrast
            && cr.is_finite()
            && (1.0..=21.0).contains(&cr)
        {
            existing.wcag_contrast = Some(cr);
        }

        // Preserve focusability invariants against disabled/hidden/inert/tabindex<0 guards
        existing.states.focusable = (existing.states.focusable || ov.states.focusable)
            && !existing.states.disabled
            && !existing.states.hidden
            && is_focusable_eligible(dom, styles, existing.dom_node_id, scripting_enabled);

        if ov.bounds_3d.min.is_finite()
            && ov.bounds_3d.max.is_finite()
            && ov.bounds_3d.min.x <= ov.bounds_3d.max.x
            && ov.bounds_3d.min.y <= ov.bounds_3d.max.y
            && ov.bounds_3d.min.z <= ov.bounds_3d.max.z
        {
            let span = (ov.bounds_3d.max.x - ov.bounds_3d.min.x)
                + (ov.bounds_3d.max.y - ov.bounds_3d.min.y)
                + (ov.bounds_3d.max.z - ov.bounds_3d.min.z);
            if span.is_finite() && span > 0.0 {
                existing.bounds_3d = ov.bounds_3d;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn project_aria_node(
    dom: &DomTree,
    node: &DomNode,
    style: Option<&ComputedStyle3D>,
    lbox: LayoutBox3D,
    effective_bg: OklchColor,
    fieldset_disabled: bool,
    optgroup_disabled: bool,
    label_for_index: &BTreeMap<String, String>,
    control_values: &BTreeMap<NodeId, &FormControlValue>,
    control_errors: &BTreeMap<NodeId, bool>,
) -> Option<VuxAriaNode> {
    let bounds_3d = lbox.aabb();

    match &node.kind {
        DomNodeKind::Document => Some(VuxAriaNode {
            dom_node_id: node.id,
            role: "document",
            name: find_document_title(dom),
            value: String::new(),
            states: AriaStates::default(),
            bounds_3d,
            tab_index: None,
            live_region: None,
            is_password_masked: false,
            wcag_contrast: None,
            children: Vec::new(),
        }),
        DomNodeKind::Text(_) => None,
        DomNodeKind::SvgElement { tag, attrs, .. } => {
            let role = match tag {
                crate::tags::SvgCoreTag::Svg => "graphics-document",
                crate::tags::SvgCoreTag::G | crate::tags::SvgCoreTag::Symbol => "group",
                crate::tags::SvgCoreTag::A => "link",
                crate::tags::SvgCoreTag::Text | crate::tags::SvgCoreTag::Tspan => "text",
                _ => return None,
            };
            let name = attrs
                .get("aria-label")
                .cloned()
                .unwrap_or_default();
            Some(VuxAriaNode {
                dom_node_id: node.id,
                role,
                name,
                value: String::new(),
                states: AriaStates::default(),
                bounds_3d,
                tab_index: parse_tab_index(attrs),
                live_region: parse_live_region(attrs, None),
                is_password_masked: false,
                wcag_contrast: compute_contrast(style, effective_bg),
                children: Vec::new(),
            })
        }
        DomNodeKind::MathElement { tag, attrs, .. } => {
            if *tag != crate::tags::MathCoreTag::Math {
                return None;
            }
            Some(VuxAriaNode {
                dom_node_id: node.id,
                role: "math",
                name: attrs
                    .get("aria-label")
                    .cloned()
                    .unwrap_or_else(|| dom.collect_text_content(node.id).trim().into()),
                value: String::new(),
                states: AriaStates::default(),
                bounds_3d,
                tab_index: parse_tab_index(attrs),
                live_region: parse_live_region(attrs, None),
                is_password_masked: false,
                wcag_contrast: compute_contrast(style, effective_bg),
                children: Vec::new(),
            })
        }
        DomNodeKind::Element { tag, attrs, .. } => {
            let input_ty = if *tag == HtmlTag::Input {
                Some(InputType::from_attr(
                    attrs.get("type").map_or("text", String::as_str),
                ))
            } else {
                None
            };
            if input_ty == Some(InputType::Hidden) {
                return None;
            }
            let is_password = input_ty == Some(InputType::Password);
            let is_switch = input_ty == Some(InputType::Checkbox) && attrs.contains_key("switch");

            let role = attrs
                .get("role")
                .and_then(|r| normalize_known_aria_role(r))
                .unwrap_or_else(|| implicit_html_aria_role(*tag, input_ty, is_switch, attrs));

            let name = compute_accessible_name(dom, node.id, *tag, input_ty, attrs, label_for_index);

            let raw_value = compute_control_value(
                dom,
                node.id,
                *tag,
                input_ty,
                attrs,
                control_values.get(&node.id).copied(),
            );
            let value = if is_password {
                VuxAriaNode::mask_password_str(&raw_value)
            } else {
                raw_value
            };

            let tab_index = parse_tab_index(attrs);
            let is_fieldset_affected = matches!(
                *tag,
                HtmlTag::Input
                    | HtmlTag::Button
                    | HtmlTag::Select
                    | HtmlTag::Textarea
                    | HtmlTag::Fieldset
                    | HtmlTag::Option
                    | HtmlTag::Optgroup
            );
            let disabled = attrs.contains_key("disabled")
                || attrs
                    .get("aria-disabled")
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"))
                || (fieldset_disabled && is_fieldset_affected)
                || (optgroup_disabled && *tag == HtmlTag::Option);
            let natively_focusable = is_natively_focusable(*tag, input_ty, attrs);
            let focusable = !disabled
                && (natively_focusable || tab_index.is_some_and(|t| t >= 0));

            let expanded = attrs
                .get("aria-expanded")
                .and_then(|v| parse_aria_bool(v))
                .or_else(|| {
                    if *tag == HtmlTag::Details {
                        Some(attrs.contains_key("open"))
                    } else {
                        None
                    }
                });

            let checked = attrs
                .get("aria-checked")
                .and_then(|v| parse_aria_bool(v))
                .or_else(|| {
                    if matches!(input_ty, Some(InputType::Checkbox | InputType::Radio)) {
                        if let Some(FormControlValue::Bool { checked, .. }) =
                            control_values.get(&node.id).copied()
                        {
                            Some(*checked)
                        } else {
                            Some(attrs.contains_key("checked"))
                        }
                    } else {
                        None
                    }
                });

            let selected = attrs
                .get("aria-selected")
                .and_then(|v| parse_aria_bool(v))
                .or_else(|| {
                    if *tag == HtmlTag::Option {
                        Some(attrs.contains_key("selected"))
                    } else {
                        None
                    }
                });

            let invalid = control_errors.get(&node.id).copied().unwrap_or(false)
                || attrs
                    .get("aria-invalid")
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"));

            let modal = (*tag == HtmlTag::Dialog && attrs.contains_key("open"))
                || attrs
                    .get("aria-modal")
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"));

            let default_live = match *tag {
                HtmlTag::Output => Some("polite"),
                _ if role == "alert" => Some("assertive"),
                _ if role == "status" => Some("polite"),
                _ => None,
            };

            let states = AriaStates {
                focusable,
                expanded,
                checked,
                selected,
                disabled,
                invalid,
                required: attrs.contains_key("required")
                    || attrs
                        .get("aria-required")
                        .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                readonly: attrs.contains_key("readonly")
                    || attrs
                        .get("aria-readonly")
                        .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                modal,
                pressed: attrs.get("aria-pressed").and_then(|v| parse_aria_bool(v)),
                hidden: attrs.contains_key("hidden"),
            };

            Some(VuxAriaNode {
                dom_node_id: node.id,
                role,
                name,
                value,
                states,
                bounds_3d,
                tab_index,
                live_region: parse_live_region(attrs, default_live),
                is_password_masked: is_password,
                wcag_contrast: compute_contrast(style, effective_bg),
                children: Vec::new(),
            })
        }
    }
}

/// Finds the first non-empty `<title>` outside inert `<template>` subtrees (`DEF-RT-2A-05`).
fn find_document_title(dom: &DomTree) -> String {
    let mut stack: Vec<NodeId> = Vec::with_capacity(64);
    stack.push(dom.root);
    while let Some(id) = stack.pop() {
        let Some(node) = dom.get(id) else {
            continue;
        };
        if node.html_tag() == Some(HtmlTag::Template) {
            continue;
        }
        if node.html_tag() == Some(HtmlTag::Title) {
            let t = dom.collect_text_content(node.id);
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                return String::from(trimmed);
            }
            continue;
        }
        for &cid in node.children.iter().rev() {
            stack.push(cid);
        }
    }
    String::new()
}

fn compute_accessible_name(
    dom: &DomTree,
    id: NodeId,
    tag: HtmlTag,
    input_ty: Option<InputType>,
    attrs: &BTreeMap<String, String>,
    label_for_index: &BTreeMap<String, String>,
) -> String {
    if let Some(lbl) = attrs.get("aria-label")
        && !lbl.trim().is_empty()
    {
        return String::from(lbl.trim());
    }
    if let Some(alt) = attrs.get("alt")
        && !alt.trim().is_empty()
    {
        return String::from(alt.trim());
    }
    if let Some(html_id) = attrs.get("id")
        && let Some(lbl) = label_for_index.get(html_id)
    {
        return lbl.clone();
    }
    if tag == HtmlTag::Input {
        // For button-like inputs, value is the visible label; NEVER for password!
        if matches!(
            input_ty,
            Some(InputType::Submit | InputType::Reset | InputType::Button)
        ) && let Some(v) = attrs.get("value")
            && !v.trim().is_empty()
        {
            return String::from(v.trim());
        }
        if let Some(ph) = attrs.get("placeholder")
            && !ph.trim().is_empty()
        {
            return String::from(ph.trim());
        }
        if let Some(t) = attrs.get("title")
            && !t.trim().is_empty()
        {
            return String::from(t.trim());
        }
        return String::new();
    }
    if let Some(t) = attrs.get("title")
        && !t.trim().is_empty()
    {
        return String::from(t.trim());
    }
    if matches!(
        tag,
        HtmlTag::A
            | HtmlTag::Button
            | HtmlTag::H1
            | HtmlTag::H2
            | HtmlTag::H3
            | HtmlTag::H4
            | HtmlTag::H5
            | HtmlTag::H6
            | HtmlTag::Label
            | HtmlTag::Legend
            | HtmlTag::Option
            | HtmlTag::Summary
            | HtmlTag::Caption
            | HtmlTag::Figcaption
            | HtmlTag::Th
            | HtmlTag::Td
            | HtmlTag::Li
            | HtmlTag::P
    ) {
        let txt = dom.collect_text_content(id);
        let trimmed = txt.trim();
        if !trimmed.is_empty() {
            return String::from(trimmed);
        }
    }
    String::new()
}

fn compute_control_value(
    dom: &DomTree,
    id: NodeId,
    tag: HtmlTag,
    input_ty: Option<InputType>,
    attrs: &BTreeMap<String, String>,
    state_val: Option<&FormControlValue>,
) -> String {
    if let Some(fv) = state_val {
        return match fv {
            FormControlValue::Text(s) => s.clone(),
            FormControlValue::Bool { checked, .. } => {
                String::from(if *checked { "true" } else { "false" })
            }
            FormControlValue::Number(v) => format!("{v}"),
            FormControlValue::Color(c) => format!("oklch({:.4} {:.4} {:.4})", c.l, c.c, c.h),
            FormControlValue::Temporal {
                year,
                month,
                day,
                hour,
                minute,
                second,
                ..
            } => format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"),
            FormControlValue::SelectedIndex(Some(idx)) => format!("{idx}"),
            FormControlValue::SelectedIndex(None) => String::new(),
            FormControlValue::Files(files) => files.join(", "),
        };
    }

    match tag {
        HtmlTag::Input => {
            if matches!(
                input_ty,
                Some(InputType::Submit | InputType::Reset | InputType::Button | InputType::Image)
            ) {
                String::new()
            } else {
                attrs.get("value").cloned().unwrap_or_default()
            }
        }
        HtmlTag::Textarea | HtmlTag::Output => {
            String::from(dom.collect_text_content(id).trim())
        }
        HtmlTag::Progress | HtmlTag::Meter | HtmlTag::Option | HtmlTag::Data => {
            attrs.get("value").cloned().unwrap_or_default()
        }
        HtmlTag::Time => attrs.get("datetime").cloned().unwrap_or_default(),
        _ => String::new(),
    }
}

fn compute_contrast(style: Option<&ComputedStyle3D>, bg: OklchColor) -> Option<f64> {
    let st = style?;
    wcag_contrast_ratio(st.color, bg).ok()
}

fn parse_tab_index(attrs: &BTreeMap<String, String>) -> Option<i32> {
    attrs.get("tabindex")?.trim().parse::<i32>().ok()
}

fn parse_aria_bool(v: &str) -> Option<bool> {
    if v.eq_ignore_ascii_case("true") {
        Some(true)
    } else if v.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

fn parse_live_region(
    attrs: &BTreeMap<String, String>,
    default_val: Option<&'static str>,
) -> Option<&'static str> {
    if let Some(v) = attrs.get("aria-live") {
        if v.eq_ignore_ascii_case("polite") {
            return Some("polite");
        } else if v.eq_ignore_ascii_case("assertive") {
            return Some("assertive");
        } else if v.eq_ignore_ascii_case("off") {
            return Some("off");
        }
    }
    default_val
}

#[inline]
fn is_active_contenteditable(attrs: &BTreeMap<String, String>) -> bool {
    if let Some(ce) = attrs.get("contenteditable") {
        let v = ce.trim();
        return v.is_empty()
            || v.eq_ignore_ascii_case("true")
            || v.eq_ignore_ascii_case("plaintext-only");
    }
    false
}

fn is_natively_focusable(
    tag: HtmlTag,
    input_ty: Option<InputType>,
    attrs: &BTreeMap<String, String>,
) -> bool {
    if is_active_contenteditable(attrs) {
        return true;
    }
    match tag {
        HtmlTag::A | HtmlTag::Area => attrs.contains_key("href"),
        HtmlTag::Input => input_ty != Some(InputType::Hidden),
        HtmlTag::Button
        | HtmlTag::Select
        | HtmlTag::Textarea
        | HtmlTag::Summary
        | HtmlTag::Iframe => true,
        HtmlTag::Audio | HtmlTag::Video => attrs.contains_key("controls"),
        _ => false,
    }
}

fn normalize_known_aria_role(raw: &str) -> Option<&'static str> {
    let first = raw.split_ascii_whitespace().next()?;
    let mapped = if first.eq_ignore_ascii_case("alert") {
        "alert"
    } else if first.eq_ignore_ascii_case("alertdialog") {
        "alertdialog"
    } else if first.eq_ignore_ascii_case("application") {
        "application"
    } else if first.eq_ignore_ascii_case("article") {
        "article"
    } else if first.eq_ignore_ascii_case("banner") {
        "banner"
    } else if first.eq_ignore_ascii_case("button") {
        "button"
    } else if first.eq_ignore_ascii_case("cell") {
        "cell"
    } else if first.eq_ignore_ascii_case("checkbox") {
        "checkbox"
    } else if first.eq_ignore_ascii_case("columnheader") {
        "columnheader"
    } else if first.eq_ignore_ascii_case("combobox") {
        "combobox"
    } else if first.eq_ignore_ascii_case("complementary") {
        "complementary"
    } else if first.eq_ignore_ascii_case("contentinfo") {
        "contentinfo"
    } else if first.eq_ignore_ascii_case("dialog") {
        "dialog"
    } else if first.eq_ignore_ascii_case("document") {
        "document"
    } else if first.eq_ignore_ascii_case("figure") {
        "figure"
    } else if first.eq_ignore_ascii_case("form") {
        "form"
    } else if first.eq_ignore_ascii_case("grid") {
        "grid"
    } else if first.eq_ignore_ascii_case("group") {
        "group"
    } else if first.eq_ignore_ascii_case("heading") {
        "heading"
    } else if first.eq_ignore_ascii_case("img") {
        "img"
    } else if first.eq_ignore_ascii_case("link") {
        "link"
    } else if first.eq_ignore_ascii_case("list") {
        "list"
    } else if first.eq_ignore_ascii_case("listbox") {
        "listbox"
    } else if first.eq_ignore_ascii_case("listitem") {
        "listitem"
    } else if first.eq_ignore_ascii_case("main") {
        "main"
    } else if first.eq_ignore_ascii_case("math") {
        "math"
    } else if first.eq_ignore_ascii_case("menu") {
        "menu"
    } else if first.eq_ignore_ascii_case("menuitem") {
        "menuitem"
    } else if first.eq_ignore_ascii_case("meter") {
        "meter"
    } else if first.eq_ignore_ascii_case("navigation") {
        "navigation"
    } else if first.eq_ignore_ascii_case("none") || first.eq_ignore_ascii_case("presentation") {
        "none"
    } else if first.eq_ignore_ascii_case("option") {
        "option"
    } else if first.eq_ignore_ascii_case("progressbar") {
        "progressbar"
    } else if first.eq_ignore_ascii_case("radio") {
        "radio"
    } else if first.eq_ignore_ascii_case("radiogroup") {
        "radiogroup"
    } else if first.eq_ignore_ascii_case("region") {
        "region"
    } else if first.eq_ignore_ascii_case("row") {
        "row"
    } else if first.eq_ignore_ascii_case("rowgroup") {
        "rowgroup"
    } else if first.eq_ignore_ascii_case("rowheader") {
        "rowheader"
    } else if first.eq_ignore_ascii_case("search") {
        "search"
    } else if first.eq_ignore_ascii_case("searchbox") {
        "searchbox"
    } else if first.eq_ignore_ascii_case("separator") {
        "separator"
    } else if first.eq_ignore_ascii_case("slider") {
        "slider"
    } else if first.eq_ignore_ascii_case("spinbutton") {
        "spinbutton"
    } else if first.eq_ignore_ascii_case("status") {
        "status"
    } else if first.eq_ignore_ascii_case("switch") {
        "switch"
    } else if first.eq_ignore_ascii_case("tab") {
        "tab"
    } else if first.eq_ignore_ascii_case("table") {
        "table"
    } else if first.eq_ignore_ascii_case("tablist") {
        "tablist"
    } else if first.eq_ignore_ascii_case("tabpanel") {
        "tabpanel"
    } else if first.eq_ignore_ascii_case("textbox") {
        "textbox"
    } else if first.eq_ignore_ascii_case("toolbar") {
        "toolbar"
    } else if first.eq_ignore_ascii_case("tooltip") {
        "tooltip"
    } else {
        return None;
    };
    Some(mapped)
}

fn implicit_html_aria_role(
    tag: HtmlTag,
    input_ty: Option<InputType>,
    is_switch: bool,
    attrs: &BTreeMap<String, String>,
) -> &'static str {
    match tag {
        HtmlTag::Html | HtmlTag::Body => "document",
        HtmlTag::Header => "banner",
        HtmlTag::Nav => "navigation",
        HtmlTag::Main => "main",
        HtmlTag::Aside => "complementary",
        HtmlTag::Footer => "contentinfo",
        HtmlTag::Article => "article",
        HtmlTag::Section => "region",
        HtmlTag::Search => "search",
        HtmlTag::H1 | HtmlTag::H2 | HtmlTag::H3 | HtmlTag::H4 | HtmlTag::H5 | HtmlTag::H6 => {
            "heading"
        }
        HtmlTag::P => "paragraph",
        HtmlTag::Hr => "separator",
        HtmlTag::Blockquote => "blockquote",
        HtmlTag::Ol | HtmlTag::Ul | HtmlTag::Menu => "list",
        HtmlTag::Li => "listitem",
        HtmlTag::Figure => "figure",
        HtmlTag::A | HtmlTag::Area => {
            if attrs.contains_key("href") {
                "link"
            } else {
                "generic"
            }
        }
        HtmlTag::Table => "table",
        HtmlTag::Caption => "caption",
        HtmlTag::Thead | HtmlTag::Tbody | HtmlTag::Tfoot => "rowgroup",
        HtmlTag::Tr => "row",
        HtmlTag::Th => {
            if attrs.get("scope").is_some_and(|s| {
                let st = s.trim();
                st.eq_ignore_ascii_case("row") || st.eq_ignore_ascii_case("rowgroup")
            }) {
                "rowheader"
            } else {
                "columnheader"
            }
        }
        HtmlTag::Td => "cell",
        HtmlTag::Img | HtmlTag::Picture | HtmlTag::Canvas => "img",
        HtmlTag::Video | HtmlTag::Audio => "application",
        HtmlTag::Iframe | HtmlTag::Object | HtmlTag::Embed => "region",
        HtmlTag::Form => "form",
        HtmlTag::Fieldset | HtmlTag::Optgroup | HtmlTag::Details | HtmlTag::Hgroup => "group",
        HtmlTag::Button | HtmlTag::Summary => "button",
        HtmlTag::Select => {
            if attrs.contains_key("multiple") {
                "listbox"
            } else {
                "combobox"
            }
        }
        HtmlTag::Option => "option",
        HtmlTag::Textarea => "textbox",
        HtmlTag::Output => "status",
        HtmlTag::Progress => "progressbar",
        HtmlTag::Meter => "meter",
        HtmlTag::Dialog => "dialog",
        HtmlTag::Svg => "graphics-document",
        HtmlTag::Math => "math",
        HtmlTag::Input => match input_ty.unwrap_or(InputType::Text) {
            InputType::Search => "searchbox",
            InputType::Number => "spinbutton",
            InputType::Range => "slider",
            InputType::Checkbox => {
                if is_switch {
                    "switch"
                } else {
                    "checkbox"
                }
            }
            InputType::Radio => "radio",
            InputType::Submit | InputType::Reset | InputType::Button | InputType::Image | InputType::File => {
                "button"
            }
            _ => "textbox",
        },
        HtmlTag::Code => "code",
        HtmlTag::Strong => "strong",
        HtmlTag::Em => "emphasis",
        HtmlTag::Mark => "mark",
        HtmlTag::Del => "deletion",
        HtmlTag::Ins => "insertion",
        HtmlTag::Sub => "subscript",
        HtmlTag::Sup => "superscript",
        HtmlTag::Time => "time",
        _ => {
            if is_active_contenteditable(attrs) {
                "textbox"
            } else {
                "generic"
            }
        }
    }
}

#[inline]
fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

#[inline]
fn opt_bool_json(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "true",
        Some(false) => "false",
        None => "null",
    }
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
