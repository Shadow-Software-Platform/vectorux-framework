//! Multidimensional 3D Presentation Graph, Embedded Live Payloads, Static `REACH-1`/`REACH-2`
//! Verification & Reversible `UndoStack` Authoring (`VUX-SPEC-11` §4.3, `REQ-SEM-04`).

use std::collections::BTreeMap;

use vux_html::presentron::{
    PresentronDiagCode, PresentronLayer, PresentronSlide, PresentronSlideGraph, ReachabilityReport,
};
use vux_math::det_f64::{sin_f64, sincos_f64, sqrt_f64};
use vux_math::hash::Sha256Hasher;
use vux_math::splat::GaussianSplat3D;
use vux_math::{
    Aabb3, Camera3D, Line3, MaterialStyle, MotionProfile, OklchColor, PaintStyle, PrimitiveGeom,
    RenderPrimitive, Transform3D, Vec3,
};
use vux_runtime::scene::SplatClusterLandmark;
use vux_semantic::cinematics::CameraPose3D;
use vux_semantic::dataviz::{Analytical3DScene, ColorRamp, DataSeriesSpec};
use vux_semantic::error::{SemDiagCode, SemError, norm_zero_f64, require_finite_f64};
use vux_semantic::forms::{FieldSpec, FieldValue, FormModel, SemanticFieldKind, ValidationRule};
use vux_semantic::gate::{
    verify_semantic_dataviz, verify_semantic_form, verify_semantic_navigation,
};
use vux_semantic::navigation::{
    EdgeKind, NavigationEdge, SemanticCoord, SpatialGraph, SpatialNode, SpatialNodeId,
    SpatialReachabilityReport, UndoStack,
};

/// Kind of live interactive 3D analytical scene embedded inside a presentation node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddedSceneKind {
    ParametricVortex,
    SurfaceRipple,
    ClusterTelemetry,
}

impl EmbeddedSceneKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ParametricVortex => "Parametric 3D Helix & Field",
            Self::SurfaceRipple => "Explicit 3D Sinc Surface",
            Self::ClusterTelemetry => "3D Service Constellation",
        }
    }
}

/// Typed payload carried by a multidimensional [`PresentationNode`].
#[derive(Debug, Clone)]
pub enum NodePayload {
    Narrative {
        headline: String,
        bullets: Vec<String>,
        accent: OklchColor,
    },
    EmbeddedScene {
        headline: String,
        scene_kind: EmbeddedSceneKind,
        param_name: String,
        param_min: f64,
        param_max: f64,
        param_value: f64,
        scene: Box<Analytical3DScene>,
    },
    EmbeddedWidget {
        headline: String,
        form: FormModel,
        summary: String,
    },
}

