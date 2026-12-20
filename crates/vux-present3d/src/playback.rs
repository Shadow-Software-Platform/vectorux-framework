//! 4-Layer Pure-Vector 3D Presentation Renderer & X-Ray Dissection (`VUX-SPEC-11` §4.3, `0 B` Z-Buffer).
//!
//! Layers:
//! 1. **Spatial UI**: 3D world axes, constellation grid, directed/branch/drill-down connectors,
//!    and 6-DOF `CatmullRom` camera-rail preview curves.
//! 2. **Diegetic UI**: 3D node frames, multi-plane `PresentronLayer` depth stacks, Beer-Lambert
//!    diffumination attenuation, and focus corner brackets (full `RenderMode::Wireframe` X-ray).
//! 3. **Live Embedded 3D**: Projects active node `Analytical3DScene` via `vux_semantic::dataviz`.
//! 4. **Meta UI**: Focus-invariant affine parallax (`0.0` under `Still`, `<= 0.3` under `Reduce`),
//!    pure-vector focus vignette, and transition progress reticle.

use vux_math::{MotionProfile, OklchColor, Vec3};
use vux_runtime::scene::VectorDrawCmd;
use vux_semantic::dataviz::{CameraBasis, oklch_to_rgba, project_scene_to_vector_canvas};
use vux_semantic::error::{SemDiagCode, SemError, norm_zero_f32, require_finite_f32};
use vux_semantic::navigation::{EdgeKind, SpatialNodeId};

use crate::choreography::PresentationChoreographer;
use crate::graph::{NodePayload, PresentationDeckGraph, PresentationNode};

fn oklch_rgba(c: OklchColor, alpha_mul: f64) -> [u8; 4] {
    let mut s = oklch_to_rgba(c);
    s[3] = ((s[3] as f64) * alpha_mul.clamp(0.08, 1.0)).round() as u8;
    s
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if max_chars <= 3 || s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(3)).collect();
    out.push_str("...");
    out
}

fn edge_color(kind: EdgeKind) -> [u8; 4] {
    match kind {
        EdgeKind::Next => [82, 210, 255, 225],
        EdgeKind::Prev => [162, 184, 214, 190],
        EdgeKind::AxisStep => [124, 232, 196, 220],
        EdgeKind::Branch => [255, 194, 88, 235],
        EdgeKind::Hyperlink => [198, 146, 255, 225],
        EdgeKind::DrillDown => [108, 236, 152, 235],
        EdgeKind::Overview => [216, 226, 245, 200],
    }
}

/// Viewport & interaction parameters for [`render_presentation_stage`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageRenderParams {
    pub zoom: f64,
    pub pointer_u: f64,
    pub pointer_v: f64,
    pub width: f32,
    pub height: f32,
    pub wireframe: bool,
}

