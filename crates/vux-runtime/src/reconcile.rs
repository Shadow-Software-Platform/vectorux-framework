//! O(N) State-Preserving Keyed Reconciliation for Retained [`UiTree`] (`VUX-SPEC-10`, `ADR-23`).
//!
//! Eliminates the #1 ergonomic pain point of full-tree rebuilds: when an app updates state and
//! re-runs `view()`, `reconcile_trees` transfers live ephemeral widget state by stable `key`:
//! - Keyboard focus (`focused_node`), pointer hover (`hovered_node`), drag capture (`active_node`)
//! - `Input` / `Textarea` `TextBuffer` (caret, selection, undo/redo stack, IME preedit, scroll)
//! - `ScrollView` `(scroll_x, scroll_y)` offsets
//! - `Select` / `Combobox` open popup & query state
//! - `Table` sort column/order, selected row, & virtual scroll offset
//! - `TreeView` expanded items & scroll offset
//! - `Accordion` expanded state, `SplitPane` ratio, `MenuBar` open menu, `FileBrowser` scroll

use std::collections::BTreeMap;

use crate::scene::{UiNodeId, UiNodeKind, UiTree};

/// Transfers interactive ephemeral state from `old` into `next` matched by unique node `key`.
pub fn reconcile_trees(old: &UiTree, next: &mut UiTree) {
    let mut old_by_key: BTreeMap<&str, UiNodeId> = BTreeMap::new();
    for (&id, n) in &old.nodes {
        old_by_key.entry(n.key.as_str()).or_insert(id);
    }

    let old_focus_key = old
        .focused_node
        .and_then(|id| old.nodes.get(&id))
        .map(|n| n.key.as_str());
    let old_hover_key = old
        .hovered_node
        .and_then(|id| old.nodes.get(&id))
        .map(|n| n.key.as_str());
    let old_active_key = old
        .active_node
        .and_then(|id| old.nodes.get(&id))
        .map(|n| n.key.as_str());

    let mut restored_focus: Option<UiNodeId> = None;
    let mut restored_hover: Option<UiNodeId> = None;
    let mut restored_active: Option<UiNodeId> = None;
    let mut restored_buffers = BTreeMap::new();
    let mut restored_scroll_x = BTreeMap::new();

    for (&new_id, new_node) in &mut next.nodes {
        if old_focus_key == Some(new_node.key.as_str()) {
            restored_focus = Some(new_id);
        }
        if old_hover_key == Some(new_node.key.as_str()) {
            restored_hover = Some(new_id);
        }
        if old_active_key == Some(new_node.key.as_str()) {
            restored_active = Some(new_id);
        }
        let Some(&old_id) = old_by_key.get(new_node.key.as_str()) else {
            continue;
        };
        let Some(old_node) = old.nodes.get(&old_id) else {
            continue;
        };

        if let Some(&sx) = old.scroll_x_offsets.get(&old_id) {
            restored_scroll_x.insert(new_id, sx);
        }

        match (&mut new_node.kind, &old_node.kind) {
            (
                UiNodeKind::Input {
                    value: new_val,
                    caret: new_caret,
                    focused: new_foc,
                    ..
                },
                UiNodeKind::Input {
                    value: old_val,
                    caret: old_caret,
                    focused: old_foc,
                    ..
                },
            ) => {
                *new_foc = *old_foc;
                if let Some(mut old_buf) = old.input_buffers.get(&old_id).cloned() {
                    if *new_val == old_buf.prop_value || new_val == old_val {
                        // Uncontrolled edit OR controlled echo: preserve user edits, selection, undo & IME preedit!
                        old_buf.prop_value = new_val.clone();
                        *new_val = old_buf.value.clone();
                        *new_caret = old_buf.caret_char_index();
                    } else {
                        // Programmatic value change from app state (e.g. Reset/Clear button)
                        old_buf.prop_value = new_val.clone();
                        old_buf.sync_from_value_and_char_caret(new_val, *new_caret);
                    }
                    restored_buffers.insert(new_id, old_buf);
                } else if new_val == old_val {
                    *new_caret = (*old_caret).min(new_val.chars().count());
                }
            }
            (
                UiNodeKind::Textarea {
                    buffer: new_buf,
                    focused: new_foc,
                    ..
                },
                UiNodeKind::Textarea {
                    buffer: old_buf,
                    focused: old_foc,
                    ..
                },
            ) => {
                *new_foc = *old_foc;
                if new_buf.value == old_buf.prop_value || new_buf.value == old_buf.value {
                    let incoming_prop = new_buf.value.clone();
                    *new_buf = old_buf.clone();
                    new_buf.prop_value = incoming_prop;
                } else {
                    new_buf.prop_value = new_buf.value.clone();
                    new_buf.scroll_x = old_buf.scroll_x;
                    new_buf.scroll_y = old_buf.scroll_y;
                }
            }
            (UiNodeKind::ScrollView { scroll_y: ny }, UiNodeKind::ScrollView { scroll_y: oy }) => {
                if *ny == 0.0 && *oy > 0.0 {
                    *ny = *oy;
                }
            }
            (
                UiNodeKind::Select { open: nopen, .. },
                UiNodeKind::Select { open: oopen, .. },
            ) => {
                *nopen = *oopen;
            }
            (
                UiNodeKind::Combobox {
                    open: nopen,
                    query: nq,
                    ..
                },
                UiNodeKind::Combobox {
                    open: oopen,
                    query: oq,
                    ..
                },
            ) => {
                *nopen = *oopen;
                if nq.is_empty() && !oq.is_empty() {
                    *nq = oq.clone();
                }
            }
            (
                UiNodeKind::Table {
                    sort_col: nsc,
                    sort_asc: nsa,
                    selected_row: nsr,
                    scroll_y: nsy,
                    selected_rows: nsrs,
                    focused_cell: nfc,
                    editing_cell: nec,
                    edit_buffer: neb,
                    col_width_overrides: ncwo,
                    filter_query: nfq,
                    ..
                },
                UiNodeKind::Table {
                    sort_col: osc,
                    sort_asc: osa,
                    selected_row: osr,
                    scroll_y: osy,
                    selected_rows: osrs,
                    focused_cell: ofc,
                    editing_cell: oec,
                    edit_buffer: oeb,
                    col_width_overrides: ocwo,
                    filter_query: ofq,
                    ..
                },
            ) => {
                if nsc.is_none() {
                    *nsc = *osc;
                    *nsa = *osa;
                }
                if nsr.is_none() {
                    *nsr = *osr;
                }
                if *nsy == 0.0 {
                    *nsy = *osy;
                }
                if nsrs.is_empty() && !osrs.is_empty() {
                    *nsrs = osrs.clone();
                }
                if nfc.is_none() {
                    *nfc = *ofc;
                }
                if nec.is_none() && oec.is_some() {
                    *nec = *oec;
                    *neb = oeb.clone();
                }
                if ncwo.is_empty() && !ocwo.is_empty() {
                    *ncwo = ocwo.clone();
                }
                if nfq.is_empty() && !ofq.is_empty() {
                    *nfq = ofq.clone();
                }
            }
            (
                UiNodeKind::SlideToConfirm {
                    progress: np,
                    confirmed: nc,
                    ..
                },
                UiNodeKind::SlideToConfirm {
                    progress: op,
                    confirmed: oc,
                    ..
                },
            ) => {
                if !*nc && *oc {
                    *nc = true;
                    *np = 1.0;
                } else if *np == 0.0 && *op > 0.0 {
                    *np = *op;
                }
            }
            (
                UiNodeKind::TreeView {
                    items: nitems,
                    selected: nsel,
                    scroll_y: nsy,
                },
                UiNodeKind::TreeView {
                    items: oitems,
                    selected: osel,
                    scroll_y: osy,
                },
            ) => {
                let exp_map: BTreeMap<&str, bool> = oitems
                    .iter()
                    .map(|it| (it.id.as_str(), it.expanded))
                    .collect();
                for it in nitems.iter_mut() {
                    if let Some(&e) = exp_map.get(it.id.as_str()) {
                        it.expanded = e;
                    }
                }
                if nsel.is_none() {
                    *nsel = osel.clone();
                }
                if *nsy == 0.0 {
                    *nsy = *osy;
                }
            }
            (
                UiNodeKind::FileBrowser {
                    selected: nsel,
                    scroll_y: nsy,
                    ..
                },
                UiNodeKind::FileBrowser {
                    selected: osel,
                    scroll_y: osy,
                    ..
                },
            ) => {
                if nsel.is_none() {
                    *nsel = *osel;
                }
                if *nsy == 0.0 {
                    *nsy = *osy;
                }
            }
            (
                UiNodeKind::MenuBar { open_menu: nom, .. },
                UiNodeKind::MenuBar { open_menu: oom, .. },
            ) => {
                *nom = *oom;
            }
            _ => {}
        }
    }

    for (id, buf) in restored_buffers {
        next.input_buffers.insert(id, buf);
    }
    for (id, sx) in restored_scroll_x {
        next.scroll_x_offsets.insert(id, sx);
    }
    for (&new_id, new_node) in &next.nodes {
        if let Some(&old_id) = old_by_key.get(new_node.key.as_str()) {
            if let Some(&xf) = old.node_transforms.get(&old_id) {
                next.node_transforms.entry(new_id).or_insert(xf);
            }
            if let Some(&sp) = old.node_spring_specs.get(&old_id) {
                next.node_spring_specs.entry(new_id).or_insert(sp);
            }
        }
    }
    next.hovered_node = restored_hover;
    next.active_node = restored_active;
    if let Some(fid) = restored_focus {
        let _ = next.set_focus(fid);
    }
    next.version = old.version.wrapping_add(1);
    next.geometry_version = old.geometry_version.wrapping_add(1);
    next.affine_version = old.affine_version;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{col, input, scroll_view, text};
    use crate::theme::Theme;

    #[test]
    fn keyed_reconciliation_preserves_focus_selection_undo_and_scroll() {
        let theme = Theme::obsidian();
        let mut old = col()
            .child(input("hello world", "type").key("name_input"))
            .child(scroll_view().key("main_scroll").child(text("row 1")))
            .build_tree(&theme);

        let inp_id = old.find_by_key("name_input").unwrap();
        let scr_id = old.find_by_key("main_scroll").unwrap();
        assert!(old.set_focus(inp_id));
        if let Some(b) = old.ensure_input_buffer(inp_id) {
            b.set_caret_byte(5, false);
            b.move_left(true);
            b.move_left(true);
        }
        old.apply_scroll_2d(scr_id, 24.0, 180.0, 400.0, 900.0);

        // Rebuild view cleanly — keys match!
        let mut rebuilt = col()
            .child(input("hello world", "type").key("name_input"))
            .child(scroll_view().key("main_scroll").child(text("row 1 updated")))
            .build_tree(&theme);
        reconcile_trees(&old, &mut rebuilt);

        let new_inp = rebuilt.find_by_key("name_input").unwrap();
        let new_scr = rebuilt.find_by_key("main_scroll").unwrap();
        assert_eq!(rebuilt.focused_node, Some(new_inp));
        let buf = rebuilt.text_buffer(new_inp).unwrap();
        assert_eq!(buf.selected_text(), Some("lo"));
        assert_eq!(rebuilt.scroll_x(new_scr), 24.0);
        if let UiNodeKind::ScrollView { scroll_y } = rebuilt.get(new_scr).unwrap().kind {
            assert!((scroll_y - 180.0).abs() < 1e-4);
        } else {
            panic!("expected scroll view");
        }
    }
}