/// Builds a live interactive [`Analytical3DScene`] parametrized by `param_value`.
pub fn build_embedded_3d_scene(
    kind: EmbeddedSceneKind,
    param_value: f64,
    camera: Camera3D,
) -> Result<Analytical3DScene, SemError> {
    let p = require_finite_f64(param_value, "build_embedded_3d_scene::param_value")?;
    let ramp = ColorRamp::default();
    let mut primitives = Vec::new();
    let mut series = Vec::new();
    let mut splats = Vec::new();
    let mut landmarks = Vec::new();

    // Common coordinate triad inside the embedded 3D scene.
    let origin = Vec3::ZERO;
    for (idx, (dir, col)) in [
        (Vec3::new(1.8, 0.0, 0.0), OklchColor::new(0.72, 0.16, 0.45, 1.0)),
        (Vec3::new(0.0, 1.6, 0.0), OklchColor::new(0.76, 0.15, 2.35, 1.0)),
        (Vec3::new(0.0, 0.0, 1.8), OklchColor::new(0.74, 0.15, 4.35, 1.0)),
    ]
    .into_iter()
    .enumerate()
    {
        primitives.push(RenderPrimitive {
            id: (idx + 1) as u32,
            dom_node_id: (idx + 1) as u32,
            geom: PrimitiveGeom::Line(Line3 { p0: origin, p1: dir }),
            transform: Transform3D::IDENTITY,
            aabb: Aabb3 {
                min: origin.min(dir),
                max: origin.max(dir),
            },
            material: MaterialStyle {
                fill: PaintStyle::Solid(col),
                stroke: PaintStyle::Solid(col),
                stroke_width: 1.5,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: true,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
    }

    match kind {
        EmbeddedSceneKind::ParametricVortex => {
            let turns = p.clamp(0.5, 5.0);
            let mut pts = Vec::with_capacity(65);
            for i in 0..=64 {
                let u = (i as f64) / 64.0;
                let ang = u * turns * core::f64::consts::TAU;
                let (s, c) = sincos_f64(ang);
                let rad = 0.45 + 0.85 * u;
                pts.push(Vec3::new(rad * c, -0.9 + 1.8 * u, rad * s));
            }
            series.push(DataSeriesSpec::ParametricCurve3D {
                id: String::from("vortex_helix"),
                points: pts.clone(),
                color: OklchColor::new(0.78, 0.16, 3.85, 1.0),
            });
            let mut scatter = Vec::with_capacity(16);
            for i in 0..16 {
                let pos = pts[(i * 4).min(64)];
                let norm_t = (i as f64) / 15.0;
                let col = ramp.sample_oklch(norm_t)?;
                scatter.push((pos, col, 1.4));
                splats.push(GaussianSplat3D {
                    center: pos,
                    scale: Vec3::new(0.14, 0.14, 0.14),
                    rot_quat: [0.0, 0.0, 0.0, 1.0],
                    opacity: 0.82,
                    color: col,
                    sh_offset: 0,
                    sh_degree: 0,
                    cluster_id: (i as u32) % 3,
                });
            }
            series.push(DataSeriesSpec::Scatter3D {
                id: String::from("vortex_nodes"),
                points: scatter,
            });
            landmarks.push(SplatClusterLandmark {
                id: 0,
                label: format!("Helix Core (turns={turns:.2})"),
                centroid: [0.0, 0.0, 0.0],
                spread_1sigma: [0.85, 0.55, 0.85],
                sample_count: 16,
            });
        }
        EmbeddedSceneKind::SurfaceRipple => {
            let freq = p.clamp(0.5, 6.0);
            let rows = 11usize;
            let cols = 11usize;
            let mut grid = Vec::with_capacity(rows * cols);
            for r in 0..rows {
                let x = -1.6 + 3.2 * (r as f64) / ((rows - 1) as f64);
                for c in 0..cols {
                    let z = -1.6 + 3.2 * (c as f64) / ((cols - 1) as f64);
                    let dist = sqrt_f64(x * x + z * z);
                    let arg = freq * dist;
                    let y = if arg.abs() <= 1.0e-8 {
                        0.95
                    } else {
                        0.95 * sin_f64(arg) / arg
                    };
                    grid.push(Vec3::new(x, y, z));
                }
            }
            series.push(DataSeriesSpec::ExplicitSurface3D {
                id: String::from("sinc_ripple_surface"),
                rows,
                cols,
                grid,
                color: OklchColor::new(0.76, 0.14, 2.55, 1.0),
            });
            landmarks.push(SplatClusterLandmark {
                id: 0,
                label: format!("Sinc Surface (freq={freq:.2})"),
                centroid: [0.0, 0.35, 0.0],
                spread_1sigma: [1.0, 0.45, 1.0],
                sample_count: 1,
            });
        }
        EmbeddedSceneKind::ClusterTelemetry => {
            let gain = p.clamp(0.4, 3.0);
            let mut nodes = Vec::new();
            let mut edges = Vec::new();
            for i in 0..6 {
                let ang = (i as f64) * core::f64::consts::TAU / 6.0;
                let (s, c) = sincos_f64(ang);
                let pos = Vec3::new(1.3 * c, 0.4 * sin_f64(ang * gain), 1.3 * s);
                let col = ramp.sample_oklch((i as f64) / 5.0)?;
                nodes.push((format!("svc_{i}"), pos, 1.3 + 0.25 * gain, col));
                edges.push((i, (i + 1) % 6, col));
            }
            series.push(DataSeriesSpec::TopologyNodeGraph {
                id: String::from("telemetry_ring"),
                nodes,
                edges,
            });
            landmarks.push(SplatClusterLandmark {
                id: 0,
                label: format!("Telemetry Mesh (gain={gain:.2})"),
                centroid: [0.0, 0.0, 0.0],
                spread_1sigma: [0.9, 0.35, 0.9],
                sample_count: 6,
            });
        }
    }

    let scene = Analytical3DScene {
        camera,
        primitives,
        series,
        bsp: None,
        splats,
        cluster_landmarks: landmarks,
        background: OklchColor::new(0.14, 0.02, 4.4, 1.0),
    };
    scene.validate()?;
    Ok(scene)
}

/// Multidimensional 3D presentation node combining lattice coordinates, depth layers,
/// 6-DOF camera keyframe, and live semantic payloads.
#[derive(Debug, Clone)]
pub struct PresentationNode {
    pub id: SpatialNodeId,
    pub title: String,
    pub speaker_notes: String,
    pub cluster: String,
    pub coord: SemanticCoord,
    pub layers: Vec<PresentronLayer>,
    pub focus_z: f64,
    pub camera_pose: CameraPose3D,
    pub motion_override: Option<MotionProfile>,
    pub payload: NodePayload,
}

impl PresentationNode {
    /// Projects this node into a [`PresentronSlide`] for `vux-html` validation.
    pub fn to_presentron_slide(&self) -> PresentronSlide {
        PresentronSlide {
            id: self.id.0.clone(),
            title: self.title.clone(),
            layers: self.layers.clone(),
            focus_z: self.focus_z,
            motion_override: self.motion_override,
            anchor: (0.5, 0.5),
            coord: self.coord.lattice,
        }
    }

    /// Projects this node into a domain-agnostic [`SpatialNode`].
    pub fn to_spatial_node(&self) -> SpatialNode {
        SpatialNode {
            id: self.id.clone(),
            title: self.title.clone(),
            coord: self.coord.clone(),
            motion_override: self.motion_override,
        }
    }

    pub fn validate(&self) -> Result<(), SemError> {
        self.coord.validate()?;
        require_finite_f64(self.focus_z, "PresentationNode::focus_z")?;
        self.camera_pose.validate()?;
        self.to_presentron_slide()
            .validate()
            .map_err(map_presentron_err)?;
        match &self.payload {
            NodePayload::Narrative { accent, .. } => {
                accent.require_finite()?;
            }
            NodePayload::EmbeddedScene {
                param_min,
                param_max,
                param_value,
                scene,
                ..
            } => {
                let lo = require_finite_f64(*param_min, "EmbeddedScene::param_min")?;
                let hi = require_finite_f64(*param_max, "EmbeddedScene::param_max")?;
                require_finite_f64(*param_value, "EmbeddedScene::param_value")?;
                if lo >= hi {
                    return Err(SemError::InvalidConstraint {
                        code: SemDiagCode::InvalidScaleBounds,
                        detail: format!("EmbeddedScene param bounds invalid [{lo}, {hi}]"),
                    });
                }
                let report = verify_semantic_dataviz(scene, 640.0, 360.0);
                if !report.passed {
                    return Err(SemError::GateRejected {
                        code: SemDiagCode::GateCheckFailed,
                        detail: format!(
                            "EmbeddedScene '{}' failed dataviz gate: {:?}",
                            self.id, report.violations
                        ),
                    });
                }
            }
            NodePayload::EmbeddedWidget { form, .. } => {
                let report = verify_semantic_form(form, None);
                if !report.passed {
                    return Err(SemError::GateRejected {
                        code: SemDiagCode::GateCheckFailed,
                        detail: format!(
                            "EmbeddedWidget '{}' failed form gate: {:?}",
                            self.id, report.violations
                        ),
                    });
                }
            }
        }
        Ok(())
    }
}

/// Reversible authoring command stored inside [`UndoStack<AuthorCommand>`].
#[derive(Debug, Clone)]
pub enum AuthorCommand {
    AddNode {
        node: Box<PresentationNode>,
        edges: Vec<NavigationEdge>,
    },
    RemoveNode {
        node: Box<PresentationNode>,
        removed_edges: Vec<NavigationEdge>,
    },
    EditNode {
        id: SpatialNodeId,
        before: Box<PresentationNode>,
        after: Box<PresentationNode>,
    },
    AddEdge {
        edge: NavigationEdge,
    },
    RemoveEdge {
        edge: NavigationEdge,
    },
    SetKeyframe {
        id: SpatialNodeId,
        before: CameraPose3D,
        after: CameraPose3D,
    },
}

/// Multidimensional 3D presentation deck graph backed by [`SpatialGraph`], [`PresentronSlideGraph`],
/// and [`UndoStack<AuthorCommand>`].
#[derive(Debug, Clone)]
pub struct PresentationDeckGraph {
    pub nodes: Vec<PresentationNode>,
    pub edges: Vec<NavigationEdge>,
    pub dimensions: u8,
    pub start_node: SpatialNodeId,
    pub motion_profile: MotionProfile,
    pub tolerate_single_node: bool,
    pub undo_stack: UndoStack<AuthorCommand>,
}

impl PresentationDeckGraph {
    pub fn new(dimensions: u8, start_node: impl Into<SpatialNodeId>) -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            dimensions,
            start_node: start_node.into(),
            motion_profile: MotionProfile::Full,
            tolerate_single_node: false,
            undo_stack: UndoStack::new(128),
        }
    }

    pub fn node(&self, id: &SpatialNodeId) -> Option<&PresentationNode> {
        self.nodes.iter().find(|n| &n.id == id)
    }

    pub fn node_mut(&mut self, id: &SpatialNodeId) -> Option<&mut PresentationNode> {
        self.nodes.iter_mut().find(|n| &n.id == id)
    }

    pub fn outgoing(&self, from: &SpatialNodeId) -> Vec<&NavigationEdge> {
        self.edges.iter().filter(|e| &e.from == from).collect()
    }

    /// Lowers into a domain-agnostic [`SpatialGraph`] (`vux-semantic::navigation`).
    pub fn to_spatial_graph(&self) -> SpatialGraph {
        let mut g = SpatialGraph::new(self.dimensions, self.start_node.clone());
        g.tolerate_single_node = self.tolerate_single_node;
        g.nodes = self.nodes.iter().map(PresentationNode::to_spatial_node).collect();
        g.edges = self.edges.clone();
        g
    }

    /// Lowers into a [`PresentronSlideGraph`] (`vux-html::presentron`).
    pub fn to_presentron_slide_graph(&self) -> PresentronSlideGraph {
        let cursor_start = self
            .node(&self.start_node)
            .map(|n| n.coord.lattice)
            .unwrap_or([0, 0, 0]);
        PresentronSlideGraph {
            slides: self
                .nodes
                .iter()
                .map(PresentationNode::to_presentron_slide)
                .collect(),
            dimensions: self.dimensions,
            cursor_start,
            motion_profile: self.motion_profile,
            tolerate_reach1_empty_neighbours: self.tolerate_single_node,
        }
    }

    /// Runs static `REACH-1`, `REACH-2`, collision, layer Z uniqueness, and semantic payload verification.
    pub fn verify(&self) -> Result<SpatialReachabilityReport, SemError> {
        for n in &self.nodes {
            n.validate()?;
        }
        let sg = self.to_spatial_graph();
        let report = sg.verify()?;
        let gate = verify_semantic_navigation(&sg);
        if !gate.passed {
            return Err(SemError::ReachabilityFailure {
                code: SemDiagCode::Reach2Disconnected,
                detail: format!("SpatialGraph gate failed: {:?}", gate.violations),
            });
        }
        Ok(report)
    }

    /// Runs strict `PresentronSlideGraph::verify_reachability` (`PRES-*`) in addition to [`Self::verify`].
    pub fn verify_strict_lattice(&self) -> Result<ReachabilityReport, SemError> {
        self.verify()?;
        let psg = self.to_presentron_slide_graph();
        psg.verify_reachability().map_err(map_presentron_err)
    }

    /// Executes a reversible [`AuthorCommand`] and pushes it onto [`Self::undo_stack`].
    ///
    /// If the resulting graph violates `REACH-1`, `REACH-2`, coordinate uniqueness, or finite
    /// constraints, the mutation is cleanly rolled back and `Err(SemError)` is returned.
    pub fn apply_author_command(&mut self, cmd: AuthorCommand) -> Result<(), SemError> {
        let snapshot_nodes = self.nodes.clone();
        let snapshot_edges = self.edges.clone();

        match &cmd {
            AuthorCommand::AddNode { node, edges } => {
                node.validate()?;
                self.nodes.push((**node).clone());
                self.edges.extend(edges.iter().cloned());
            }
            AuthorCommand::RemoveNode { node, .. } => {
                if node.id == self.start_node {
                    return Err(SemError::InvalidConstraint {
                        code: SemDiagCode::Reach2Disconnected,
                        detail: format!("Cannot remove start_node '{}'", self.start_node),
                    });
                }
                self.nodes.retain(|n| n.id != node.id);
                self.edges
                    .retain(|e| e.from != node.id && e.to != node.id);
            }
            AuthorCommand::EditNode { id, after, .. } => {
                after.validate()?;
                let Some(slot) = self.node_mut(id) else {
                    return Err(SemError::UnknownId {
                        code: SemDiagCode::UnknownNode,
                        detail: format!("Unknown PresentationNode '{}'", id),
                    });
                };
                *slot = (**after).clone();
            }
            AuthorCommand::AddEdge { edge } => {
                self.edges.push(edge.clone());
            }
            AuthorCommand::RemoveEdge { edge } => {
                if let Some(pos) = self.edges.iter().rposition(|x| x == edge) {
                    self.edges.remove(pos);
                } else {
                    return Err(SemError::UnknownId {
                        code: SemDiagCode::UnknownNode,
                        detail: format!("Edge '{} -> {}' not found", edge.from, edge.to),
                    });
                }
            }
            AuthorCommand::SetKeyframe { id, after, .. } => {
                after.validate()?;
                let Some(slot) = self.node_mut(id) else {
                    return Err(SemError::UnknownId {
                        code: SemDiagCode::UnknownNode,
                        detail: format!("Unknown PresentationNode '{}'", id),
                    });
                };
                slot.camera_pose = *after;
            }
        }

        if let Err(err) = self.verify() {
            self.nodes = snapshot_nodes;
            self.edges = snapshot_edges;
            return Err(err);
        }

        self.undo_stack.push(cmd);
        Ok(())
    }

    /// Convenience helper to add a node + connecting edge(s) reversibly via [`Self::apply_author_command`].
    pub fn add_node(
        &mut self,
        node: PresentationNode,
        edges: Vec<NavigationEdge>,
    ) -> Result<(), SemError> {
        self.apply_author_command(AuthorCommand::AddNode {
            node: Box::new(node),
            edges,
        })
    }

    /// Convenience helper to remove a non-start node and all incident edges reversibly,
    /// rolling back atomically if `REACH-1`/`REACH-2` would be violated.
    pub fn remove_node(&mut self, id: &SpatialNodeId) -> Result<(), SemError> {
        let Some(existing) = self.node(id).cloned() else {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownNode,
                detail: format!("Unknown PresentationNode '{}'", id),
            });
        };
        let removed_edges: Vec<NavigationEdge> = self
            .edges
            .iter()
            .filter(|e| &e.from == id || &e.to == id)
            .cloned()
            .collect();
        self.apply_author_command(AuthorCommand::RemoveNode {
            node: Box::new(existing),
            removed_edges,
        })
    }

    /// Convenience helper to remove a directed edge reversibly (rolling back if reachability breaks).
    pub fn remove_edge(
        &mut self,
        from: &SpatialNodeId,
        to: &SpatialNodeId,
    ) -> Result<(), SemError> {
        let Some(edge) = self
            .edges
            .iter()
            .find(|e| &e.from == from && &e.to == to)
            .cloned()
        else {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownNode,
                detail: format!("Edge '{from} -> {to}' not found"),
            });
        };
        self.apply_author_command(AuthorCommand::RemoveEdge { edge })
    }

    /// Convenience helper to edit an existing node's title, world position, and speaker notes reversibly.
    pub fn edit_node(
        &mut self,
        id: &SpatialNodeId,
        title: String,
        world_pos: Vec3,
        speaker_notes: String,
    ) -> Result<(), SemError> {
        world_pos.require_finite()?;
        let Some(existing) = self.node(id).cloned() else {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownNode,
                detail: format!("Unknown PresentationNode '{}'", id),
            });
        };
        let mut after = existing.clone();
        let delta = world_pos - existing.coord.world_pos;
        after.title = title;
        after.coord.world_pos = world_pos;
        after.camera_pose.eye = existing.camera_pose.eye + delta;
        after.camera_pose.target = world_pos;
        after.speaker_notes = speaker_notes;
        self.apply_author_command(AuthorCommand::EditNode {
            id: id.clone(),
            before: Box::new(existing),
            after: Box::new(after),
        })
    }

    /// Full authoring edit updating title, lattice coordinate, world position, camera pose, and notes reversibly.
    pub fn edit_node_full(
        &mut self,
        id: &SpatialNodeId,
        title: String,
        lattice: [i32; 3],
        world_pos: Vec3,
        camera_pose: CameraPose3D,
        speaker_notes: String,
    ) -> Result<(), SemError> {
        world_pos.require_finite()?;
        camera_pose.validate()?;
        let Some(existing) = self.node(id).cloned() else {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownNode,
                detail: format!("Unknown PresentationNode '{}'", id),
            });
        };
        let mut after = existing.clone();
        after.title = title;
        after.coord = SemanticCoord::new(
            lattice,
            world_pos,
            vec![lattice[0] as f64, lattice[1] as f64, lattice[2] as f64],
        )?;
        after.camera_pose = camera_pose;
        after.speaker_notes = speaker_notes;
        self.apply_author_command(AuthorCommand::EditNode {
            id: id.clone(),
            before: Box::new(existing),
            after: Box::new(after),
        })
    }

    /// Convenience helper to add a directed edge reversibly.
    pub fn add_edge(&mut self, edge: NavigationEdge) -> Result<(), SemError> {
        self.apply_author_command(AuthorCommand::AddEdge { edge })
    }

    /// Convenience helper to update a node's 6-DOF camera keyframe reversibly.
    pub fn set_keyframe(&mut self, id: &SpatialNodeId, pose: CameraPose3D) -> Result<(), SemError> {
        pose.validate()?;
        let Some(before) = self.node(id).map(|n| n.camera_pose) else {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownNode,
                detail: format!("Unknown PresentationNode '{}'", id),
            });
        };
        self.apply_author_command(AuthorCommand::SetKeyframe {
            id: id.clone(),
            before,
            after: pose,
        })
    }

    /// Reverts the last authoring command on [`Self::undo_stack`].
    pub fn undo(&mut self) -> Result<bool, SemError> {
        let Some(cmd) = self.undo_stack.undo().cloned() else {
            return Ok(false);
        };
        match cmd {
            AuthorCommand::AddNode { node, edges } => {
                self.nodes.retain(|n| n.id != node.id);
                for e in &edges {
                    if let Some(pos) = self.edges.iter().rposition(|x| x == e) {
                        self.edges.remove(pos);
                    }
                }
            }
            AuthorCommand::RemoveNode {
                node,
                removed_edges,
            } => {
                self.nodes.push(*node);
                self.edges.extend(removed_edges);
            }
            AuthorCommand::EditNode { id, before, .. } => {
                if let Some(slot) = self.node_mut(&id) {
                    *slot = *before;
                }
            }
            AuthorCommand::AddEdge { edge } => {
                if let Some(pos) = self.edges.iter().rposition(|x| x == &edge) {
                    self.edges.remove(pos);
                }
            }
            AuthorCommand::RemoveEdge { edge } => {
                self.edges.push(edge);
            }
            AuthorCommand::SetKeyframe { id, before, .. } => {
                if let Some(slot) = self.node_mut(&id) {
                    slot.camera_pose = before;
                }
            }
        }
        Ok(true)
    }

    /// Re-applies the next authoring command on [`Self::undo_stack`].
    pub fn redo(&mut self) -> Result<bool, SemError> {
        let Some(cmd) = self.undo_stack.redo().cloned() else {
            return Ok(false);
        };
        match cmd {
            AuthorCommand::AddNode { node, edges } => {
                self.nodes.push(*node);
                self.edges.extend(edges);
            }
            AuthorCommand::RemoveNode { node, .. } => {
                self.nodes.retain(|n| n.id != node.id);
                self.edges.retain(|e| e.from != node.id && e.to != node.id);
            }
            AuthorCommand::EditNode { id, after, .. } => {
                if let Some(slot) = self.node_mut(&id) {
                    *slot = *after;
                }
            }
            AuthorCommand::AddEdge { edge } => {
                self.edges.push(edge);
            }
            AuthorCommand::RemoveEdge { edge } => {
                if let Some(pos) = self.edges.iter().rposition(|x| x == &edge) {
                    self.edges.remove(pos);
                }
            }
            AuthorCommand::SetKeyframe { id, after, .. } => {
                if let Some(slot) = self.node_mut(&id) {
                    slot.camera_pose = after;
                }
            }
        }
        Ok(true)
    }

    /// Computes a deterministic IEEE 754 `-0.0 -> +0.0` normalized SHA-256 digest of the graph state.
    pub fn state_sha256(&self) -> [u8; 32] {
        let mut h = Sha256Hasher::new();
        h.update(&[self.dimensions]);
        hash_str(&mut h, &self.start_node.0);
        h.update(&(self.nodes.len() as u64).to_le_bytes());

        // Deterministic ordering by node ID for canonical comparison.
        let mut sorted_nodes: Vec<&PresentationNode> = self.nodes.iter().collect();
        sorted_nodes.sort_by(|a, b| a.id.0.cmp(&b.id.0));
        for n in sorted_nodes {
            hash_str(&mut h, &n.id.0);
            hash_str(&mut h, &n.title);
            hash_str(&mut h, &n.speaker_notes);
            hash_str(&mut h, &n.cluster);
            for c in n.coord.lattice {
                h.update(&c.to_le_bytes());
            }
            hash_vec3(&mut h, n.coord.world_pos);
            h.update(&(n.coord.axes.len() as u64).to_le_bytes());
            for &ax in &n.coord.axes {
                hash_f64(&mut h, ax);
            }
            hash_f64(&mut h, n.focus_z);
            h.update(&(n.layers.len() as u64).to_le_bytes());
            for l in &n.layers {
                hash_f64(&mut h, l.z);
                h.update(&(l.card_count as u64).to_le_bytes());
            }
            hash_vec3(&mut h, n.camera_pose.eye);
            hash_vec3(&mut h, n.camera_pose.target);
            hash_vec3(&mut h, n.camera_pose.up);
            hash_f64(&mut h, n.camera_pose.fov_y_rad);
            match &n.payload {
                NodePayload::Narrative {
                    headline,
                    bullets,
                    accent,
                } => {
                    h.update(&[1]);
                    hash_str(&mut h, headline);
                    h.update(&(bullets.len() as u64).to_le_bytes());
                    for b in bullets {
                        hash_str(&mut h, b);
                    }
                    hash_f64(&mut h, accent.l);
                    hash_f64(&mut h, accent.c);
                    hash_f64(&mut h, accent.h);
                    hash_f64(&mut h, accent.a);
                }
                NodePayload::EmbeddedScene {
                    headline,
                    scene_kind,
                    param_name,
                    param_value,
                    ..
                } => {
                    h.update(&[2, *scene_kind as u8]);
                    hash_str(&mut h, headline);
                    hash_str(&mut h, param_name);
                    hash_f64(&mut h, *param_value);
                }
                NodePayload::EmbeddedWidget {
                    headline,
                    form,
                    summary,
                } => {
                    h.update(&[3]);
                    hash_str(&mut h, headline);
                    hash_str(&mut h, summary);
                    let snap = form.snapshot_values();
                    h.update(&(snap.len() as u64).to_le_bytes());
                    for (k, v) in snap {
                        hash_str(&mut h, &k);
                        match v {
                            FieldValue::Text(s) => {
                                h.update(&[1]);
                                hash_str(&mut h, &s);
                            }
                            FieldValue::Number(x) => {
                                h.update(&[2]);
                                hash_f64(&mut h, x);
                            }
                            FieldValue::Bool(b) => h.update(&[3, u8::from(b)]),
                            FieldValue::OptionIndex(opt) => {
                                h.update(&[4]);
                                h.update(&(opt.unwrap_or(usize::MAX) as u64).to_le_bytes());
                            }
                            FieldValue::ColorOklch(c) => {
                                h.update(&[5]);
                                for x in c {
                                    hash_f64(&mut h, x);
                                }
                            }
                        }
                    }
                }
            }
        }

        h.update(&(self.edges.len() as u64).to_le_bytes());
        let mut sorted_edges: Vec<&NavigationEdge> = self.edges.iter().collect();
        sorted_edges.sort_by(|a, b| {
            a.from
                .0
                .cmp(&b.from.0)
                .then_with(|| a.to.0.cmp(&b.to.0))
                .then_with(|| a.label.cmp(&b.label))
        });
        for e in sorted_edges {
            hash_str(&mut h, &e.from.0);
            hash_str(&mut h, &e.to.0);
            hash_str(&mut h, &e.label);
            h.update(&[e.kind as u8]);
        }

        h.finalize()
    }

    /// Computes an Overview constellation [`CameraPose3D`] framing all nodes in the 3D deck.
    pub fn overview_camera_pose(&self) -> CameraPose3D {
        if self.nodes.is_empty() {
            return CameraPose3D::default();
        }
        let mut min_p = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max_p = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for n in &self.nodes {
            min_p = min_p.min(n.coord.world_pos);
            max_p = max_p.max(n.coord.world_pos);
        }
        let center = (min_p + max_p) * 0.5;
        let span = (max_p - min_p).length().max(4.0);
        CameraPose3D {
            eye: center + Vec3::new(span * 0.42, span * 0.48, span * 1.18),
            target: center,
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
        }
    }

    /// Builds the canonical 7-node 3D multidimensional demo deck spanning all 3 axes (`X`, `Y`, `Z`),
    /// complete with branching detours, drill-down sub-nodes, live interactive 3D math/telemetry
    /// scenes, and live interactive form controls.
    pub fn canonical_demo_deck() -> Result<Self, SemError> {
        let mut g = Self::new(3, "intro");

        let make_pose = |wp: Vec3, offset: Vec3| -> CameraPose3D {
            CameraPose3D {
                eye: wp + offset,
                target: wp,
                up: Vec3::Y,
                fov_y_rad: core::f64::consts::FRAC_PI_3,
            }
        };

        let layers_3 = vec![
            PresentronLayer::new(Some("bg"), -0.8, 1).map_err(map_presentron_err)?,
            PresentronLayer::new(Some("primary"), 0.0, 2).map_err(map_presentron_err)?,
            PresentronLayer::new(Some("fg"), 0.8, 1).map_err(map_presentron_err)?,
        ];

        // Node 1: [0,0,0] Intro
        let wp_intro = Vec3::new(-4.5, 0.0, 0.0);
        let n_intro = PresentationNode {
            id: "intro".into(),
            title: String::from("01. Spatial Graph Architecture"),
            speaker_notes: String::from(
                "Welcome to VectorUX Present3D. Navigate non-linearly across 3D axes, branch detours, and live interactive scenes.",
            ),
            cluster: String::from("Core Narrative"),
            coord: SemanticCoord::new([0, 0, 0], wp_intro, vec![0.0, 0.0, 0.0])?,
            layers: layers_3.clone(),
            focus_z: 0.0,
            camera_pose: make_pose(wp_intro, Vec3::new(0.0, 0.7, 5.2)),
            motion_override: None,
            payload: NodePayload::Narrative {
                headline: String::from("Beyond Flat 2D Slide Decks"),
                bullets: vec![
                    String::from("3D Lattice [X,Y,Z] + 6-DOF Catmull-Rom Rails"),
                    String::from("Zero Z-Buffer Analytical Vector Projection"),
                    String::from("K-P-4 Reduced Motion & AccessKit Parity"),
                ],
                accent: OklchColor::new(0.74, 0.16, 4.35, 1.0),
            },
        };

        // Node 2: [1,0,0] Semantic Hub
        let wp_sem = Vec3::new(0.0, 0.0, 0.0);
        let n_sem = PresentationNode {
            id: "semantic_core".into(),
            title: String::from("02. Semantic Abstraction Hub"),
            speaker_notes: String::from(
                "From this hub: press Next for live 3D Helix, Branch for interactive widget telemetry, or DrillDown into BSP X-Ray.",
            ),
            cluster: String::from("Core Narrative"),
            coord: SemanticCoord::new([1, 0, 0], wp_sem, vec![1.0, 0.0, 0.0])?,
            layers: layers_3.clone(),
            focus_z: 0.0,
            camera_pose: make_pose(wp_sem, Vec3::new(0.3, 0.8, 4.9)),
            motion_override: None,
            payload: NodePayload::Narrative {
                headline: String::from("vux-semantic Shared Contracts"),
                bullets: vec![
                    String::from("SpatialGraph + Presentron REACH-1 / REACH-2"),
                    String::from("Analytical3DScene + FormModel Live Embeds"),
                    String::from("UndoStack (128+) + CommandRegistry (Primary+K)"),
                ],
                accent: OklchColor::new(0.76, 0.15, 2.85, 1.0),
            },
        };

        // Node 3: [2,0,0] Live Embedded 3D Vortex Scene
        let wp_vortex = Vec3::new(4.5, 0.4, -1.2);
        let cam_vortex = Camera3D {
            eye: Vec3::new(2.2, 1.6, 3.6),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
            z_near: 0.1,
            z_far: 120.0,
            zoom: 1.0,
            orthographic: false,
        };
        let scene_vortex =
            build_embedded_3d_scene(EmbeddedSceneKind::ParametricVortex, 2.2, cam_vortex)?;
        let n_vortex = PresentationNode {
            id: "live_3d_lab".into(),
            title: String::from("03. Live 3D Helix Lab"),
            speaker_notes: String::from(
                "Scrub turns or drag the 3D canvas directly during playback to orbit and inspect the live analytical helix.",
            ),
            cluster: String::from("Live 3D Scenes"),
            coord: SemanticCoord::new([2, 0, 0], wp_vortex, vec![2.0, 0.0, 0.0])?,
            layers: layers_3.clone(),
            focus_z: 0.0,
            camera_pose: make_pose(wp_vortex, Vec3::new(0.6, 0.9, 4.6)),
            motion_override: None,
            payload: NodePayload::EmbeddedScene {
                headline: String::from("Interactive 3D Helix Scrubbing Mid-Talk"),
                scene_kind: EmbeddedSceneKind::ParametricVortex,
                param_name: String::from("Helix Turns"),
                param_min: 0.5,
                param_max: 5.0,
                param_value: 2.2,
                scene: Box::new(scene_vortex),
            },
        };

        // Node 4: [1,1,0] Branch Detour — Live Embedded Interactive Widget Form
        let wp_branch = Vec3::new(0.0, 3.4, -1.0);
        let live_form = FormModel::new(vec![
            FieldSpec::new(
                "audience_poll",
                "Live Poll Option",
                SemanticFieldKind::SingleChoice {
                    options: vec![
                        String::from("Pure Vector"),
                        String::from("Zero Z-Buffer"),
                        String::from("6-DOF Rails"),
                    ],
                },
                FieldValue::OptionIndex(Some(1)),
            ),
            FieldSpec::new(
                "target_fps",
                "Target Frame Budget (FPS)",
                SemanticFieldKind::Numeric {
                    min: 30.0,
                    max: 240.0,
                    step: 30.0,
                },
                FieldValue::Number(120.0),
            )
            .rule(ValidationRule::Range {
                min: 30.0,
                max: 240.0,
            }),
            FieldSpec::new(
                "xray_callout",
                "Enable Callout Highlight",
                SemanticFieldKind::Switch,
                FieldValue::Bool(true),
            ),
        ])?;
        let n_branch = PresentationNode {
            id: "branch_telemetry".into(),
            title: String::from("Branch: Interactive Playback Poll"),
            speaker_notes: String::from(
                "Branch detour demonstrating live vux_semantic::FormModel controls embedded directly inside a 3D slide node.",
            ),
            cluster: String::from("Branch Detours"),
            coord: SemanticCoord::new([1, 1, 0], wp_branch, vec![1.0, 1.0, 0.0])?,
            layers: layers_3.clone(),
            focus_z: 0.0,
            camera_pose: make_pose(wp_branch, Vec3::new(-0.4, 0.6, 4.8)),
            motion_override: None,
            payload: NodePayload::EmbeddedWidget {
                headline: String::from("Interactive Poll & Runtime Controls"),
                form: live_form,
                summary: String::from("Changes persist across branch jumps and Undo/Redo"),
            },
        };

        // Node 5: [1,0,1] DrillDown Detail — BSP & X-Ray Dissection
        let wp_xray = Vec3::new(0.0, -0.4, 3.6);
        let n_xray = PresentationNode {
            id: "detail_bsp_xray".into(),
            title: String::from("Detail: 0B Z-Buffer & X-Ray"),
            speaker_notes: String::from(
                "Toggle Wireframe X-Ray (Primary+W) to inspect exact analytical vector boundaries and BSP painter ordering.",
            ),
            cluster: String::from("Deep-Dive Details"),
            coord: SemanticCoord::new([1, 0, 1], wp_xray, vec![1.0, 0.0, 1.0])?,
            layers: layers_3.clone(),
            focus_z: 0.4,
            camera_pose: make_pose(wp_xray, Vec3::new(0.2, 0.4, 3.6)),
            motion_override: None,
            payload: NodePayload::Narrative {
                headline: String::from("Zoom-to-Detail: X-Ray Dissection"),
                bullets: vec![
                    String::from("RenderMode::Wireframe Exposes Every Vector Stroke"),
                    String::from("Beer-Lambert Diffumination Attenuates Background Planes"),
                    String::from("Tier-0 Pure-Vector SVG Export: 0 <text>, 0 <image>"),
                ],
                accent: OklchColor::new(0.75, 0.16, 1.25, 1.0),
            },
        };

        // Node 6: [2,0,1] DrillDown Detail — Live 3D Sinc Surface
        let wp_surf = Vec3::new(4.5, -0.3, 3.4);
        let scene_surf =
            build_embedded_3d_scene(EmbeddedSceneKind::SurfaceRipple, 3.0, cam_vortex)?;
        let n_surf = PresentationNode {
            id: "detail_cinematics".into(),
            title: String::from("Detail: Live 3D Surface"),
            speaker_notes: String::from(
                "Zoomed-in 3D explicit sinc surface evaluated in f64 with zero singularities.",
            ),
            cluster: String::from("Deep-Dive Details"),
            coord: SemanticCoord::new([2, 0, 1], wp_surf, vec![2.0, 0.0, 1.0])?,
            layers: layers_3.clone(),
            focus_z: 0.2,
            camera_pose: make_pose(wp_surf, Vec3::new(0.5, 0.7, 3.8)),
            motion_override: None,
            payload: NodePayload::EmbeddedScene {
                headline: String::from("Live 3D Explicit Surface Tuning"),
                scene_kind: EmbeddedSceneKind::SurfaceRipple,
                param_name: String::from("Ripple Freq"),
                param_min: 0.5,
                param_max: 6.0,
                param_value: 3.0,
                scene: Box::new(scene_surf),
            },
        };

        // Node 7: [2,1,0] Finale & Overview Return
        let wp_finale = Vec3::new(4.5, 3.4, -1.0);
        let n_finale = PresentationNode {
            id: "finale".into(),
            title: String::from("04. Constellation Finale"),
            speaker_notes: String::from(
                "Zoom out to Overview Constellation or follow the Hyperlink back to Intro.",
            ),
            cluster: String::from("Core Narrative"),
            coord: SemanticCoord::new([2, 1, 0], wp_finale, vec![2.0, 1.0, 0.0])?,
            layers: layers_3,
            focus_z: 0.0,
            camera_pose: make_pose(wp_finale, Vec3::new(-0.3, 0.8, 5.0)),
            motion_override: None,
            payload: NodePayload::Narrative {
                headline: String::from("Multidimensional Talk Complete"),
                bullets: vec![
                    String::from("7 Nodes Across 3 Spatial Axes (REACH-1 & REACH-2)"),
                    String::from("Zero External Deps, Zero Unsafe, < 16.67ms"),
                    String::from("Press Overview for Full 3D Constellation"),
                ],
                accent: OklchColor::new(0.78, 0.14, 5.2, 1.0),
            },
        };

        g.nodes = vec![
            n_intro, n_sem, n_vortex, n_branch, n_xray, n_surf, n_finale,
        ];
        g.edges = vec![
            NavigationEdge {
                from: "intro".into(),
                to: "semantic_core".into(),
                kind: EdgeKind::Next,
                label: String::from("Next: Semantic Hub"),
            },
            NavigationEdge {
                from: "semantic_core".into(),
                to: "live_3d_lab".into(),
                kind: EdgeKind::Next,
                label: String::from("Next: Live 3D Helix"),
            },
            NavigationEdge {
                from: "semantic_core".into(),
                to: "branch_telemetry".into(),
                kind: EdgeKind::Branch,
                label: String::from("Branch: Live Poll"),
            },
            NavigationEdge {
                from: "semantic_core".into(),
                to: "detail_bsp_xray".into(),
                kind: EdgeKind::DrillDown,
                label: String::from("Drill: BSP & X-Ray"),
            },
            NavigationEdge {
                from: "live_3d_lab".into(),
                to: "detail_cinematics".into(),
                kind: EdgeKind::DrillDown,
                label: String::from("Drill: 3D Surface"),
            },
            NavigationEdge {
                from: "live_3d_lab".into(),
                to: "finale".into(),
                kind: EdgeKind::Next,
                label: String::from("Next: Finale"),
            },
            NavigationEdge {
                from: "branch_telemetry".into(),
                to: "finale".into(),
                kind: EdgeKind::Hyperlink,
                label: String::from("Jump: Finale"),
            },
            NavigationEdge {
                from: "detail_bsp_xray".into(),
                to: "detail_cinematics".into(),
                kind: EdgeKind::AxisStep,
                label: String::from("Step: 3D Surface"),
            },
            NavigationEdge {
                from: "finale".into(),
                to: "intro".into(),
                kind: EdgeKind::Overview,
                label: String::from("Loop: Intro"),
            },
        ];

        g.verify_strict_lattice()?;
        Ok(g)
    }

    /// Clean-room deterministic JSON export (zero external serialization deps) supporting full deck persistence.
    pub fn to_deck_json(&self) -> String {
        let mut out = String::with_capacity(4096);
        out.push_str("{\n");
        out.push_str(&format!("  \"dimensions\": {},\n", self.dimensions));
        out.push_str(&format!("  \"start_node\": {},\n", json_escape(&self.start_node.0)));
        out.push_str(&format!(
            "  \"motion_profile\": {},\n",
            json_escape(self.motion_profile.as_str())
        ));
        out.push_str("  \"nodes\": [\n");
        for (ni, n) in self.nodes.iter().enumerate() {
            out.push_str("    {\n");
            out.push_str(&format!("      \"id\": {},\n", json_escape(&n.id.0)));
            out.push_str(&format!("      \"title\": {},\n", json_escape(&n.title)));
            out.push_str(&format!(
                "      \"speaker_notes\": {},\n",
                json_escape(&n.speaker_notes)
            ));
            out.push_str(&format!("      \"cluster\": {},\n", json_escape(&n.cluster)));
            out.push_str(&format!(
                "      \"lattice\": [{}, {}, {}],\n",
                n.coord.lattice[0], n.coord.lattice[1], n.coord.lattice[2]
            ));
            out.push_str(&format!(
                "      \"world_pos\": [{:?}, {:?}, {:?}],\n",
                norm_zero_f64(n.coord.world_pos.x),
                norm_zero_f64(n.coord.world_pos.y),
                norm_zero_f64(n.coord.world_pos.z)
            ));
            out.push_str(&format!(
                "      \"focus_z\": {:?},\n",
                norm_zero_f64(n.focus_z)
            ));
            out.push_str("      \"layers\": [");
            for (li, l) in n.layers.iter().enumerate() {
                if li > 0 {
                    out.push_str(", ");
                }
                let lname = l.id.as_deref().unwrap_or("layer");
                out.push_str(&format!(
                    "{{\"id\": {}, \"z\": {:?}, \"cards\": {}}}",
                    json_escape(lname),
                    norm_zero_f64(l.z),
                    l.card_count
                ));
            }
            out.push_str("],\n");
            out.push_str(&format!(
                "      \"camera_pose\": {{\"eye\": [{:?}, {:?}, {:?}], \"target\": [{:?}, {:?}, {:?}], \"up\": [{:?}, {:?}, {:?}], \"fov_y_rad\": {:?}}},\n",
                norm_zero_f64(n.camera_pose.eye.x),
                norm_zero_f64(n.camera_pose.eye.y),
                norm_zero_f64(n.camera_pose.eye.z),
                norm_zero_f64(n.camera_pose.target.x),
                norm_zero_f64(n.camera_pose.target.y),
                norm_zero_f64(n.camera_pose.target.z),
                norm_zero_f64(n.camera_pose.up.x),
                norm_zero_f64(n.camera_pose.up.y),
                norm_zero_f64(n.camera_pose.up.z),
                norm_zero_f64(n.camera_pose.fov_y_rad),
            ));
            match &n.payload {
                NodePayload::Narrative {
                    headline,
                    bullets,
                    accent,
                } => {
                    out.push_str("      \"payload\": {\"kind\": \"narrative\", ");
                    out.push_str(&format!("\"headline\": {}, ", json_escape(headline)));
                    out.push_str("\"bullets\": [");
                    for (bi, b) in bullets.iter().enumerate() {
                        if bi > 0 {
                            out.push_str(", ");
                        }
                        out.push_str(&json_escape(b));
                    }
                    out.push_str(&format!(
                        "], \"accent\": [{:?}, {:?}, {:?}, {:?}]}}\n",
                        norm_zero_f64(accent.l),
                        norm_zero_f64(accent.c),
                        norm_zero_f64(accent.h),
                        norm_zero_f64(accent.a)
                    ));
                }
                NodePayload::EmbeddedScene {
                    headline,
                    scene_kind,
                    param_name,
                    param_min,
                    param_max,
                    param_value,
                    ..
                } => {
                    let sk = match scene_kind {
                        EmbeddedSceneKind::ParametricVortex => "vortex",
                        EmbeddedSceneKind::SurfaceRipple => "surface",
                        EmbeddedSceneKind::ClusterTelemetry => "telemetry",
                    };
                    out.push_str(&format!(
                        "      \"payload\": {{\"kind\": \"embedded_scene\", \"headline\": {}, \"scene_kind\": {}, \"param_name\": {}, \"param_min\": {:?}, \"param_max\": {:?}, \"param_value\": {:?}}}\n",
                        json_escape(headline),
                        json_escape(sk),
                        json_escape(param_name),
                        norm_zero_f64(*param_min),
                        norm_zero_f64(*param_max),
                        norm_zero_f64(*param_value),
                    ));
                }
                NodePayload::EmbeddedWidget {
                    headline,
                    form,
                    summary,
                } => {
                    out.push_str(&format!(
                        "      \"payload\": {{\"kind\": \"embedded_widget\", \"headline\": {}, \"summary\": {}, \"fields\": [",
                        json_escape(headline),
                        json_escape(summary),
                    ));
                    for (fi, fid) in form.field_ids().iter().enumerate() {
                        if fi > 0 {
                            out.push_str(", ");
                        }
                        if let Some(spec) = form.spec(fid) {
                            let val = form
                                .get(fid)
                                .map(|s| s.value.clone())
                                .unwrap_or_else(|| spec.default_value.clone());
                            out.push_str(&format!(
                                "{{\"id\": {}, \"label\": {}, ",
                                json_escape(&spec.id),
                                json_escape(&spec.label),
                            ));
                            match &spec.kind {
                                SemanticFieldKind::Text => {
                                    out.push_str("\"kind\": \"text\", ");
                                }
                                SemanticFieldKind::MultilineText { rows } => {
                                    out.push_str(&format!(
                                        "\"kind\": \"multiline\", \"rows\": {}, ",
                                        rows
                                    ));
                                }
                                SemanticFieldKind::MaskedSecret => {
                                    out.push_str("\"kind\": \"secret\", ");
                                }
                                SemanticFieldKind::Numeric { min, max, step } => {
                                    out.push_str(&format!(
                                        "\"kind\": \"numeric\", \"min\": {:?}, \"max\": {:?}, \"step\": {:?}, ",
                                        norm_zero_f64(*min),
                                        norm_zero_f64(*max),
                                        norm_zero_f64(*step),
                                    ));
                                }
                                SemanticFieldKind::Range { min, max } => {
                                    out.push_str(&format!(
                                        "\"kind\": \"range\", \"min\": {:?}, \"max\": {:?}, ",
                                        norm_zero_f64(*min),
                                        norm_zero_f64(*max),
                                    ));
                                }
                                SemanticFieldKind::Toggle => {
                                    out.push_str("\"kind\": \"toggle\", ");
                                }
                                SemanticFieldKind::Switch => {
                                    out.push_str("\"kind\": \"switch\", ");
                                }
                                SemanticFieldKind::Color => {
                                    out.push_str("\"kind\": \"color\", ");
                                }
                                SemanticFieldKind::SingleChoice { options } => {
                                    out.push_str("\"kind\": \"single_choice\", \"options\": [");
                                    for (oi, opt) in options.iter().enumerate() {
                                        if oi > 0 {
                                            out.push_str(", ");
                                        }
                                        out.push_str(&json_escape(opt));
                                    }
                                    out.push_str("], ");
                                }
                                SemanticFieldKind::DropdownChoice { options } => {
                                    out.push_str("\"kind\": \"dropdown_choice\", \"options\": [");
                                    for (oi, opt) in options.iter().enumerate() {
                                        if oi > 0 {
                                            out.push_str(", ");
                                        }
                                        out.push_str(&json_escape(opt));
                                    }
                                    out.push_str("], ");
                                }
                                SemanticFieldKind::SearchChoice { options } => {
                                    out.push_str("\"kind\": \"search_choice\", \"options\": [");
                                    for (oi, opt) in options.iter().enumerate() {
                                        if oi > 0 {
                                            out.push_str(", ");
                                        }
                                        out.push_str(&json_escape(opt));
                                    }
                                    out.push_str("], ");
                                }
                            }
                            match val {
                                FieldValue::Text(s) => {
                                    out.push_str(&format!(
                                        "\"val_kind\": \"text\", \"val\": {}}}",
                                        json_escape(&s)
                                    ));
                                }
                                FieldValue::Number(n) => {
                                    out.push_str(&format!(
                                        "\"val_kind\": \"number\", \"val\": {:?}}}",
                                        norm_zero_f64(n)
                                    ));
                                }
                                FieldValue::Bool(b) => {
                                    out.push_str(&format!(
                                        "\"val_kind\": \"bool\", \"val\": {}}}",
                                        if b { "true" } else { "false" }
                                    ));
                                }
                                FieldValue::OptionIndex(Some(idx)) => {
                                    out.push_str(&format!(
                                        "\"val_kind\": \"option_index\", \"val\": {}}}",
                                        idx
                                    ));
                                }
                                FieldValue::OptionIndex(None) => {
                                    out.push_str("\"val_kind\": \"option_index\", \"val\": null}");
                                }
                                FieldValue::ColorOklch(c) => {
                                    out.push_str(&format!(
                                        "\"val_kind\": \"color\", \"val\": [{:?}, {:?}, {:?}, {:?}]}}",
                                        norm_zero_f64(c[0]),
                                        norm_zero_f64(c[1]),
                                        norm_zero_f64(c[2]),
                                        norm_zero_f64(c[3]),
                                    ));
                                }
                            }
                        }
                    }
                    out.push_str("]}\n");
                }
            }
            if ni + 1 < self.nodes.len() {
                out.push_str("    },\n");
            } else {
                out.push_str("    }\n");
            }
        }
        out.push_str("  ],\n");
        out.push_str("  \"edges\": [\n");
        for (ei, e) in self.edges.iter().enumerate() {
            let ek = edge_kind_str(e.kind);
            let comma = if ei + 1 < self.edges.len() { "," } else { "" };
            out.push_str(&format!(
                "    {{\"from\": {}, \"to\": {}, \"kind\": {}, \"label\": {}}}{comma}\n",
                json_escape(&e.from.0),
                json_escape(&e.to.0),
                json_escape(ek),
                json_escape(&e.label)
            ));
        }
        out.push_str("  ]\n");
        out.push_str("}\n");
        out
    }

    /// Parses and validates a [`PresentationDeckGraph`] serialized via [`Self::to_deck_json`].
    pub fn from_deck_json(input: &str) -> Result<Self, SemError> {
        let mut p = JsonParser::new(input);
        let root = p.parse_value()?;
        let obj = root.as_obj()?;
        let dims = obj
            .get("dimensions")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| json_err("missing dimensions"))?
            .round() as u8;
        let start_node = obj
            .get("start_node")
            .and_then(|v| v.as_str())
            .ok_or_else(|| json_err("missing start_node"))?
            .to_string();
        let mp = match obj.get("motion_profile").and_then(|v| v.as_str()) {
            Some("reduce") => MotionProfile::Reduce,
            Some("still") => MotionProfile::Still,
            _ => MotionProfile::Full,
        };

        let mut g = Self::new(dims, start_node);
        g.motion_profile = mp;

        let nodes_arr = obj
            .get("nodes")
            .and_then(|v| v.as_arr())
            .ok_or_else(|| json_err("missing nodes array"))?;
        for nv in nodes_arr {
            let no = nv.as_obj()?;
            let id = no
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| json_err("node missing id"))?
                .to_string();
            let title = no
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let speaker_notes = no
                .get("speaker_notes")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let cluster = no
                .get("cluster")
                .and_then(|v| v.as_str())
                .unwrap_or("Deck")
                .to_string();
            let lat = parse_i32_3(no.get("lattice").ok_or_else(|| json_err("missing lattice"))?)?;
            let wp = parse_vec3(no.get("world_pos").ok_or_else(|| json_err("missing world_pos"))?)?;
            let focus_z = no.get("focus_z").and_then(|v| v.as_f64()).unwrap_or(0.0);

            let mut layers = Vec::new();
            if let Some(larr) = no.get("layers").and_then(|v| v.as_arr()) {
                for lv in larr {
                    let lo = lv.as_obj()?;
                    let lid = lo.get("id").and_then(|v| v.as_str());
                    let lz = lo.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let cards = lo.get("cards").and_then(|v| v.as_f64()).unwrap_or(1.0) as usize;
                    layers.push(
                        PresentronLayer::new(lid, lz, cards.max(1)).map_err(map_presentron_err)?,
                    );
                }
            }
            if layers.is_empty() {
                layers.push(
                    PresentronLayer::new(Some("primary"), 0.0, 1).map_err(map_presentron_err)?,
                );
            }

            let po = no
                .get("camera_pose")
                .ok_or_else(|| json_err("missing camera_pose"))?
                .as_obj()?;
            let camera_pose = CameraPose3D {
                eye: parse_vec3(po.get("eye").ok_or_else(|| json_err("missing eye"))?)?,
                target: parse_vec3(po.get("target").ok_or_else(|| json_err("missing target"))?)?,
                up: parse_vec3(po.get("up").ok_or_else(|| json_err("missing up"))?)?,
                fov_y_rad: po
                    .get("fov_y_rad")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(core::f64::consts::FRAC_PI_3),
            };

            let pl = no
                .get("payload")
                .ok_or_else(|| json_err("missing payload"))?
                .as_obj()?;
            let payload = match pl.get("kind").and_then(|v| v.as_str()).unwrap_or("narrative") {
                "embedded_scene" => {
                    let headline = pl
                        .get("headline")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&title)
                        .to_string();
                    let scene_kind = match pl.get("scene_kind").and_then(|v| v.as_str()) {
                        Some("surface") => EmbeddedSceneKind::SurfaceRipple,
                        Some("telemetry") => EmbeddedSceneKind::ClusterTelemetry,
                        _ => EmbeddedSceneKind::ParametricVortex,
                    };
                    let param_name = pl
                        .get("param_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Param")
                        .to_string();
                    let param_min = pl.get("param_min").and_then(|v| v.as_f64()).unwrap_or(0.5);
                    let param_max = pl.get("param_max").and_then(|v| v.as_f64()).unwrap_or(5.0);
                    let param_value = pl.get("param_value").and_then(|v| v.as_f64()).unwrap_or(2.0);
                    let cam = Camera3D {
                        eye: Vec3::new(2.2, 1.6, 3.6),
                        target: Vec3::ZERO,
                        up: Vec3::Y,
                        fov_y_rad: core::f64::consts::FRAC_PI_3,
                        z_near: 0.1,
                        z_far: 120.0,
                        zoom: 1.0,
                        orthographic: false,
                    };
                    let scene = build_embedded_3d_scene(scene_kind, param_value, cam)?;
                    NodePayload::EmbeddedScene {
                        headline,
                        scene_kind,
                        param_name,
                        param_min,
                        param_max,
                        param_value,
                        scene: Box::new(scene),
                    }
                }
                "embedded_widget" => {
                    let headline = pl
                        .get("headline")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&title)
                        .to_string();
                    let summary = pl
                        .get("summary")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let mut specs = Vec::new();
                    if let Some(farr) = pl.get("fields").and_then(|v| v.as_arr()) {
                        for fv in farr {
                            let fo = fv.as_obj()?;
                            let fid = fo
                                .get("id")
                                .and_then(|v| v.as_str())
                                .ok_or_else(|| json_err("widget field missing id"))?;
                            let flabel = fo
                                .get("label")
                                .and_then(|v| v.as_str())
                                .unwrap_or(fid);
                            let opts = |m: &BTreeMap<String, JsonVal>| -> Vec<String> {
                                m.get("options")
                                    .and_then(|v| v.as_arr())
                                    .map(|a| {
                                        a.iter()
                                            .filter_map(|x| x.as_str().map(String::from))
                                            .collect()
                                    })
                                    .unwrap_or_default()
                            };
                            let kind = match fo.get("kind").and_then(|v| v.as_str()).unwrap_or("text")
                            {
                                "multiline" => SemanticFieldKind::MultilineText {
                                    rows: fo.get("rows").and_then(|v| v.as_f64()).unwrap_or(3.0).max(1.0) as u16,
                                },
                                "secret" => SemanticFieldKind::MaskedSecret,
                                "numeric" => SemanticFieldKind::Numeric {
                                    min: fo.get("min").and_then(|v| v.as_f64()).unwrap_or(0.0),
                                    max: fo.get("max").and_then(|v| v.as_f64()).unwrap_or(100.0),
                                    step: fo.get("step").and_then(|v| v.as_f64()).unwrap_or(1.0),
                                },
                                "range" => SemanticFieldKind::Range {
                                    min: fo.get("min").and_then(|v| v.as_f64()).unwrap_or(0.0),
                                    max: fo.get("max").and_then(|v| v.as_f64()).unwrap_or(1.0),
                                },
                                "toggle" => SemanticFieldKind::Toggle,
                                "switch" => SemanticFieldKind::Switch,
                                "color" => SemanticFieldKind::Color,
                                "single_choice" => {
                                    SemanticFieldKind::SingleChoice { options: opts(fo) }
                                }
                                "dropdown_choice" => {
                                    SemanticFieldKind::DropdownChoice { options: opts(fo) }
                                }
                                "search_choice" => {
                                    SemanticFieldKind::SearchChoice { options: opts(fo) }
                                }
                                _ => SemanticFieldKind::Text,
                            };
                            let val = match fo
                                .get("val_kind")
                                .and_then(|v| v.as_str())
                                .unwrap_or("text")
                            {
                                "number" => FieldValue::Number(
                                    fo.get("val").and_then(|v| v.as_f64()).unwrap_or(0.0),
                                ),
                                "bool" => FieldValue::Bool(
                                    fo.get("val").and_then(|v| v.as_bool()).unwrap_or(false),
                                ),
                                "option_index" => FieldValue::OptionIndex(
                                    fo.get("val")
                                        .and_then(|v| v.as_f64())
                                        .map(|n| n.max(0.0).round() as usize),
                                ),
                                "color" => {
                                    let c = fo.get("val").and_then(|v| v.as_arr());
                                    FieldValue::ColorOklch([
                                        c.and_then(|a| a.first()).and_then(|v| v.as_f64()).unwrap_or(0.7),
                                        c.and_then(|a| a.get(1)).and_then(|v| v.as_f64()).unwrap_or(0.1),
                                        c.and_then(|a| a.get(2)).and_then(|v| v.as_f64()).unwrap_or(0.0),
                                        c.and_then(|a| a.get(3)).and_then(|v| v.as_f64()).unwrap_or(1.0),
                                    ])
                                }
                                _ => FieldValue::Text(
                                    fo.get("val")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                ),
                            };
                            specs.push(FieldSpec::new(fid, flabel, kind, val));
                        }
                    }
                    if specs.is_empty() {
                        specs.push(FieldSpec::new(
                            "live_note",
                            "Live Feedback",
                            SemanticFieldKind::Text,
                            FieldValue::Text(String::from("Verified")),
                        ));
                    }
                    let form = FormModel::new(specs)?;
                    NodePayload::EmbeddedWidget {
                        headline,
                        form,
                        summary,
                    }
                }
                _ => {
                    let headline = pl
                        .get("headline")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&title)
                        .to_string();
                    let bullets = pl
                        .get("bullets")
                        .and_then(|v| v.as_arr())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    let acc = pl
                        .get("accent")
                        .and_then(|v| v.as_arr())
                        .map(|a| {
                            OklchColor::new(
                                a.first().and_then(|x| x.as_f64()).unwrap_or(0.74),
                                a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.15),
                                a.get(2).and_then(|x| x.as_f64()).unwrap_or(3.8),
                                a.get(3).and_then(|x| x.as_f64()).unwrap_or(1.0),
                            )
                        })
                        .unwrap_or(OklchColor::new(0.74, 0.15, 3.8, 1.0));
                    NodePayload::Narrative {
                        headline,
                        bullets,
                        accent: acc,
                    }
                }
            };

            g.nodes.push(PresentationNode {
                id: SpatialNodeId::new(id),
                title,
                speaker_notes,
                cluster,
                coord: SemanticCoord::new(
                    lat,
                    wp,
                    vec![lat[0] as f64, lat[1] as f64, lat[2] as f64],
                )?,
                layers,
                focus_z,
                camera_pose,
                motion_override: None,
                payload,
            });
        }

        if let Some(edges_arr) = obj.get("edges").and_then(|v| v.as_arr()) {
            for ev in edges_arr {
                let eo = ev.as_obj()?;
                let from = eo
                    .get("from")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| json_err("edge missing from"))?;
                let to = eo
                    .get("to")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| json_err("edge missing to"))?;
                let kind = parse_edge_kind(eo.get("kind").and_then(|v| v.as_str()).unwrap_or("next"));
                let label = eo
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                g.edges.push(NavigationEdge {
                    from: SpatialNodeId::new(from),
                    to: SpatialNodeId::new(to),
                    kind,
                    label,
                });
            }
        }

        g.verify()?;
        Ok(g)
    }
}