/// Renders the complete 4-layer pure-vector 3D presentation stage (`0 B` Z-buffer).
pub fn render_presentation_stage(
    graph: &PresentationDeckGraph,
    choreographer: &PresentationChoreographer,
    active_id: &SpatialNodeId,
    params: StageRenderParams,
) -> Result<Vec<VectorDrawCmd>, SemError> {
    let StageRenderParams {
        zoom,
        pointer_u,
        pointer_v,
        width: w,
        height: h,
        wireframe,
    } = params;
    let wf = require_finite_f32(w, "render_presentation_stage::w")? as f64;
    let hf = require_finite_f32(h, "render_presentation_stage::h")? as f64;
    if wf <= 1.0 || hf <= 1.0 {
        return Err(SemError::InvalidDimension {
            code: SemDiagCode::InvalidDimension,
            detail: format!("Presentation stage dimensions must be > 1, got {wf}x{hf}"),
        });
    }

    let cam = choreographer.active_camera3d(zoom)?;
    let basis = CameraBasis::from_camera(&cam, wf, hf)?;
    let mut cmds = Vec::with_capacity(256);

    // Background framing border (pure vector).
    cmds.push(VectorDrawCmd::Rect {
        x: 1.0,
        y: 1.0,
        w: (wf - 2.0) as f32,
        h: (hf - 2.0) as f32,
        radius: 10.0,
        fill: if wireframe {
            None
        } else {
            Some([11, 15, 25, 255])
        },
        stroke: Some([56, 72, 102, 255]),
        stroke_width: 1.5,
    });

    // =========================================================================
    // LAYER 1: SPATIAL UI (Constellation Grid, 3D Axes, Edges, Camera Rail)
    // =========================================================================
    for i in -3i32..=3 {
        let g = (i as f64) * 2.2;
        let a = Vec3::new(g, -2.0, -4.4);
        let b = Vec3::new(g, -2.0, 5.5);
        if let Some(([x0, y0], [x1, y1])) = basis.project_line_clipped(a, b) {
            cmds.push(VectorDrawCmd::Line {
                x0,
                y0,
                x1,
                y1,
                color: [38, 48, 70, if wireframe { 160 } else { 95 }],
                width: 1.0,
            });
        }
        let c = Vec3::new(-6.6, -2.0, (i as f64) * 1.8);
        let d = Vec3::new(6.6, -2.0, (i as f64) * 1.8);
        if let Some(([x0, y0], [x1, y1])) = basis.project_line_clipped(c, d) {
            cmds.push(VectorDrawCmd::Line {
                x0,
                y0,
                x1,
                y1,
                color: [38, 48, 70, if wireframe { 160 } else { 95 }],
                width: 1.0,
            });
        }
    }

    // 3D world origin triad.
    let origin = Vec3::new(-6.0, -1.6, -2.5);
    for (dir, col, lbl) in [
        (Vec3::new(1.5, 0.0, 0.0), [240, 108, 108, 220], "+X"),
        (Vec3::new(0.0, 1.5, 0.0), [110, 232, 158, 220], "+Y"),
        (Vec3::new(0.0, 0.0, 1.5), [108, 180, 255, 220], "+Z"),
    ] {
        if let Some(([x0, y0], [x1, y1])) = basis.project_line_clipped(origin, origin + dir) {
            cmds.push(VectorDrawCmd::Line {
                x0,
                y0,
                x1,
                y1,
                color: col,
                width: 1.8,
            });
            cmds.push(VectorDrawCmd::Text {
                x: x1 + 4.0,
                y: y1 - 6.0,
                text: String::from(lbl),
                font_size: 10.0,
                color: col,
                align_center: false,
            });
        }
    }

    // Directed / branching / drill-down 3D graph edges (near-plane clipped CubicBezier / segments).
    for edge in &graph.edges {
        let Some(from_n) = graph.node(&edge.from) else {
            continue;
        };
        let Some(to_n) = graph.node(&edge.to) else {
            continue;
        };
        let p0_w = from_n.coord.world_pos;
        let p3_w = to_n.coord.world_pos;
        let lift = match edge.kind {
            EdgeKind::Branch => Vec3::new(0.0, 0.9, 0.0),
            EdgeKind::DrillDown => Vec3::new(0.0, -0.45, 0.65),
            EdgeKind::Hyperlink => Vec3::new(0.0, 1.2, 0.0),
            _ => Vec3::new(0.0, 0.35, 0.0),
        };
        let p1_w = p0_w.lerp(p3_w, 0.33) + lift;
        let p2_w = p0_w.lerp(p3_w, 0.67) + lift;
        let mut col = edge_color(edge.kind);
        if &edge.from != active_id && &edge.to != active_id {
            col[3] = (col[3] / 2).max(75);
        }
        let width = if &edge.from == active_id { 2.2 } else { 1.3 };
        if let (Some(a), Some(b), Some(c), Some(d)) = (
            basis.project(p0_w),
            basis.project(p1_w),
            basis.project(p2_w),
            basis.project(p3_w),
        ) {
            cmds.push(VectorDrawCmd::CubicBezier {
                p0: [a.0, a.1],
                p1: [b.0, b.1],
                p2: [c.0, c.1],
                p3: [d.0, d.1],
                color: col,
                width,
            });
        } else {
            // Subdivide & near-plane clip smoothly when an endpoint passes behind z_near.
            let mut prev = p0_w;
            for step in 1..=8 {
                let t = (step as f64) / 8.0;
                let omt = 1.0 - t;
                let cur = p0_w * (omt * omt * omt)
                    + p1_w * (3.0 * omt * omt * t)
                    + p2_w * (3.0 * omt * t * t)
                    + p3_w * (t * t * t);
                if let Some(([x0, y0], [x1, y1])) = basis.project_line_clipped(prev, cur) {
                    cmds.push(VectorDrawCmd::Line {
                        x0,
                        y0,
                        x1,
                        y1,
                        color: col,
                        width,
                    });
                }
                prev = cur;
            }
        }
    }

    // Active 6-DOF Catmull-Rom camera rail preview (near-plane clipped segments).
    if choreographer.active_rail_samples.len() >= 2 {
        for pair in choreographer.active_rail_samples.windows(2) {
            if let Some(([x0, y0], [x1, y1])) =
                basis.project_line_clipped(pair[0].target, pair[1].target)
            {
                cmds.push(VectorDrawCmd::Line {
                    x0,
                    y0,
                    x1,
                    y1,
                    color: [255, 224, 128, 200],
                    width: 1.5,
                });
            }
        }
    }

    // =========================================================================
    // LAYER 2: DIEGETIC UI (Back-to-Front Painter Order, 0 B Z-Buffer)
    // =========================================================================
    let active_focus_z = graph
        .node(active_id)
        .map(|n| n.coord.world_pos.z)
        .unwrap_or(0.0);

    let mut depth_sorted: Vec<(f64, usize)> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (basis.depth_of(n.coord.world_pos), i))
        .collect();
    depth_sorted.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut active_embedded_bounds: Option<(f32, f32, f32, f32)> = None;

    for (_, idx) in depth_sorted {
        let node = &graph.nodes[idx];
        let is_active = &node.id == active_id && !choreographer.overview_mode;
        let dz = (node.coord.world_pos.z - active_focus_z).abs() * 14.0;
        let diff_sample = choreographer.sample_focus_layer(dz).ok();
        let alpha_air = if is_active || choreographer.overview_mode {
            1.0
        } else {
            diff_sample.map(|s| s.alpha_air.max(0.32)).unwrap_or(0.75)
        };

        let bounds = emit_diegetic_node(
            &basis,
            node,
            choreographer,
            is_active,
            alpha_air,
            pointer_u,
            pointer_v,
            wireframe,
            &mut cmds,
        );
        if is_active {
            active_embedded_bounds = bounds;
        }
    }

    // =========================================================================
    // LAYER 3: LIVE EMBEDDED 3D ANALYTICAL SCENE (Anchored inside active 3D slide!)
    // =========================================================================
    if !choreographer.overview_mode
        && let Some(active_node) = graph.node(active_id)
        && let NodePayload::EmbeddedScene { scene, .. } = &active_node.payload
    {
        // Anchor directly inside the projected 3D slide bounds (clamped cleanly within stage).
        let (ox, oy, sub_w, sub_h) = if let Some((bx0, by0, bx1, by1)) = active_embedded_bounds {
            let pad_x = ((bx1 - bx0) * 0.06).clamp(8.0, 20.0);
            let header_reserve = ((by1 - by0) * 0.25).clamp(50.0, 64.0);
            let pad_bot = ((by1 - by0) * 0.055).clamp(8.0, 16.0);
            let ix0 = (bx0 + pad_x).clamp(16.0, (wf as f32 - 140.0).max(16.0));
            let iy0 = (by0 + header_reserve).clamp(24.0, (hf as f32 - 120.0).max(24.0));
            let iw = (bx1 - bx0 - 2.0 * pad_x).clamp(120.0, (wf as f32 - ix0 - 16.0).max(120.0));
            let ih = (by1 - by0 - header_reserve - pad_bot)
                .clamp(100.0, (hf as f32 - iy0 - 24.0).max(100.0));
            (ix0, iy0, iw, ih)
        } else {
            let sw = (wf * 0.48).clamp(180.0, 520.0) as f32;
            let sh = (hf * 0.52).clamp(150.0, 360.0) as f32;
            (
                (wf as f32) * 0.5 - sw * 0.5,
                (hf as f32) * 0.5 - sh * 0.5,
                sw,
                sh,
            )
        };

        cmds.push(VectorDrawCmd::Rect {
            x: ox,
            y: oy,
            w: sub_w,
            h: sub_h,
            radius: 6.0,
            fill: if wireframe {
                None
            } else {
                Some([10, 15, 26, 232])
            },
            stroke: Some([110, 206, 255, 235]),
            stroke_width: 1.5,
        });

        if let Ok(sub_cmds) = project_scene_to_vector_canvas(scene, sub_w, sub_h, wireframe) {
            for cmd in sub_cmds {
                cmds.push(offset_draw_cmd(cmd, ox, oy));
            }
        }
    }

    // =========================================================================
    // LAYER 4: META UI (Focus Reticle, Parallax Indicator, Transition Progress)
    // =========================================================================
    let meta_parallax = choreographer
        .sample_parallax_offset(18.0, pointer_u, pointer_v)
        .map(|s| (s.dx as f32, s.dy as f32))
        .unwrap_or((0.0, 0.0));
    // Strictly enforce 0.0 shift when MotionProfile::Still.
    let (px_shift, py_shift) = if choreographer.effective_profile() == MotionProfile::Still {
        (0.0, 0.0)
    } else {
        (
            meta_parallax.0.clamp(-14.0, 14.0),
            meta_parallax.1.clamp(-10.0, 10.0),
        )
    };

    // Subtle pure-vector corner reticle brackets.
    let m = 14.0_f32;
    let bl = 18.0_f32;
    let wf32 = wf as f32;
    let hf32 = hf as f32;
    let ret_col = [92, 168, 255, if wireframe { 230 } else { 145 }];
    for (cx, cy, sx, sy) in [
        (m + px_shift, m + py_shift, 1.0_f32, 1.0_f32),
        (wf32 - m + px_shift, m + py_shift, -1.0, 1.0),
        (m + px_shift, hf32 - m + py_shift, 1.0, -1.0),
        (wf32 - m + px_shift, hf32 - m + py_shift, -1.0, -1.0),
    ] {
        cmds.push(VectorDrawCmd::Line {
            x0: cx,
            y0: cy,
            x1: cx + sx * bl,
            y1: cy,
            color: ret_col,
            width: 1.6,
        });
        cmds.push(VectorDrawCmd::Line {
            x0: cx,
            y0: cy,
            x1: cx,
            y1: cy + sy * bl,
            color: ret_col,
            width: 1.6,
        });
    }

    // Transition progress bar at bottom of stage.
    let prog = choreographer
        .clock
        .active_timeline
        .as_ref()
        .and_then(|tl| tl.progress_normalized(choreographer.effective_profile()).ok())
        .unwrap_or(1.0) as f32;
    cmds.push(VectorDrawCmd::Rect {
        x: 24.0,
        y: hf32 - 14.0,
        w: (wf32 - 48.0).max(10.0),
        h: 4.0,
        radius: 2.0,
        fill: if wireframe {
            None
        } else {
            Some([34, 44, 66, 200])
        },
        stroke: Some([64, 84, 120, 200]),
        stroke_width: 0.8,
    });
    cmds.push(VectorDrawCmd::Rect {
        x: 24.0,
        y: hf32 - 14.0,
        w: ((wf32 - 48.0).max(10.0) * prog.clamp(0.0, 1.0)).max(4.0),
        h: 4.0,
        radius: 2.0,
        fill: if wireframe {
            None
        } else {
            Some([98, 204, 255, 240])
        },
        stroke: Some([140, 224, 255, 255]),
        stroke_width: 0.8,
    });

    Ok(cmds)
}

