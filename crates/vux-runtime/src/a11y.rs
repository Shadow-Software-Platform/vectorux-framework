//! Real Cross-Platform OS Accessibility Bridge (`accesskit` 0.25 -> Windows UIA, macOS
//! NSAccessibility, Linux AT-SPI2).

use accesskit::{Action, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};

use crate::layout::ComputedLayout;
use crate::scene::{UiNode, UiNodeId, UiNodeKind, UiTree};

/// Converts a `UiNodeId` into an authoritative `accesskit::NodeId`.
#[inline]
pub fn node_id_to_accesskit(id: UiNodeId) -> NodeId {
    NodeId(id)
}

/// Compiles the retained [`UiTree`] and computed [`ComputedLayout`] into a full
/// `accesskit::TreeUpdate` consumable directly by Windows UIA, macOS NSAccessibility,
/// Linux AT-SPI2 (via `accesskit_winit`), and headless assistive-tech tests.
pub fn build_accesskit_tree_update(tree: &UiTree, layout: &ComputedLayout) -> TreeUpdate {
    let mut nodes = Vec::with_capacity(tree.nodes.len());

    // When a top-layer modal is open, trap screen-reader focus & root children to the modal
    // so assistive technology does not navigate obscured background elements.
    let active_root = layout.modal_roots.last().copied().unwrap_or(tree.root);

    let mut stack = vec![active_root];
    while let Some(nid) = stack.pop() {
        let Some(ui_node) = tree.get(nid) else {
            continue;
        };
        if !ui_node.visible {
            continue;
        }
        let mut ak = build_node(ui_node, layout);
        let mut child_ak_ids = Vec::new();
        for &cid in &ui_node.children {
            if let Some(child) = tree.get(cid)
                && child.visible
                && !matches!(child.kind, UiNodeKind::Modal { open: false, .. })
            {
                child_ak_ids.push(node_id_to_accesskit(cid));
                stack.push(cid);
            }
        }
        if !child_ak_ids.is_empty() {
            ak.set_children(child_ak_ids);
        }
        nodes.push((node_id_to_accesskit(nid), ak));
    }

    let focus = tree
        .focused_node
        .filter(|fid| nodes.iter().any(|(id, _)| *id == node_id_to_accesskit(*fid)))
        .unwrap_or(active_root);

    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(node_id_to_accesskit(active_root))),
        tree_id: TreeId::ROOT,
        focus: node_id_to_accesskit(focus),
    }
}

fn build_node(ui_node: &UiNode, layout: &ComputedLayout) -> Node {
    let role = match ui_node.kind {
        UiNodeKind::Container | UiNodeKind::Card | UiNodeKind::ScrollView { .. } => {
            Role::GenericContainer
        }
        UiNodeKind::Text { .. } | UiNodeKind::Badge { .. } => Role::Label,
        UiNodeKind::Button { .. } => Role::Button,
        UiNodeKind::Input { .. } => Role::TextInput,
        UiNodeKind::Checkbox { .. } => Role::CheckBox,
        UiNodeKind::Switch { .. } => Role::Switch,
        UiNodeKind::Slider { .. } => Role::Slider,
        UiNodeKind::Progress { .. } => Role::ProgressIndicator,
        UiNodeKind::Divider => Role::Splitter,
        UiNodeKind::Modal { .. } => Role::Dialog,
    };

    let mut ak = Node::new(role);

    if let Some(rect) = layout.rects.get(&ui_node.id) {
        ak.set_bounds(Rect {
            x0: rect.x as f64,
            y0: rect.y as f64,
            x1: (rect.x + rect.w) as f64,
            y1: (rect.y + rect.h) as f64,
        });
    }

    let label = ui_node
        .a11y
        .label
        .as_deref()
        .or_else(|| ui_node.display_text());
    if let Some(lbl) = label
        && !lbl.is_empty()
    {
        ak.set_label(lbl);
    }

    if let Some(desc) = &ui_node.a11y.description {
        ak.set_description(desc.as_str());
    }
    if ui_node.a11y.disabled {
        ak.set_disabled();
    }

    match &ui_node.kind {
        UiNodeKind::Button { .. } => {
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Input { value, .. } => {
            ak.set_value(value.as_str());
            ak.add_action(Action::Focus);
            ak.add_action(Action::SetValue);
        }
        UiNodeKind::Checkbox { checked, .. } | UiNodeKind::Switch { checked, .. } => {
            ak.set_toggled(if *checked {
                Toggled::True
            } else {
                Toggled::False
            });
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Slider { value, min, max, .. } => {
            ak.set_numeric_value(*value);
            ak.set_min_numeric_value(*min);
            ak.set_max_numeric_value(*max);
            ak.add_action(Action::SetValue);
            ak.add_action(Action::Increment);
            ak.add_action(Action::Decrement);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Progress { value, max } => {
            ak.set_numeric_value(*value);
            ak.set_min_numeric_value(0.0);
            ak.set_max_numeric_value(*max);
        }
        UiNodeKind::Modal { .. } => {
            ak.set_modal();
        }
        _ => {}
    }

    ak
}