fn edge_kind_str(kind: EdgeKind) -> &'static str {
    match kind {
        EdgeKind::Next => "next",
        EdgeKind::Prev => "prev",
        EdgeKind::AxisStep => "axis_step",
        EdgeKind::Branch => "branch",
        EdgeKind::Hyperlink => "hyperlink",
        EdgeKind::DrillDown => "drill_down",
        EdgeKind::Overview => "overview",
    }
}

fn parse_edge_kind(s: &str) -> EdgeKind {
    match s {
        "prev" => EdgeKind::Prev,
        "axis_step" => EdgeKind::AxisStep,
        "branch" => EdgeKind::Branch,
        "hyperlink" => EdgeKind::Hyperlink,
        "drill_down" => EdgeKind::DrillDown,
        "overview" => EdgeKind::Overview,
        _ => EdgeKind::Next,
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_err(detail: &str) -> SemError {
    SemError::InvalidConstraint {
        code: SemDiagCode::InvalidSeriesData,
        detail: format!("Deck JSON parse error: {detail}"),
    }
}

#[derive(Debug)]
enum JsonVal {
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(BTreeMap<String, JsonVal>),
    Bool(bool),
    Null,
}

impl JsonVal {
    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }
    fn as_obj(&self) -> Result<&BTreeMap<String, JsonVal>, SemError> {
        match self {
            Self::Obj(m) => Ok(m),
            _ => Err(json_err("expected JSON object")),
        }
    }
}

fn parse_vec3(v: &JsonVal) -> Result<Vec3, SemError> {
    let a = v.as_arr().ok_or_else(|| json_err("expected vec3 array"))?;
    if a.len() < 3 {
        return Err(json_err("vec3 array len < 3"));
    }
    Ok(Vec3::new(
        a[0].as_f64().ok_or_else(|| json_err("vec3.x"))?,
        a[1].as_f64().ok_or_else(|| json_err("vec3.y"))?,
        a[2].as_f64().ok_or_else(|| json_err("vec3.z"))?,
    ))
}

fn parse_i32_3(v: &JsonVal) -> Result<[i32; 3], SemError> {
    let a = v.as_arr().ok_or_else(|| json_err("expected lattice array"))?;
    if a.len() < 3 {
        return Err(json_err("lattice array len < 3"));
    }
    Ok([
        a[0].as_f64().ok_or_else(|| json_err("lat.0"))?.round() as i32,
        a[1].as_f64().ok_or_else(|| json_err("lat.1"))?.round() as i32,
        a[2].as_f64().ok_or_else(|| json_err("lat.2"))?.round() as i32,
    ])
}

struct JsonParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            b: s.as_bytes(),
            i: 0,
        }
    }
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.b.get(self.i).copied()
    }
    fn parse_value(&mut self) -> Result<JsonVal, SemError> {
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(JsonVal::Str),
            Some(b't') if self.b[self.i..].starts_with(b"true") => {
                self.i += 4;
                Ok(JsonVal::Bool(true))
            }
            Some(b'f') if self.b[self.i..].starts_with(b"false") => {
                self.i += 5;
                Ok(JsonVal::Bool(false))
            }
            Some(b'n') if self.b[self.i..].starts_with(b"null") => {
                self.i += 4;
                Ok(JsonVal::Null)
            }
            Some(c) if c == b'-' || c.is_ascii_digit() => self.parse_num(),
            _ => Err(json_err("unexpected token")),
        }
    }
    fn parse_obj(&mut self) -> Result<JsonVal, SemError> {
        self.i += 1; // '{'
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(JsonVal::Obj(map));
        }
        loop {
            let k = self.parse_str()?;
            if self.peek() != Some(b':') {
                return Err(json_err("expected ':'"));
            }
            self.i += 1;
            let v = self.parse_value()?;
            map.insert(k, v);
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    break;
                }
                _ => return Err(json_err("expected ',' or '}'")),
            }
        }
        Ok(JsonVal::Obj(map))
    }
    fn parse_arr(&mut self) -> Result<JsonVal, SemError> {
        self.i += 1; // '['
        let mut arr = Vec::new();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok(JsonVal::Arr(arr));
        }
        loop {
            arr.push(self.parse_value()?);
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    break;
                }
                _ => return Err(json_err("expected ',' or ']'")),
            }
        }
        Ok(JsonVal::Arr(arr))
    }
    fn parse_str(&mut self) -> Result<String, SemError> {
        if self.peek() != Some(b'"') {
            return Err(json_err("expected '\"'"));
        }
        self.i += 1;
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            if c == b'"' {
                return Ok(out);
            }
            if c == b'\\' {
                if self.i >= self.b.len() {
                    return Err(json_err("unterminated escape"));
                }
                let esc = self.b[self.i];
                self.i += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' if self.i + 4 <= self.b.len() => {
                        let hex = core::str::from_utf8(&self.b[self.i..self.i + 4])
                            .map_err(|_| json_err("bad utf8 in \\u"))?;
                        let code = u32::from_str_radix(hex, 16).map_err(|_| json_err("bad \\u hex"))?;
                        self.i += 4;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    _ => return Err(json_err("unknown escape")),
                }
            } else {
                // Multi-byte UTF-8 safe decoding
                let start = self.i - 1;
                let s = core::str::from_utf8(&self.b[start..]).map_err(|_| json_err("bad utf8"))?;
                let ch = s.chars().next().ok_or_else(|| json_err("eof"))?;
                out.push(ch);
                self.i = start + ch.len_utf8();
            }
        }
        Err(json_err("unterminated string"))
    }
    fn parse_num(&mut self) -> Result<JsonVal, SemError> {
        self.skip_ws();
        let start = self.i;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E') {
                self.i += 1;
            } else {
                break;
            }
        }
        let s = core::str::from_utf8(&self.b[start..self.i]).map_err(|_| json_err("num utf8"))?;
        let v: f64 = s.parse().map_err(|_| json_err("invalid float"))?;
        if !v.is_finite() {
            return Err(json_err("non-finite number"));
        }
        Ok(JsonVal::Num(v))
    }
}