#[allow(clippy::too_many_arguments)]
fn emit_diegetic_node(
    basis: &CameraBasis,
    node: &PresentationNode,
    choreographer: &PresentationChoreographer,
    is_active: bool,
    alpha_air: f64,
    pointer_u: f64,
    pointer_v: f64,
    wireframe: bool,
    cmds: &mut Vec<VectorDrawCmd>,
) -> Option<(f32, f32, f32, f32)> {
    let base_col = match &node.payload {
        NodePayload::Narrative { accent, .. } => oklch_rgba(*accent, alpha_air),
        NodePayload::EmbeddedScene { .. } => [108, 212, 255, (235.0 * alpha_air) as u8],
        NodePayload::EmbeddedWidget { .. } => [255, 196, 94, (235.0 * alpha_air) as u8],
    };

    // Multi-plane PresentronLayer depth stack (rendered back-to-front per layer z).
    let mut layers = node.layers.clone();
    layers.sort_by(|a, b| a.z.total_cmp(&b.z));
    let primary_li = layers
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.z.abs().total_cmp(&b.z.abs()))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let mut primary_bounds: Option<(f32, f32, f32, f32)> = None;

    for (li, layer) in layers.iter().enumerate() {
        let parallax = choreographer
            .sample_parallax_offset(layer.z * 20.0, pointer_u, pointer_v)
            .map(|s| {
                if choreographer.effective_profile() == MotionProfile::Still {
                    (0.0_f32, 0.0_f32)
                } else {
                    ((s.dx as f32).clamp(-10.0, 10.0), (s.dy as f32).clamp(-8.0, 8.0))
                }
            })
            .unwrap_or((0.0, 0.0));

        let layer_world = node.coord.world_pos + Vec3::new(0.0, 0.0, layer.z * 0.42);
        let half_w = 1.65 - (li as f64) * 0.07;
        let half_h = 1.06 - (li as f64) * 0.05;
        let corners = [
            layer_world + Vec3::new(-half_w, half_h, 0.0),  // top-left
            layer_world + Vec3::new(half_w, half_h, 0.0),   // top-right
            layer_world + Vec3::new(half_w, -half_h, 0.0),  // bottom-right
            layer_world + Vec3::new(-half_w, -half_h, 0.0), // bottom-left
        ];

        let mut pts = basis.project_polygon_clipped(&corners);
        for p in &mut pts {
            p[0] = norm_zero_f32(p[0] + parallax.0);
            p[1] = norm_zero_f32(p[1] + parallax.1);
        }

        if pts.len() >= 3 {
            let mut lcol = base_col;
            let is_primary = li == primary_li;
            if !is_primary {
                lcol[3] = (lcol[3] / 2).max(55);
            }

            let fill = if wireframe {
                None
            } else if is_primary {
                let bg_alpha = if is_active {
                    236
                } else {
                    (195.0 * alpha_air).round().clamp(85.0, 210.0) as u8
                };
                Some([17, 24, 40, bg_alpha])
            } else if li == 0 {
                // Soft luminous rear atmosphere card
                let glow_a = if is_active { 38 } else { 20 };
                Some([base_col[0], base_col[1], base_col[2], glow_a])
            } else {
                None
            };

            cmds.push(VectorDrawCmd::Polygon {
                points: pts.clone(),
                fill,
                stroke: Some(lcol),
                stroke_width: if is_active && is_primary {
                    2.4
                } else if is_active {
                    1.4
                } else {
                    1.15
                },
            });

            if wireframe && pts.len() >= 4 {
                // X-Ray structural cross-bracing inside each layer plane.
                cmds.push(VectorDrawCmd::Line {
                    x0: pts[0][0],
                    y0: pts[0][1],
                    x1: pts[2][0],
                    y1: pts[2][1],
                    color: lcol,
                    width: 0.9,
                });
                cmds.push(VectorDrawCmd::Line {
                    x0: pts[1][0],
                    y0: pts[1][1],
                    x1: pts[3][0],
                    y1: pts[3][1],
                    color: lcol,
                    width: 0.9,
                });
            }

            if is_primary {
                let mut x0 = f32::INFINITY;
                let mut y0 = f32::INFINITY;
                let mut x1 = f32::NEG_INFINITY;
                let mut y1 = f32::NEG_INFINITY;
                for p in &pts {
                    x0 = x0.min(p[0]);
                    y0 = y0.min(p[1]);
                    x1 = x1.max(p[0]);
                    y1 = y1.max(p[1]);
                }
                primary_bounds = Some((x0, y0, x1, y1));

                // Top luminous accent bar strip on primary slide face (Solid mode)
                if !wireframe && pts.len() == 4 {
                    let t_bar = 0.045_f32;
                    let bl = [
                        pts[0][0] + (pts[3][0] - pts[0][0]) * t_bar,
                        pts[0][1] + (pts[3][1] - pts[0][1]) * t_bar,
                    ];
                    let br = [
                        pts[1][0] + (pts[2][0] - pts[1][0]) * t_bar,
                        pts[1][1] + (pts[2][1] - pts[1][1]) * t_bar,
                    ];
                    cmds.push(VectorDrawCmd::Polygon {
                        points: vec![pts[0], pts[1], br, bl],
                        fill: Some([base_col[0], base_col[1], base_col[2], if is_active { 235 } else { 150 }]),
                        stroke: None,
                        stroke_width: 0.0,
                    });
                }

                // Render diegetic typography directly onto the 3D slide face!
                let pw = x1 - x0;
                let ph = y1 - y0;
                // Use the narrower horizontal interior span for perspective-foreshortened side cards
                // so text stays strictly inside the card's visible bounds.
                let safe_left = if pts.len() == 4 {
                    pts[0][0].max(pts[3][0]).max(x0)
                } else {
                    x0
                };
                let safe_right = if pts.len() == 4 {
                    pts[1][0].min(pts[2][0]).min(x1).min(basis.width() as f32 - 8.0)
                } else {
                    x1.min(basis.width() as f32 - 8.0)
                };
                let safe_w = (safe_right - safe_left).max(0.0);
                if pw >= 60.0 && ph >= 36.0 && safe_w >= 48.0 {
                    let pad_x = (safe_w * 0.075).clamp(8.0, 22.0);
                    let usable_w = (safe_w - 2.0 * pad_x).max(24.0);
                    let title_size = (pw * 0.042).clamp(10.0, 19.0);
                    let text_alpha = if is_active {
                        255
                    } else {
                        (230.0 * alpha_air).round().clamp(110.0, 235.0) as u8
                    };
                    let max_title_chars = (usable_w / (title_size * 0.62))
                        .floor()
                        .max(6.0) as usize;

                    if safe_w >= 145.0 && ph >= 100.0 {
                        // Cluster eyebrow tag + slide title
                        let eyebrow_y = y0 + (ph * 0.075).clamp(8.0, 18.0);
                        let eyebrow_size = (title_size * 0.56).clamp(8.5, 11.0);
                        let max_eyebrow_chars = (usable_w / (eyebrow_size * 0.64))
                            .floor()
                            .max(8.0) as usize;
                        cmds.push(VectorDrawCmd::Text {
                            x: safe_left + pad_x,
                            y: eyebrow_y,
                            text: truncate_chars(
                                &format!(
                                    "{}  [{},{},{}]",
                                    node.cluster.to_uppercase(),
                                    node.coord.lattice[0],
                                    node.coord.lattice[1],
                                    node.coord.lattice[2]
                                ),
                                max_eyebrow_chars,
                            ),
                            font_size: eyebrow_size,
                            color: [base_col[0], base_col[1], base_col[2], text_alpha],
                            align_center: false,
                        });
                        let title_y = eyebrow_y + (title_size * 0.92).clamp(13.0, 19.0);
                        cmds.push(VectorDrawCmd::Text {
                            x: safe_left + pad_x,
                            y: title_y,
                            text: truncate_chars(&node.title, max_title_chars),
                            font_size: title_size,
                            color: [242, 247, 255, text_alpha],
                            align_center: false,
                        });

                        let body_size = (pw * 0.027).clamp(9.5, 13.5);
                        let max_body_chars = (usable_w / (body_size * 0.60))
                            .floor()
                            .max(10.0) as usize;
                        let body_start_y = title_y + title_size * 1.65;

                        match &node.payload {
                            NodePayload::Narrative {
                                headline, bullets, ..
                            } => {
                                cmds.push(VectorDrawCmd::Text {
                                    x: safe_left + pad_x,
                                    y: body_start_y,
                                    text: truncate_chars(headline, max_body_chars),
                                    font_size: (body_size * 1.06).clamp(10.0, 14.5),
                                    color: [176, 214, 255, text_alpha],
                                    align_center: false,
                                });
                                let line_step = (body_size * 1.72).clamp(16.0, 27.0);
                                for (bi, bullet) in bullets.iter().take(3).enumerate() {
                                    let by = body_start_y + (bi as f32 + 1.35) * line_step;
                                    if by + body_size < y1 - 8.0 {
                                        cmds.push(VectorDrawCmd::Text {
                                            x: safe_left + pad_x + 4.0,
                                            y: by,
                                            text: truncate_chars(
                                                &format!("• {bullet}"),
                                                max_body_chars.saturating_sub(1),
                                            ),
                                            font_size: body_size,
                                            color: [216, 228, 248, text_alpha],
                                            align_center: false,
                                        });
                                    }
                                }
                            }
                            NodePayload::EmbeddedWidget {
                                headline, summary, ..
                            } => {
                                cmds.push(VectorDrawCmd::Text {
                                    x: safe_left + pad_x,
                                    y: body_start_y,
                                    text: truncate_chars(headline, max_body_chars),
                                    font_size: (body_size * 1.06).clamp(10.0, 14.5),
                                    color: [255, 212, 128, text_alpha],
                                    align_center: false,
                                });
                                if body_start_y + 28.0 < y1 - 10.0 {
                                    cmds.push(VectorDrawCmd::Text {
                                        x: safe_left + pad_x,
                                        y: body_start_y + 24.0,
                                        text: truncate_chars(summary, max_body_chars),
                                        font_size: body_size,
                                        color: [216, 228, 248, text_alpha],
                                        align_center: false,
                                    });
                                }
                            }
                            NodePayload::EmbeddedScene {
                                scene_kind,
                                param_name,
                                param_value,
                                ..
                            } => {
                                // Compact badge text when not active (active embeds live 3D inside bounds)
                                if !is_active {
                                    cmds.push(VectorDrawCmd::Text {
                                        x: safe_left + pad_x,
                                        y: body_start_y,
                                        text: truncate_chars(
                                            &format!(
                                                "{} ({param_name}: {param_value:.2})",
                                                scene_kind.label()
                                            ),
                                            max_body_chars,
                                        ),
                                        font_size: body_size,
                                        color: [148, 220, 255, text_alpha],
                                        align_center: false,
                                    });
                                }
                            }
                        }
                    } else {
                        // Compact overview/distant card title centered inside card (unobstructed!)
                        let cx = (safe_left + safe_right) * 0.5;
                        let cy = (y0 + y1) * 0.5 - title_size * 0.55;
                        cmds.push(VectorDrawCmd::Text {
                            x: cx,
                            y: cy,
                            text: truncate_chars(&node.title, max_title_chars.min(18)),
                            font_size: title_size.clamp(9.0, 12.0),
                            color: [236, 244, 255, text_alpha],
                            align_center: true,
                        });
                    }
                }
            }
        }
    }

    // Subtle diegetic node status beacon positioned cleanly in top-right corner of card
    // (never overlapping centered overview titles or narrative body copy).
    if !is_active || choreographer.overview_mode {
        if let Some((bx0, by0, bx1, by1)) = primary_bounds {
            if (bx1 - bx0) >= 60.0 && (by1 - by0) >= 36.0 {
                let r_px = ((bx1 - bx0) * 0.022).clamp(3.0, 4.5);
                cmds.push(VectorDrawCmd::Circle {
                    cx: bx1 - r_px * 2.4,
                    cy: by0 + (by1 - by0) * 0.14 + r_px,
                    r: r_px,
                    fill: if wireframe {
                        None
                    } else {
                        Some([base_col[0], base_col[1], base_col[2], 180])
                    },
                    stroke: Some(base_col),
                    stroke_width: 1.1,
                });
            }
        } else if let Some((cx, cy, zd)) = basis.project(node.coord.world_pos) {
            let r_px = ((0.14 / (zd * basis.half_h()).max(1.0e-6)) * 0.5 * basis.height())
                .clamp(3.0, 10.0) as f32;
            cmds.push(VectorDrawCmd::Circle {
                cx,
                cy,
                r: r_px,
                fill: if wireframe {
                    None
                } else {
                    Some([base_col[0], base_col[1], base_col[2], 96])
                },
                stroke: Some(base_col),
                stroke_width: 1.2,
            });
        }
    }

    primary_bounds
}

