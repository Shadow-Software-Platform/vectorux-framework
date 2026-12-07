//! Real Cross-Platform OS Accessibility Bridge (`accesskit` 0.25 -> Windows UIA, macOS
//! NSAccessibility, Linux AT-SPI2).

use std::collections::BTreeSet;

use accesskit::{Action, Affine, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};

use crate::layout::ComputedLayout;
use crate::scene::{UiNode, UiNodeId, UiNodeKind, UiTree};

/// Converts a `UiNodeId` into an authoritative `accesskit::NodeId`.
#[inline]
pub fn node_id_to_accesskit(id: UiNodeId) -> NodeId {
    NodeId(id)
}

/// Compiles [`UiTree`] + [`ComputedLayout`] into `accesskit::TreeUpdate` at 1.0 DPI scale.
pub fn build_accesskit_tree_update(tree: &UiTree, layout: &ComputedLayout) -> TreeUpdate {
    build_accesskit_tree_update_scaled(tree, layout, 1.0)
}

/// Compiles [`UiTree`] + [`ComputedLayout`] into `accesskit::TreeUpdate` with HiDPI physical-pixel
/// root transform (`accesskit` expects final bounds in physical pixels).
pub fn build_accesskit_tree_update_scaled(
    tree: &UiTree,
    layout: &ComputedLayout,
    scale_factor: f64,
) -> TreeUpdate {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor.clamp(0.25, 8.0)
    } else {
        1.0
    };
    let mut nodes = Vec::with_capacity(tree.nodes.len().max(1));

    // When a top-layer modal is open, trap screen-reader focus & root children to the canonical topmost modal
    let active_root = tree.active_modal_root().unwrap_or(tree.root);

    let mut visited = BTreeSet::new();
    let mut claimed = BTreeSet::new();
    claimed.insert(active_root);
    let mut stack = vec![active_root];
    while let Some(nid) = stack.pop() {
        if !visited.insert(nid) {
            continue;
        }
        let Some(ui_node) = tree.get(nid) else {
            continue;
        };
        if !ui_node.visible && nid != active_root {
            continue;
        }
        let mut ak = build_node(ui_node, layout, nid == active_root, scale);
        let mut child_ak_ids = Vec::new();
        if ui_node.visible {
            for &cid in &ui_node.children {
                if !visited.contains(&cid)
                    && let Some(child) = tree.get(cid)
                    && child.visible
                    && !matches!(child.kind, UiNodeKind::Modal { .. })
                    && claimed.insert(cid)
                {
                    child_ak_ids.push(node_id_to_accesskit(cid));
                    stack.push(cid);
                }
            }
        }
        if !child_ak_ids.is_empty() {
            ak.set_children(child_ak_ids);
        }
        nodes.push((node_id_to_accesskit(nid), ak));
    }

    // Guarantee root is ALWAYS present so `accesskit_consumer` never panics even on hidden/empty roots
    if nodes.is_empty() {
        let mut fallback_root = Node::new(Role::Window);
        fallback_root.set_transform(Affine::scale(scale));
        nodes.push((node_id_to_accesskit(active_root), fallback_root));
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

fn build_node(ui_node: &UiNode, layout: &ComputedLayout, is_root: bool, scale: f64) -> Node {
    let role = if is_root && !matches!(ui_node.kind, UiNodeKind::Modal { .. }) {
        Role::Window
    } else {
        match ui_node.kind {
            UiNodeKind::ScrollView { .. } => Role::ScrollView,
            UiNodeKind::Container | UiNodeKind::Card => {
                if ui_node.layout.clip_overflow {
                    Role::Group
                } else {
                    Role::GenericContainer
                }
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
        }
    };

    let mut ak = Node::new(role);
    if is_root && (scale - 1.0).abs() > 1e-6 {
        ak.set_transform(Affine::scale(scale));
    }

    if let Some(rect) = layout.rects.get(&ui_node.id)
        && rect.x.is_finite()
        && rect.y.is_finite()
        && rect.w.is_finite()
        && rect.h.is_finite()
    {
        ak.set_bounds(Rect {
            x0: rect.x as f64,
            y0: rect.y as f64,
            x1: (rect.x + rect.w) as f64,
            y1: (rect.y + rect.h) as f64,
        });
    }

    if ui_node.layout.clip_overflow || matches!(ui_node.kind, UiNodeKind::ScrollView { .. }) {
        ak.set_clips_children();
    }

    let label = ui_node.a11y.label.as_deref().or_else(|| {
        if matches!(ui_node.kind, UiNodeKind::Input { .. }) {
            None
        } else {
            ui_node.display_text()
        }
    });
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
        UiNodeKind::Input {
            value, placeholder, ..
        } => {
            ak.set_value(value.as_str());
            if !placeholder.is_empty() {
                ak.set_placeholder(placeholder.as_str());
            }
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
            if value.is_finite() && min.is_finite() && max.is_finite() {
                ak.set_numeric_value(*value);
                ak.set_min_numeric_value(*min);
                ak.set_max_numeric_value(*max);
            }
            ak.add_action(Action::SetValue);
            ak.add_action(Action::Increment);
            ak.add_action(Action::Decrement);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Progress { value, max } => {
            if value.is_finite() && max.is_finite() {
                ak.set_numeric_value(*value);
                ak.set_min_numeric_value(0.0);
                ak.set_max_numeric_value(*max);
            }
        }
        UiNodeKind::ScrollView { scroll_y } => {
            let max_y = layout
                .scroll_max_y
                .get(&ui_node.id)
                .copied()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(0.0);
            let sy = if scroll_y.is_finite() {
                scroll_y.clamp(0.0, max_y)
            } else {
                0.0
            };
            ak.set_scroll_y(sy as f64);
            ak.set_scroll_y_min(0.0);
            ak.set_scroll_y_max(max_y as f64);
        }
        UiNodeKind::Modal { .. } => {
            ak.set_modal();
        }
        _ => {}
    }

    ak
}
