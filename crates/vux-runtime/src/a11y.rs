//! Real Cross-Platform OS Accessibility Bridge (`accesskit` 0.25 -> Windows UIA, macOS
//! NSAccessibility, Linux AT-SPI2).

use std::collections::BTreeSet;

use accesskit::{Action, Affine, Live, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use vux_math::Vec3;

use crate::enterprise::PermissionPolicy;
use crate::layout::{ComputedLayout, LayoutRect};
use crate::scene::{AriaLive, SplatCamera, SplatClusterLandmark, UiNode, UiNodeId, UiNodeKind, UiTree};

/// Converts a `UiNodeId` into an authoritative `accesskit::NodeId`.
#[inline]
pub fn node_id_to_accesskit(id: UiNodeId) -> NodeId {
    NodeId(id)
}

/// Derives a deterministic, collision-free `accesskit::NodeId` for a [`SplatClusterLandmark`]
/// child inside a [`UiNodeKind::SplatViewport`] (`Role::GraphicsObject`).
#[inline]
pub fn splat_cluster_node_id(viewport_id: UiNodeId, cluster_idx: usize) -> NodeId {
    let raw = 0x8000_0000_0000_0000u64
        | ((viewport_id & 0xFFFF_FFFF) << 24)
        | ((cluster_idx as u64) & 0x00FF_FFFF);
    NodeId(raw)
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
        let mut ak = build_node(tree, ui_node, layout, nid == active_root, scale);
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
            if let UiNodeKind::SplatViewport {
                camera, clusters, ..
            } = &ui_node.kind
            {
                let vp_rect = layout.rects.get(&nid).copied();
                for (cluster_idx, landmark) in clusters.iter().enumerate() {
                    if cluster_idx >= 0x0100_0000 {
                        break;
                    }
                    let cid = splat_cluster_node_id(nid, cluster_idx);
                    child_ak_ids.push(cid);
                    let c_node = build_splat_cluster_node(landmark, camera, vp_rect);
                    nodes.push((cid, c_node));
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

fn build_node(
    tree: &UiTree,
    ui_node: &UiNode,
    layout: &ComputedLayout,
    is_root: bool,
    scale: f64,
) -> Node {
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
            UiNodeKind::Textarea { .. } => Role::MultilineTextInput,
            UiNodeKind::NumberInput { .. } => Role::SpinButton,
            UiNodeKind::Checkbox { .. } => Role::CheckBox,
            UiNodeKind::Switch { .. } => Role::Switch,
            UiNodeKind::RadioGroup { .. } => Role::RadioGroup,
            UiNodeKind::Slider { .. } | UiNodeKind::SlideToConfirm { .. } => Role::Slider,
            UiNodeKind::Select { .. } | UiNodeKind::Combobox { .. } => Role::ComboBox,
            UiNodeKind::ColorPicker { .. } => Role::ColorWell,
            UiNodeKind::Tabs { .. } => Role::TabList,
            UiNodeKind::Table { .. } => Role::Table,
            UiNodeKind::TreeView { .. } | UiNodeKind::FileBrowser { .. } => Role::Tree,
            UiNodeKind::Accordion { .. } => Role::Button,
            UiNodeKind::SplitPane { .. } => Role::Splitter,
            UiNodeKind::MenuBar { .. } => Role::MenuBar,
            UiNodeKind::ContextMenu { .. } => Role::Menu,
            UiNodeKind::Popover { .. } => Role::Dialog,
            UiNodeKind::Tooltip { .. } => Role::Tooltip,
            UiNodeKind::ToastStack { .. } => Role::Alert,
            UiNodeKind::Progress { .. } | UiNodeKind::Spinner { .. } => Role::ProgressIndicator,
            UiNodeKind::Divider => Role::Splitter,
            UiNodeKind::VectorIcon { .. } => Role::Image,
            UiNodeKind::VectorChart { .. } | UiNodeKind::VectorCanvas { .. } => Role::Canvas,
            UiNodeKind::Modal { .. } => Role::Dialog,
            UiNodeKind::SplatViewport { .. } => Role::GraphicsDocument,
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
        if matches!(ui_node.kind, UiNodeKind::Input { .. } | UiNodeKind::Textarea { .. }) {
            None
        } else if matches!(
            ui_node.kind,
            UiNodeKind::SplatViewport { .. }
                | UiNodeKind::Table { .. }
                | UiNodeKind::TreeView { .. }
                | UiNodeKind::FileBrowser { .. }
                | UiNodeKind::VectorCanvas { .. }
                | UiNodeKind::VectorIcon { .. }
        ) {
            Some(ui_node.key.as_str())
        } else {
            match &ui_node.kind {
                UiNodeKind::NumberInput { label, .. }
                | UiNodeKind::RadioGroup { label, .. }
                | UiNodeKind::ColorPicker { label, .. } => Some(label.as_str()),
                UiNodeKind::VectorChart { title, .. } => Some(title.as_str()),
                _ => ui_node.display_text(),
            }
        }
    });
    if let Some(lbl) = label
        && !lbl.is_empty()
    {
        ak.set_label(lbl);
    }

    let mut base_desc = if let Some(desc) = &ui_node.a11y.description {
        Some(desc.clone())
    } else if let UiNodeKind::SplatViewport { semantics, .. } = &ui_node.kind
        && !semantics.summary.trim().is_empty()
    {
        Some(semantics.summary.clone())
    } else if matches!(ui_node.kind, UiNodeKind::SlideToConfirm { .. }) {
        Some(String::from("Slide right or press Enter to confirm"))
    } else {
        None
    };

    if ui_node.a11y.disabled {
        ak.set_disabled();
    }
    match &ui_node.permission {
        PermissionPolicy::Allowed => {}
        PermissionPolicy::ReadOnly { reason } => {
            ak.set_read_only();
            if !reason.trim().is_empty() {
                base_desc = Some(match base_desc {
                    Some(prev) if !prev.trim().is_empty() => format!("{prev} ({reason})"),
                    _ => reason.clone(),
                });
            }
        }
        PermissionPolicy::Denied { reason } => {
            ak.set_disabled();
            if !reason.trim().is_empty() {
                base_desc = Some(match base_desc {
                    Some(prev) if !prev.trim().is_empty() => format!("{prev} ({reason})"),
                    _ => reason.clone(),
                });
            }
        }
    }
    if let Some(desc) = base_desc
        && !desc.trim().is_empty()
    {
        ak.set_description(desc);
    }
    match ui_node.a11y.live {
        AriaLive::Polite => ak.set_live(Live::Polite),
        AriaLive::Assertive => ak.set_live(Live::Assertive),
        AriaLive::Off => {
            if matches!(ui_node.kind, UiNodeKind::ToastStack { .. }) {
                ak.set_live(Live::Assertive);
            }
        }
    }

    match &ui_node.kind {
        UiNodeKind::Button { .. } => {
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Input {
            value, placeholder, ..
        } => {
            let masked = tree
                .text_buffer(ui_node.id)
                .is_some_and(|b| b.masked);
            if masked {
                let dots: String = core::iter::repeat_n('\u{2022}', value.chars().count()).collect();
                ak.set_value(dots);
            } else {
                ak.set_value(value.as_str());
            }
            if !placeholder.is_empty() {
                ak.set_placeholder(placeholder.as_str());
            }
            ak.add_action(Action::Focus);
            ak.add_action(Action::SetValue);
        }
        UiNodeKind::Textarea {
            buffer,
            placeholder,
            ..
        } => {
            ak.set_value(buffer.value.as_str());
            if !placeholder.is_empty() {
                ak.set_placeholder(placeholder.as_str());
            }
            ak.add_action(Action::Focus);
            ak.add_action(Action::SetValue);
        }
        UiNodeKind::NumberInput { value, min, max, .. } => {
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
        UiNodeKind::Checkbox { checked, .. } => {
            if tree.indeterminate_checkboxes.contains(&ui_node.id) {
                ak.set_toggled(Toggled::Mixed);
            } else {
                ak.set_toggled(if *checked {
                    Toggled::True
                } else {
                    Toggled::False
                });
            }
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Switch { checked, .. } => {
            ak.set_toggled(if *checked {
                Toggled::True
            } else {
                Toggled::False
            });
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::RadioGroup {
            options, selected, ..
        } => {
            if let Some(opt) = options.get(*selected) {
                ak.set_value(opt.as_str());
            }
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Select {
            options,
            selected,
            open,
            ..
        } => {
            if let Some(opt) = selected.and_then(|i| options.get(i)) {
                ak.set_value(opt.as_str());
            }
            ak.set_expanded(*open);
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Combobox {
            options,
            selected,
            query,
            open,
            ..
        } => {
            if !query.is_empty() {
                ak.set_value(query.as_str());
            } else if let Some(opt) = selected.and_then(|i| options.get(i)) {
                ak.set_value(opt.as_str());
            }
            ak.set_expanded(*open);
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
            ak.add_action(Action::SetValue);
        }
        UiNodeKind::ColorPicker { l, c, h_deg, .. } => {
            ak.set_value(format!("oklch({l:.2} {c:.3} {h_deg:.0}deg)"));
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Tabs { tabs, active } => {
            if let Some(lbl) = tabs.get(*active) {
                ak.set_value(lbl.as_str());
            }
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Accordion { expanded, .. } => {
            ak.set_expanded(*expanded);
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::Table { rows, columns, .. } => {
            ak.set_row_count(rows.len());
            ak.set_column_count(columns.len());
            ak.add_action(Action::Focus);
        }
        UiNodeKind::TreeView { selected, .. } => {
            if let Some(sel) = selected {
                ak.set_value(sel.as_str());
            }
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::FileBrowser { current_dir, .. } => {
            ak.set_value(current_dir.as_str());
            ak.add_action(Action::Click);
            ak.add_action(Action::Focus);
        }
        UiNodeKind::SplitPane { ratio, .. } => {
            if ratio.is_finite() {
                ak.set_numeric_value(*ratio as f64);
                ak.set_min_numeric_value(0.1);
                ak.set_max_numeric_value(0.9);
            }
            ak.add_action(Action::Focus);
        }
        UiNodeKind::MenuBar { .. } | UiNodeKind::ContextMenu { .. } => {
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
        UiNodeKind::SlideToConfirm {
            progress,
            confirmed,
            ..
        } => {
            let pct = if *confirmed {
                100.0
            } else if progress.is_finite() {
                (progress.clamp(0.0, 1.0) as f64) * 100.0
            } else {
                0.0
            };
            ak.set_numeric_value(pct);
            ak.set_min_numeric_value(0.0);
            ak.set_max_numeric_value(100.0);
            ak.add_action(Action::Focus);
            ak.add_action(Action::Click);
            ak.add_action(Action::Increment);
            ak.add_action(Action::Decrement);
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
            let max_x = layout
                .scroll_max_x
                .get(&ui_node.id)
                .copied()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(0.0);
            let sx = tree.scroll_x(ui_node.id).clamp(0.0, max_x);
            ak.set_scroll_x(sx as f64);
            ak.set_scroll_x_min(0.0);
            ak.set_scroll_x_max(max_x as f64);
        }
        UiNodeKind::Modal { .. } => {
            ak.set_modal();
        }
        UiNodeKind::SplatViewport { .. } => {
            ak.set_clips_children();
            ak.add_action(Action::Focus);
        }
        UiNodeKind::VectorCanvas { .. } => {
            ak.add_action(Action::Focus);
        }
        _ => {}
    }

    ak
}

fn build_splat_cluster_node(
    landmark: &SplatClusterLandmark,
    camera: &SplatCamera,
    vp_rect: Option<LayoutRect>,
) -> Node {
    let mut ak = Node::new(Role::GraphicsObject);
    let lbl = if landmark.label.trim().is_empty() {
        format!("Cluster {}", landmark.id)
    } else {
        landmark.label.clone()
    };
    ak.set_label(lbl);
    ak.set_description(format!(
        "Cluster {} ({} samples), spread=({:.2}, {:.2}, {:.2})",
        landmark.id,
        landmark.sample_count,
        landmark.spread_1sigma[0],
        landmark.spread_1sigma[1],
        landmark.spread_1sigma[2],
    ));
    ak.add_action(Action::Focus);

    if let Some(vr) = vp_rect
        && vr.is_finite()
        && vr.w > 0.0
        && vr.h > 0.0
    {
        let bounds = project_landmark_bounds(landmark, camera, vr);
        ak.set_bounds(bounds);
    }
    ak
}

fn project_landmark_bounds(
    landmark: &SplatClusterLandmark,
    camera: &SplatCamera,
    vr: LayoutRect,
) -> Rect {
    let x_min = vr.x as f64;
    let y_min = vr.y as f64;
    let w = (vr.w as f64).max(1.0);
    let h = (vr.h as f64).max(1.0);

    let eye = Vec3::new(camera.eye[0], camera.eye[1], camera.eye[2]);
    let target = Vec3::new(camera.target[0], camera.target[1], camera.target[2]);
    let up_ref = Vec3::new(camera.up[0], camera.up[1], camera.up[2]);
    let center = Vec3::new(landmark.centroid[0], landmark.centroid[1], landmark.centroid[2]);

    let (cx, cy, half_px) = if let (Ok(fwd), true) = (
        (target - eye).try_normalize(),
        camera.fov_y_rad.is_finite() && camera.fov_y_rad > 0.0 && camera.fov_y_rad < core::f64::consts::PI,
    ) && let Ok(right) = fwd.cross(up_ref).try_normalize()
        && let Ok(up) = right.cross(fwd).try_normalize()
    {
        let rel = center - eye;
        let tx = rel.dot(right);
        let ty = rel.dot(up);
        let zd = rel.dot(fwd);
        let half_h = (0.5 * camera.fov_y_rad).tan().max(1.0e-4);
        let half_w = half_h * (w / h);
        let spread = landmark
            .spread_1sigma
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(0.05f64, |acc, v| acc.max(v.abs()));
        if zd >= camera.z_near.max(1.0e-4) && zd.is_finite() {
            let (ndc_x, ndc_y, rad) = if camera.orthographic {
                let ortho_h = (target - eye).length().max(1.0) * half_h;
                let ortho_w = ortho_h * (w / h);
                (
                    tx / ortho_w,
                    ty / ortho_h,
                    (spread / ortho_h) * 0.5 * h,
                )
            } else {
                (
                    tx / (zd * half_w),
                    ty / (zd * half_h),
                    (spread / (zd * half_h)) * 0.5 * h,
                )
            };
            let px = x_min + (ndc_x + 1.0) * 0.5 * w;
            let py = y_min + (1.0 - ndc_y) * 0.5 * h;
            (px, py, rad.clamp(12.0, 0.5 * w.min(h)))
        } else {
            (x_min + 0.5 * w, y_min + 0.5 * h, 16.0)
        }
    } else {
        (x_min + 0.5 * w, y_min + 0.5 * h, 16.0)
    };

    let bx0 = (cx - half_px).clamp(x_min, x_min + w - 1.0);
    let by0 = (cy - half_px).clamp(y_min, y_min + h - 1.0);
    let bx1 = (cx + half_px).clamp(bx0 + 1.0, x_min + w);
    let by1 = (cy + half_px).clamp(by0 + 1.0, y_min + h);
    Rect {
        x0: bx0,
        y0: by0,
        x1: bx1,
        y1: by1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::TaffyLayoutEngine;
    use crate::scene::{UiNodeKind, VectorDrawCmd};

    #[test]
    fn vector_canvas_exposes_canvas_role_and_focus_action() {
        let mut tree = UiTree::new([14, 19, 30, 255]);
        let cid = tree.add_node(
            tree.root,
            "plot_canvas",
            UiNodeKind::VectorCanvas {
                commands: vec![VectorDrawCmd::Line {
                    x0: 0.0,
                    y0: 0.0,
                    x1: 10.0,
                    y1: 10.0,
                    color: [255, 255, 255, 255],
                    width: 1.0,
                }],
            },
        );
        let mut engine = TaffyLayoutEngine::new();
        let layout = engine.compute(&tree, 640.0, 480.0);
        let update = build_accesskit_tree_update(&tree, &layout);
        let (_, node) = update
            .nodes
            .iter()
            .find(|(id, _)| *id == node_id_to_accesskit(cid))
            .expect("VectorCanvas accesskit node");
        assert_eq!(node.role(), Role::Canvas);
        assert!(node.supports_action(Action::Focus));
    }
}