/// 3D-to-2D stage node picking using `vux_semantic::dataviz::CameraBasis::pick_nearest_screen`.
pub fn pick_stage_node(
    graph: &PresentationDeckGraph,
    choreographer: &PresentationChoreographer,
    zoom: f64,
    w: f32,
    h: f32,
    rel_x: f64,
    rel_y: f64,
) -> Option<SpatialNodeId> {
    let wf = (w.max(1.0)) as f64;
    let hf = (h.max(1.0)) as f64;
    let cam = choreographer.active_camera3d(zoom).ok()?;
    let basis = CameraBasis::from_camera(&cam, wf, hf).ok()?;
    let px = rel_x * wf;
    let py = rel_y * hf;
    let candidates: Vec<(SpatialNodeId, Vec3, f64)> = graph
        .nodes
        .iter()
        .map(|n| {
            let depth = basis.depth_of(n.coord.world_pos).max(1.0);
            let hit_r = ((1.5 / (depth * basis.half_h()).max(1e-4)) * 0.5 * hf).clamp(26.0, 140.0);
            (n.id.clone(), n.coord.world_pos, hit_r)
        })
        .collect();
    basis.pick_nearest_screen(px, py, &candidates)
}

/// Picks the closest node in the 2D HUD minimap canvas from normalized `(rel_x, rel_y)`.
pub fn pick_minimap_node(
    graph: &PresentationDeckGraph,
    w: f32,
    h: f32,
    rel_x: f64,
    rel_y: f64,
) -> Option<SpatialNodeId> {
    if graph.nodes.is_empty() {
        return None;
    }
    let wf = w.max(80.0) as f64;
    let hf = h.max(60.0) as f64;
    let px = rel_x * wf;
    let py = rel_y * hf;

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for n in &graph.nodes {
        let sx = n.coord.world_pos.x + 0.35 * n.coord.world_pos.z;
        let sy = n.coord.world_pos.y + 0.25 * n.coord.world_pos.z;
        min_x = min_x.min(sx);
        max_x = max_x.max(sx);
        min_y = min_y.min(sy);
        max_y = max_y.max(sy);
    }
    let dx = (max_x - min_x).max(1.0);
    let dy = (max_y - min_y).max(1.0);
    let pad = 14.0;

    let mut best: Option<(f64, SpatialNodeId)> = None;
    for n in &graph.nodes {
        let sx = n.coord.world_pos.x + 0.35 * n.coord.world_pos.z;
        let sy = n.coord.world_pos.y + 0.25 * n.coord.world_pos.z;
        let nx = pad + ((sx - min_x) / dx) * (wf - 2.0 * pad).max(1.0);
        let ny = hf - pad - ((sy - min_y) / dy) * (hf - 2.0 * pad).max(1.0);
        let d2 = (nx - px) * (nx - px) + (ny - py) * (ny - py);
        if d2 <= 22.0 * 22.0 && best.as_ref().is_none_or(|(bd, _)| d2 < *bd) {
            best = Some((d2, n.id.clone()));
        }
    }
    best.map(|(_, id)| id)
}