/// Counts exact coordinate collisions or reachability errors when validating a [`PresentationDeckGraph`].
pub fn verify_presentation_graph(graph: &PresentationDeckGraph) -> Result<SpatialReachabilityReport, SemError> {
    graph.verify()
}

fn map_presentron_err(err: vux_html::presentron::PresentronError) -> SemError {
    let code = match err.code {
        PresentronDiagCode::GraphCoordCollision => SemDiagCode::CoordCollision,
        PresentronDiagCode::Reach1Failure => SemDiagCode::Reach1Collapse,
        PresentronDiagCode::Reach2Failure => SemDiagCode::Reach2Disconnected,
        PresentronDiagCode::GraphEmptySlides | PresentronDiagCode::DeckEmptyOrDuplicateSlide => {
            SemDiagCode::GraphEmpty
        }
        PresentronDiagCode::SlideEmptyLayers | PresentronDiagCode::SlideDuplicateLayerZ => {
            SemDiagCode::InvalidGridConstraint
        }
        PresentronDiagCode::UnknownKey => SemDiagCode::InvalidDimension,
    };
    match err.code {
        PresentronDiagCode::Reach1Failure
        | PresentronDiagCode::Reach2Failure
        | PresentronDiagCode::GraphEmptySlides => SemError::ReachabilityFailure {
            code,
            detail: err.message,
        },
        _ => SemError::InvalidConstraint {
            code,
            detail: err.message,
        },
    }
}

fn hash_str(h: &mut Sha256Hasher, s: &str) {
    h.update(&(s.len() as u64).to_le_bytes());
    h.update(s.as_bytes());
}

fn hash_f64(h: &mut Sha256Hasher, v: f64) {
    h.update(&norm_zero_f64(v).to_bits().to_le_bytes());
}

fn hash_vec3(h: &mut Sha256Hasher, v: Vec3) {
    hash_f64(h, v.x);
    hash_f64(h, v.y);
    hash_f64(h, v.z);
}

/// Helper to build a node coordinate map for inspector lookup.
pub fn graph_coord_index(graph: &PresentationDeckGraph) -> BTreeMap<[i32; 3], SpatialNodeId> {
    graph
        .nodes
        .iter()
        .map(|n| (n.coord.lattice, n.id.clone()))
        .collect()
}