fn offset_draw_cmd(cmd: VectorDrawCmd, dx: f32, dy: f32) -> VectorDrawCmd {
    match cmd {
        VectorDrawCmd::Line {
            x0,
            y0,
            x1,
            y1,
            color,
            width,
        } => VectorDrawCmd::Line {
            x0: norm_zero_f32(x0 + dx),
            y0: norm_zero_f32(y0 + dy),
            x1: norm_zero_f32(x1 + dx),
            y1: norm_zero_f32(y1 + dy),
            color,
            width,
        },
        VectorDrawCmd::Rect {
            x,
            y,
            w,
            h,
            radius,
            fill,
            stroke,
            stroke_width,
        } => VectorDrawCmd::Rect {
            x: norm_zero_f32(x + dx),
            y: norm_zero_f32(y + dy),
            w,
            h,
            radius,
            fill,
            stroke,
            stroke_width,
        },
        VectorDrawCmd::Circle {
            cx,
            cy,
            r,
            fill,
            stroke,
            stroke_width,
        } => VectorDrawCmd::Circle {
            cx: norm_zero_f32(cx + dx),
            cy: norm_zero_f32(cy + dy),
            r,
            fill,
            stroke,
            stroke_width,
        },
        VectorDrawCmd::Polyline {
            points,
            color,
            width,
            closed,
        } => VectorDrawCmd::Polyline {
            points: points
                .into_iter()
                .map(|[x, y]| [norm_zero_f32(x + dx), norm_zero_f32(y + dy)])
                .collect(),
            color,
            width,
            closed,
        },
        VectorDrawCmd::CubicBezier {
            p0,
            p1,
            p2,
            p3,
            color,
            width,
        } => VectorDrawCmd::CubicBezier {
            p0: [norm_zero_f32(p0[0] + dx), norm_zero_f32(p0[1] + dy)],
            p1: [norm_zero_f32(p1[0] + dx), norm_zero_f32(p1[1] + dy)],
            p2: [norm_zero_f32(p2[0] + dx), norm_zero_f32(p2[1] + dy)],
            p3: [norm_zero_f32(p3[0] + dx), norm_zero_f32(p3[1] + dy)],
            color,
            width,
        },
        VectorDrawCmd::Polygon {
            points,
            fill,
            stroke,
            stroke_width,
        } => VectorDrawCmd::Polygon {
            points: points
                .into_iter()
                .map(|[x, y]| [norm_zero_f32(x + dx), norm_zero_f32(y + dy)])
                .collect(),
            fill,
            stroke,
            stroke_width,
        },
        VectorDrawCmd::Text {
            x,
            y,
            text,
            font_size,
            color,
            align_center,
        } => VectorDrawCmd::Text {
            x: norm_zero_f32(x + dx),
            y: norm_zero_f32(y + dy),
            text,
            font_size,
            color,
            align_center,
        },
    }
}

/// Renders a crisp 2D projection of the 3D presentation constellation for the HUD minimap.
pub fn render_minimap_commands(
    graph: &PresentationDeckGraph,
    active_id: &SpatialNodeId,
    w: f32,
    h: f32,
    wireframe: bool,
) -> Vec<VectorDrawCmd> {
    let wf = w.max(80.0);
    let hf = h.max(60.0);
    let mut cmds = Vec::new();
    cmds.push(VectorDrawCmd::Rect {
        x: 1.0,
        y: 1.0,
        w: wf - 2.0,
        h: hf - 2.0,
        radius: 6.0,
        fill: if wireframe {
            None
        } else {
            Some([16, 22, 34, 240])
        },
        stroke: Some([62, 78, 108, 255]),
        stroke_width: 1.2,
    });

    if graph.nodes.is_empty() {
        return cmds;
    }

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for n in &graph.nodes {
        let sx = n.coord.world_pos.x + 0.35 * n.coord.world_pos.z;
        let sy = n.coord.world_pos.y + 0.25 * n.coord.world_pos.z;
        min_x = min_x.min(sx);
        max_x = max_x.max(sx);
        min_y = min_y.min(sy);
        max_y = max_y.max(sy);
    }
    let dx = (max_x - min_x).max(1.0);
    let dy = (max_y - min_y).max(1.0);
    let pad = 14.0;
    let project_mini = |wp: Vec3| -> [f32; 2] {
        let sx = wp.x + 0.35 * wp.z;
        let sy = wp.y + 0.25 * wp.z;
        let x = pad + ((sx - min_x) / dx) * ((wf as f64) - 2.0 * pad).max(1.0);
        let y = (hf as f64) - pad - ((sy - min_y) / dy) * ((hf as f64) - 2.0 * pad).max(1.0);
        [norm_zero_f32(x as f32), norm_zero_f32(y as f32)]
    };

    for e in &graph.edges {
        if let (Some(a), Some(b)) = (graph.node(&e.from), graph.node(&e.to)) {
            let p0 = project_mini(a.coord.world_pos);
            let p1 = project_mini(b.coord.world_pos);
            cmds.push(VectorDrawCmd::Line {
                x0: p0[0],
                y0: p0[1],
                x1: p1[0],
                y1: p1[1],
                color: edge_color(e.kind),
                width: 1.1,
            });
        }
    }

    for n in &graph.nodes {
        let p = project_mini(n.coord.world_pos);
        let is_active = &n.id == active_id;
        cmds.push(VectorDrawCmd::Circle {
            cx: p[0],
            cy: p[1],
            r: if is_active { 6.0 } else { 4.0 },
            fill: if wireframe {
                None
            } else if is_active {
                Some([110, 220, 255, 255])
            } else {
                Some([150, 174, 210, 220])
            },
            stroke: Some(if is_active {
                [255, 232, 140, 255]
            } else {
                [90, 114, 154, 255]
            }),
            stroke_width: if is_active { 1.8 } else { 1.0 },
        });
    }

    cmds
}
