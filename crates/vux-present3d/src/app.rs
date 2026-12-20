//! Interactive 3D Sequenced Presentation Studio & Playback App (`VuxApp`, `VUX-SPEC-11` §4.3).
//!
//! Combines:
//! - Multidimensional 3D graph navigation (`Next`, `Prev`, `Branch`, `DrillDown`, `Overview`, `Back`/`Forward`)
//! - Smooth $C^1$ 6-DOF `CatmullRom` camera choreography & `K-P-4` `Full`/`Reduce`/`Still` gate
//! - Live interactive embedded `Analytical3DScene` scrubbing & `FormModel` widget controls *during* playback
//! - Runtime authoring inspector (`add_node`, `edit_node`, `add_edge`, `set_keyframe`) with `Undo`/`Redo` (`Primary+Z`/`Primary+Y`)
//! - X-Ray `RenderMode::Wireframe` structural dissection (`Primary+W`) & `Primary+K` `CommandRegistry`

use std::cell::Cell;
use std::time::Duration;

use vux_math::det_f64::sincos_f64;
use vux_math::{Camera3D, MotionProfile, OklchColor, Vec3};
use vux_runtime::builder::{
    Element, badge, button, button_secondary, card, col, divider, input, modal, row, scroll_view,
    slider, tabs, text, vector_canvas,
};
use vux_runtime::keymap::{KeyChord, KeyCode, KeyMap};
use vux_runtime::scene::{AlignMode, JustifyMode, UiEvent, UiNodeId, UiTree};
use vux_runtime::theme::Theme;
use vux_runtime::{CommandQueue, Subscription, ViewContext, VuxApp};
use vux_semantic::cinematics::CameraPose3D;
use vux_semantic::forms::{
    FieldSpec, FieldValue, FormModel, SemanticFieldKind, ValidationRule, lower_form_to_element,
};
use vux_semantic::navigation::{
    CommandItem, CommandRegistry, EdgeKind, FocusTrapFrame, FocusTrapStack, NavigationEdge,
    NavigatorState, SpatialNodeId,
};

use crate::choreography::PresentationChoreographer;
use crate::graph::{
    EmbeddedSceneKind, NodePayload, PresentationDeckGraph, PresentationNode,
    build_embedded_3d_scene,
};
use crate::playback::{
    StageRenderParams, pick_minimap_node, pick_stage_node, render_minimap_commands,
    render_presentation_stage,
};

/// Active right-hand cockpit tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InspectorTab {
    #[default]
    Playback,
    Author,
}

/// Typed messages driving [`Present3dApp`].
#[derive(Debug, Clone)]
pub enum Present3dMsg {
    Next,
    Prev,
    Branch,
    DrillDown,
    Overview,
    GoBack,
    GoForward,
    NavigateTo(SpatialNodeId, EdgeKind),
    StepChoreography(f64),
    TickFrame(u64),
    ToggleWireframe,
    SetMotionProfile(MotionProfile),
    CycleMotionProfile,
    TogglePalette,
    RunCommand(String),
    SetInspectorTab(InspectorTab),
    ScrubEmbeddedParam(f64),
    NudgeEmbeddedParam(f64),
    OrbitEmbeddedScene { dyaw: f64, dpitch: f64 },
    ZoomStage(f64),
    ResetStageView,
    AuthorAddNode,
    AuthorEditActiveNode,
    AuthorRemoveActiveNode,
    AuthorAddEdge,
    AuthorRemoveEdge,
    AuthorSetKeyframe,
    UndoAuthor,
    RedoAuthor,
}

/// Sequenced 3D Multidimensional Presentation Studio & Playback App implementing [`VuxApp`].
pub struct Present3dApp {
    pub graph: PresentationDeckGraph,
    pub navigator: NavigatorState,
    pub choreographer: PresentationChoreographer,
    pub wireframe: bool,
    pub inspector_tab: InspectorTab,
    pub author_form: FormModel,
    pub commands: CommandRegistry,
    pub palette_open: bool,
    pub palette_query: String,
    pub focus_traps: FocusTrapStack,
    pub last_restored_focus_key: Option<String>,
    pub pointer_norm: (f64, f64),
    pub last_drag_norm: Option<(f64, f64)>,
    pub embedded_yaw_rad: f64,
    pub embedded_pitch_rad: f64,
    pub status_banner: String,
    last_tick_ms: Option<u64>,
    last_stage_dims: Cell<(f32, f32)>,
}

impl Default for Present3dApp {
    fn default() -> Self {
        Self::new().expect("canonical demo deck must initialize cleanly")
    }
}

impl Present3dApp {
    /// Constructs a [`Present3dApp`] seeded with [`PresentationDeckGraph::canonical_demo_deck`].
    pub fn new() -> Result<Self, vux_semantic::SemError> {
        let graph = PresentationDeckGraph::canonical_demo_deck()?;
        Self::from_graph(graph, MotionProfile::Full, false)
    }

    pub fn from_graph(
        graph: PresentationDeckGraph,
        motion_profile: MotionProfile,
        ua_prefers_reduced: bool,
    ) -> Result<Self, vux_semantic::SemError> {
        graph.verify()?;
        let start_id = graph.start_node.clone();
        let initial_pose = graph
            .node(&start_id)
            .map(|n| n.camera_pose)
            .unwrap_or_default();
        let navigator = NavigatorState::new(start_id, 1.0)?;
        let choreographer =
            PresentationChoreographer::new(initial_pose, motion_profile, ua_prefers_reduced)?;
        let author_form = build_author_form()?;

        let mut commands = CommandRegistry::new();
        for (id, label, cat, shortcut) in [
            ("nav.next", "Next Slide Node", "Navigate", Some("N / Right")),
            ("nav.prev", "Previous / Back Node", "Navigate", Some("P / Left")),
            ("nav.branch", "Follow Branch Detour", "Navigate", Some("B / Up")),
            ("nav.drill", "Zoom-to-Detail DrillDown", "Navigate", Some("D / Down")),
            ("nav.overview", "Toggle 3D Constellation Overview", "Navigate", Some("O")),
            ("view.wireframe", "Toggle X-Ray Wireframe Dissection", "View", Some("Ctrl+W")),
            ("view.reset", "Reset Camera & Zoom", "View", None),
            ("author.undo", "Undo Graph Authoring Edit", "Author", Some("Ctrl+Z")),
            ("author.redo", "Redo Graph Authoring Edit", "Author", Some("Ctrl+Y")),
            ("author.tab", "Switch to Authoring Inspector", "Author", None),
            ("motion.full", "Motion Profile: Full", "Accessibility", None),
            ("motion.reduce", "Motion Profile: Reduce", "Accessibility", None),
            ("motion.still", "Motion Profile: Still", "Accessibility", None),
            ("motion.cycle", "Cycle Motion Profile (K-P-4)", "Accessibility", None),
        ] {
            commands.register(CommandItem {
                id: String::from(id),
                label: String::from(label),
                category: String::from(cat),
                shortcut: shortcut.map(String::from),
            });
        }

        Ok(Self {
            graph,
            navigator,
            choreographer,
            wireframe: false,
            inspector_tab: InspectorTab::Playback,
            author_form,
            commands,
            palette_open: false,
            palette_query: String::new(),
            focus_traps: FocusTrapStack::new(),
            last_restored_focus_key: None,
            pointer_norm: (0.0, 0.0),
            last_drag_norm: None,
            embedded_yaw_rad: 0.55,
            embedded_pitch_rad: 0.35,
            status_banner: String::from("Ready — 3D Graph Verified (REACH-1 & REACH-2 PASS)"),
            last_tick_ms: None,
            last_stage_dims: Cell::new((938.0, 566.0)),
        })
    }

    pub fn active_node(&self) -> Option<&PresentationNode> {
        self.graph.node(&self.navigator.current)
    }

    fn restore_focus_frame(
        &mut self,
        frame: Option<FocusTrapFrame>,
        cmds: &mut CommandQueue<Present3dMsg>,
    ) {
        if let Some(f) = frame {
            let key = f
                .return_focus_key
                .unwrap_or_else(|| String::from("btn_palette"));
            self.last_restored_focus_key = Some(key.clone());
            cmds.set_focus_key(key);
        }
    }

    fn open_palette(&mut self, return_focus_id: UiNodeId, return_focus_key: impl Into<String>) {
        self.palette_open = true;
        self.palette_query.clear();
        self.focus_traps
            .push_trap_with_key("palette_modal", return_focus_id, return_focus_key);
    }

    fn close_palette(&mut self, cmds: &mut CommandQueue<Present3dMsg>) {
        self.palette_open = false;
        let frame = self.focus_traps.pop_trap();
        self.restore_focus_frame(frame, cmds);
    }

    fn fly_to_node(&mut self, target: SpatialNodeId, kind: EdgeKind, cmds: &mut CommandQueue<Present3dMsg>) {
        let sg = self.graph.to_spatial_graph();
        if let Err(err) = self.navigator.navigate_to(&sg, &target, kind) {
            self.status_banner = format!("Navigation error: {}", err.detail());
            return;
        }
        if let Some(node) = self.graph.node(&self.navigator.current) {
            let pose = node.camera_pose;
            let title = node.title.clone();
            let _ = self.choreographer.fly_to(pose, false);
            self.status_banner = format!("Focused: {title}");
            cmds.set_title(format!("Present3D — {title}"));
        }
    }

    fn pick_outgoing(&self, preferred: &[EdgeKind]) -> Option<(SpatialNodeId, EdgeKind)> {
        let outgoing = self.graph.outgoing(&self.navigator.current);
        for &kind in preferred {
            if let Some(e) = outgoing.iter().find(|e| e.kind == kind) {
                return Some((e.to.clone(), e.kind));
            }
        }
        None
    }

    fn navigate_prev(&mut self, cmds: &mut CommandQueue<Present3dMsg>) {
        if let Some((to, kind)) = self.pick_outgoing(&[EdgeKind::Prev]) {
            self.fly_to_node(to, kind, cmds);
            return;
        }
        if let Some(prev) = self.navigator.go_back().cloned()
            && let Some(node) = self.graph.node(&prev)
        {
            let pose = node.camera_pose;
            let title = node.title.clone();
            let _ = self.choreographer.fly_to(pose, false);
            self.status_banner = format!("Back: {title}");
            cmds.set_title(format!("Present3D — {title}"));
        }
    }

    fn toggle_overview(&mut self, cmds: &mut CommandQueue<Present3dMsg>) {
        if self.choreographer.overview_mode {
            if let Some(node) = self.graph.node(&self.navigator.current) {
                let pose = node.camera_pose;
                let title = node.title.clone();
                let _ = self.choreographer.fly_to(pose, false);
                self.status_banner = format!("Resumed: {title}");
                cmds.set_title(format!("Present3D — {title}"));
            }
        } else {
            let ov_pose = self.graph.overview_camera_pose();
            let _ = self.choreographer.fly_to(ov_pose, true);
            self.status_banner = String::from("3D Constellation Overview");
            cmds.set_title("Present3D — Constellation Overview");
        }
    }

    fn rebuild_active_embedded_scene(&mut self, new_param: Option<f64>) {
        let yaw = self.embedded_yaw_rad;
        let pitch = self.embedded_pitch_rad.clamp(-1.25, 1.25);
        let (sp, cp) = sincos_f64(pitch);
        let (sy, cy) = sincos_f64(yaw);
        let r = 4.2 / self.navigator.zoom_level.clamp(0.4, 3.0);
        let cam = Camera3D {
            eye: Vec3::new(r * cp * sy, r * sp, r * cp * cy),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
            z_near: 0.1,
            z_far: 120.0,
            zoom: 1.0,
            orthographic: false,
        };
        if let Some(node) = self.graph.node_mut(&self.navigator.current)
            && let NodePayload::EmbeddedScene {
                scene_kind,
                param_min,
                param_max,
                param_value,
                scene,
                ..
            } = &mut node.payload
        {
            if let Some(v) = new_param
                && v.is_finite()
            {
                *param_value = v.clamp(*param_min, *param_max);
            }
            if let Ok(rebuilt) = build_embedded_3d_scene(*scene_kind, *param_value, cam) {
                **scene = rebuilt;
            }
        }
    }

    fn execute_author_add_node(&mut self) {
        if !self.author_form.validate_all() {
            self.status_banner = String::from("Authoring validation failed — check node ID / title");
            return;
        }
        let id = match self.author_form.get("author_node_id").map(|s| &s.value) {
            Some(FieldValue::Text(s)) => s.trim().to_string(),
            _ => String::new(),
        };
        let title = match self.author_form.get("author_title").map(|s| &s.value) {
            Some(FieldValue::Text(s)) => s.trim().to_string(),
            _ => String::from("Authored Node"),
        };
        let notes = match self.author_form.get("author_notes").map(|s| &s.value) {
            Some(FieldValue::Text(s)) => s.clone(),
            _ => String::from("Runtime authored 3D node."),
        };
        let lx = match self.author_form.get("author_lat_x").map(|s| &s.value) {
            Some(FieldValue::Number(v)) => v.round() as i32,
            _ => 0,
        };
        let ly = match self.author_form.get("author_lat_y").map(|s| &s.value) {
            Some(FieldValue::Number(v)) => v.round() as i32,
            _ => 0,
        };
        let lz = match self.author_form.get("author_lat_z").map(|s| &s.value) {
            Some(FieldValue::Number(v)) => v.round() as i32,
            _ => 1,
        };
        let wx = (lx as f64) * 3.8;
        let wy = (ly as f64) * 3.0;
        let wz = (lz as f64) * 3.2;
        let from_id = match self.author_form.get("author_from").map(|s| &s.value) {
            Some(FieldValue::Text(s)) if !s.trim().is_empty() => s.trim().to_string(),
            _ => self.navigator.current.0.clone(),
        };
        let edge_kind = match self.author_form.get("author_edge_kind").map(|s| &s.value) {
            Some(FieldValue::OptionIndex(Some(0))) => EdgeKind::Next,
            Some(FieldValue::OptionIndex(Some(1))) => EdgeKind::Branch,
            Some(FieldValue::OptionIndex(Some(2))) => EdgeKind::DrillDown,
            Some(FieldValue::OptionIndex(Some(3))) => EdgeKind::Hyperlink,
            _ => EdgeKind::Branch,
        };
        let cam_z = match self.author_form.get("author_cam_z").map(|s| &s.value) {
            Some(FieldValue::Number(v)) => v.clamp(1.5, 16.0),
            _ => 4.8,
        };

        let wp = Vec3::new(wx, wy, wz);
        let Ok(coord) = vux_semantic::navigation::SemanticCoord::new(
            [lx, ly, lz],
            wp,
            vec![lx as f64, ly as f64, lz as f64],
        ) else {
            self.status_banner = String::from("Invalid non-finite node coordinates");
            return;
        };
        let Ok(layer) = vux_html::presentron::PresentronLayer::new(Some("primary"), 0.0, 1) else {
            return;
        };
        let payload = match self
            .author_form
            .get("author_payload_kind")
            .map(|s| &s.value)
        {
            Some(FieldValue::OptionIndex(Some(1))) => {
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
                match build_embedded_3d_scene(EmbeddedSceneKind::SurfaceRipple, 2.4, cam) {
                    Ok(scene) => NodePayload::EmbeddedScene {
                        headline: title.clone(),
                        scene_kind: EmbeddedSceneKind::SurfaceRipple,
                        param_name: String::from("Ripple Freq"),
                        param_min: 0.5,
                        param_max: 6.0,
                        param_value: 2.4,
                        scene: Box::new(scene),
                    },
                    Err(_) => NodePayload::Narrative {
                        headline: title.clone(),
                        bullets: vec![format!("Authored at lattice [{lx}, {ly}, {lz}]")],
                        accent: OklchColor::new(0.76, 0.16, 1.9, 1.0),
                    },
                }
            }
            Some(FieldValue::OptionIndex(Some(2))) => {
                let form = FormModel::new(vec![
                    FieldSpec::new(
                        "authored_toggle",
                        "Live Toggle",
                        SemanticFieldKind::Switch,
                        FieldValue::Bool(true),
                    ),
                    FieldSpec::new(
                        "authored_metric",
                        "Target Score",
                        SemanticFieldKind::Numeric {
                            min: 0.0,
                            max: 100.0,
                            step: 5.0,
                        },
                        FieldValue::Number(95.0),
                    ),
                ])
                .expect("authored widget form");
                NodePayload::EmbeddedWidget {
                    headline: title.clone(),
                    form,
                    summary: format!("Interactive form authored at [{lx}, {ly}, {lz}]"),
                }
            }
            _ => NodePayload::Narrative {
                headline: title.clone(),
                bullets: vec![format!("Authored at lattice [{lx}, {ly}, {lz}]")],
                accent: OklchColor::new(0.76, 0.16, 1.9, 1.0),
            },
        };
        let node = PresentationNode {
            id: SpatialNodeId::new(id.clone()),
            title,
            speaker_notes: notes,
            cluster: String::from("Authored"),
            coord,
            layers: vec![layer],
            focus_z: 0.0,
            camera_pose: CameraPose3D {
                eye: wp + Vec3::new(0.4, 0.7, cam_z),
                target: wp,
                up: Vec3::Y,
                fov_y_rad: core::f64::consts::FRAC_PI_3,
            },
            motion_override: None,
            payload,
        };
        let edge = NavigationEdge {
            from: SpatialNodeId::new(from_id),
            to: SpatialNodeId::new(id.clone()),
            kind: edge_kind,
            label: format!("Authored -> {id}"),
        };
        match self.graph.add_node(node, vec![edge]) {
            Ok(()) => {
                self.status_banner = format!("Added node '{id}' (Undo available)");
            }
            Err(err) => {
                self.status_banner = format!("Add node rejected: {}", err.detail());
            }
        }
    }

    fn execute_author_edit_active(&mut self) {
        let title = match self.author_form.get("author_title").map(|s| &s.value) {
            Some(FieldValue::Text(s)) if !s.trim().is_empty() => s.trim().to_string(),
            _ => String::from("Edited Node"),
        };
        let notes = match self.author_form.get("author_notes").map(|s| &s.value) {
            Some(FieldValue::Text(s)) if !s.trim().is_empty() => s.clone(),
            _ => String::from("Updated speaker notes."),
        };
        let cur = self.navigator.current.clone();
        let Some(existing) = self.graph.node(&cur).cloned() else {
            return;
        };
        let lx = match self.author_form.get("author_lat_x").map(|s| &s.value) {
            Some(FieldValue::Number(v)) => v.round() as i32,
            _ => existing.coord.lattice[0],
        };
        let ly = match self.author_form.get("author_lat_y").map(|s| &s.value) {
            Some(FieldValue::Number(v)) => v.round() as i32,
            _ => existing.coord.lattice[1],
        };
        let lz = match self.author_form.get("author_lat_z").map(|s| &s.value) {
            Some(FieldValue::Number(v)) => v.round() as i32,
            _ => existing.coord.lattice[2],
        };
        let cam_z = match self.author_form.get("author_cam_z").map(|s| &s.value) {
            Some(FieldValue::Number(v)) => v.clamp(1.5, 16.0),
            _ => 4.8,
        };
        let candidate_lat = [lx, ly, lz];
        let collision = self
            .graph
            .nodes
            .iter()
            .any(|n| n.id != cur && n.coord.lattice == candidate_lat);
        let (final_lat, new_wp) = if collision {
            (existing.coord.lattice, existing.coord.world_pos)
        } else {
            (
                candidate_lat,
                Vec3::new((lx as f64) * 3.8, (ly as f64) * 3.0, (lz as f64) * 3.2),
            )
        };
        let new_pose = CameraPose3D {
            eye: new_wp + Vec3::new(0.4, 0.7, cam_z),
            target: new_wp,
            up: Vec3::Y,
            fov_y_rad: existing.camera_pose.fov_y_rad,
        };
        match self
            .graph
            .edit_node_full(&cur, title, final_lat, new_wp, new_pose, notes)
        {
            Ok(()) => {
                if let Some(n) = self.graph.node(&cur) {
                    let _ = self.choreographer.fly_to(n.camera_pose, false);
                }
                self.status_banner = format!("Edited node '{}' (Undo available)", cur);
            }
            Err(err) => {
                self.status_banner = format!("Edit rejected: {}", err.detail());
            }
        }
    }

    fn execute_author_remove_active(&mut self, cmds: &mut CommandQueue<Present3dMsg>) {
        let cur = self.navigator.current.clone();
        match self.graph.remove_node(&cur) {
            Ok(()) => {
                let sg = self.graph.to_spatial_graph();
                self.navigator.prune_missing(&sg);
                if let Some(n) = self.graph.node(&self.navigator.current) {
                    let pose = n.camera_pose;
                    let title = n.title.clone();
                    let _ = self.choreographer.fly_to(pose, false);
                    cmds.set_title(format!("Present3D — {title}"));
                }
                self.status_banner = format!("Removed node '{cur}' (Undo available)");
            }
            Err(err) => {
                self.status_banner = format!("Remove node rejected: {}", err.detail());
            }
        }
    }

    fn execute_author_add_edge(&mut self) {
        let from_id = match self.author_form.get("author_from").map(|s| &s.value) {
            Some(FieldValue::Text(s)) if !s.trim().is_empty() => s.trim().to_string(),
            _ => self.navigator.current.0.clone(),
        };
        let to_id = match self.author_form.get("author_node_id").map(|s| &s.value) {
            Some(FieldValue::Text(s)) if !s.trim().is_empty() => s.trim().to_string(),
            _ => return,
        };
        let edge_kind = match self.author_form.get("author_edge_kind").map(|s| &s.value) {
            Some(FieldValue::OptionIndex(Some(0))) => EdgeKind::Next,
            Some(FieldValue::OptionIndex(Some(1))) => EdgeKind::Branch,
            Some(FieldValue::OptionIndex(Some(2))) => EdgeKind::DrillDown,
            Some(FieldValue::OptionIndex(Some(3))) => EdgeKind::Hyperlink,
            _ => EdgeKind::Hyperlink,
        };
        let edge = NavigationEdge {
            from: SpatialNodeId::new(from_id.clone()),
            to: SpatialNodeId::new(to_id.clone()),
            kind: edge_kind,
            label: format!("{from_id} -> {to_id}"),
        };
        match self.graph.add_edge(edge) {
            Ok(()) => self.status_banner = format!("Added edge {from_id} -> {to_id}"),
            Err(err) => self.status_banner = format!("Add edge rejected: {}", err.detail()),
        }
    }

    fn execute_author_remove_edge(&mut self) {
        let from_id = match self.author_form.get("author_from").map(|s| &s.value) {
            Some(FieldValue::Text(s)) if !s.trim().is_empty() => s.trim().to_string(),
            _ => self.navigator.current.0.clone(),
        };
        let to_id = match self.author_form.get("author_node_id").map(|s| &s.value) {
            Some(FieldValue::Text(s)) if !s.trim().is_empty() => s.trim().to_string(),
            _ => return,
        };
        match self
            .graph
            .remove_edge(&SpatialNodeId::new(&from_id), &SpatialNodeId::new(&to_id))
        {
            Ok(()) => self.status_banner = format!("Removed edge {from_id} -> {to_id}"),
            Err(err) => self.status_banner = format!("Remove edge rejected: {}", err.detail()),
        }
    }

    fn execute_author_set_keyframe(&mut self) {
        let cam_z = match self.author_form.get("author_cam_z").map(|s| &s.value) {
            Some(FieldValue::Number(v)) => v.clamp(1.5, 16.0),
            _ => 4.5,
        };
        let cur = self.navigator.current.clone();
        let Some(wp) = self.graph.node(&cur).map(|n| n.coord.world_pos) else {
            return;
        };
        let pose = CameraPose3D {
            eye: wp + Vec3::new(0.5, 0.85, cam_z),
            target: wp,
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
        };
        match self.graph.set_keyframe(&cur, pose) {
            Ok(()) => {
                let _ = self.choreographer.fly_to(pose, false);
                self.status_banner = format!("Updated camera keyframe on '{cur}'");
            }
            Err(err) => self.status_banner = format!("Keyframe rejected: {}", err.detail()),
        }
    }

    fn run_command_id(&mut self, cmd_id: &str, cmds: &mut CommandQueue<Present3dMsg>) {
        match cmd_id {
            "nav.next" => cmds.emit(Present3dMsg::Next),
            "nav.prev" => cmds.emit(Present3dMsg::Prev),
            "nav.branch" => cmds.emit(Present3dMsg::Branch),
            "nav.drill" => cmds.emit(Present3dMsg::DrillDown),
            "nav.overview" => cmds.emit(Present3dMsg::Overview),
            "view.wireframe" => cmds.emit(Present3dMsg::ToggleWireframe),
            "view.reset" => cmds.emit(Present3dMsg::ResetStageView),
            "author.undo" => cmds.emit(Present3dMsg::UndoAuthor),
            "author.redo" => cmds.emit(Present3dMsg::RedoAuthor),
            "author.tab" => cmds.emit(Present3dMsg::SetInspectorTab(InspectorTab::Author)),
            "motion.full" => cmds.emit(Present3dMsg::SetMotionProfile(MotionProfile::Full)),
            "motion.reduce" => cmds.emit(Present3dMsg::SetMotionProfile(MotionProfile::Reduce)),
            "motion.still" => cmds.emit(Present3dMsg::SetMotionProfile(MotionProfile::Still)),
            "motion.cycle" => cmds.emit(Present3dMsg::CycleMotionProfile),
            _ => {}
        }
        self.close_palette(cmds);
    }
}

impl VuxApp for Present3dApp {
    type Message = Present3dMsg;

    fn theme(&self) -> Theme {
        Theme::obsidian()
    }

    fn keymap(&self) -> KeyMap {
        let mut km = KeyMap::new();
        km.bind(KeyChord::primary('k'), "palette.toggle");
        km.bind(KeyChord::primary('w'), "view.wireframe");
        km.bind(KeyChord::primary('z'), "author.undo");
        km.bind(KeyChord::primary('y'), "author.redo");
        km.bind(KeyChord::primary_shift('z'), "author.redo");
        km.bind(KeyChord::named(KeyCode::Escape), "modal.escape");
        km.bind(KeyChord::named(KeyCode::ArrowRight), "nav.next");
        km.bind(KeyChord::named(KeyCode::ArrowLeft), "nav.prev");
        km.bind(KeyChord::named(KeyCode::ArrowUp), "nav.branch");
        km.bind(KeyChord::named(KeyCode::ArrowDown), "nav.drill");
        km.bind(KeyChord::named(KeyCode::Char('n')), "nav.next");
        km.bind(KeyChord::named(KeyCode::Char('p')), "nav.prev");
        km.bind(KeyChord::named(KeyCode::Char('b')), "nav.branch");
        km.bind(KeyChord::named(KeyCode::Char('d')), "nav.drill");
        km.bind(KeyChord::named(KeyCode::Char('o')), "nav.overview");
        km
    }

    fn active_shortcut_scope(&self) -> Option<&str> {
        if self.palette_open {
            Some("palette")
        } else {
            None
        }
    }

    fn subscriptions(&self) -> Vec<Subscription<Self::Message>> {
        if self.choreographer.is_transitioning() {
            vec![Subscription::Every {
                id: String::from("choreo_tick"),
                interval: Duration::from_millis(16),
                on_tick: Box::new(Present3dMsg::TickFrame),
            }]
        } else {
            Vec::new()
        }
    }

    fn view(&self, ctx: &ViewContext<'_>) -> Element {
        let effective_wf = self.wireframe || ctx.wireframe;
        let cockpit_w = 304.0_f32;
        let canvas_w = (ctx.viewport_w - cockpit_w - 38.0).max(320.0);
        let canvas_h = (ctx.viewport_h - 234.0).max(240.0);
        self.last_stage_dims.set((canvas_w, canvas_h));

        let stage_cmds = render_presentation_stage(
            &self.graph,
            &self.choreographer,
            &self.navigator.current,
            StageRenderParams {
                zoom: self.navigator.zoom_level,
                pointer_u: self.pointer_norm.0 * (canvas_w as f64),
                pointer_v: self.pointer_norm.1 * (canvas_h as f64),
                width: canvas_w,
                height: canvas_h,
                wireframe: effective_wf,
            },
        )
        .unwrap_or_default();

        let minimap_cmds = render_minimap_commands(
            &self.graph,
            &self.navigator.current,
            272.0,
            116.0,
            effective_wf,
        );

        let active_node = self.active_node();
        let active_title = active_node
            .map(|n| n.title.as_str())
            .unwrap_or("Unknown Node");
        let active_coord = active_node
            .map(|n| n.coord.lattice)
            .unwrap_or([0, 0, 0]);
        let motion_label = match self.choreographer.effective_profile() {
            MotionProfile::Full => "Motion: Full",
            MotionProfile::Reduce => "Motion: Reduce",
            MotionProfile::Still => "Motion: Still",
        };

        let header = row()
            .key("p3d_header")
            .width_pct(100.0)
            .pad_xy(12.0, 6.0)
            .gap(6.0)
            .wrap(true)
            .justify(JustifyMode::SpaceBetween)
            .align(AlignMode::Center)
            .bg([20, 26, 40, 255])
            .child(
                row()
                    .gap(6.0)
                    .wrap(true)
                    .align(AlignMode::Center)
                    .child(
                        text("Present3D")
                            .font_size(16.0)
                            .font_weight(700.0)
                            .text_color([240, 246, 255, 255]),
                    )
                    .child(
                        badge(format!(
                            "{active_title} [{},{},{}]",
                            active_coord[0], active_coord[1], active_coord[2]
                        ))
                        .key("active_slide_announcement")
                        .bg([28, 62, 132, 255])
                        .text_color([244, 248, 255, 255])
                        .aria_label(format!(
                            "Active Slide: {active_title} at [{},{},{}]",
                            active_coord[0], active_coord[1], active_coord[2]
                        )),
                    ),
            )
            .child(
                row()
                    .gap(6.0)
                    .wrap(true)
                    .child(button_secondary("Prev", "nav.prev").key("btn_prev"))
                    .child(button("Next", "nav.next").key("btn_next"))
                    .child(button_secondary("Branch", "nav.branch").key("btn_branch"))
                    .child(button_secondary("Drill", "nav.drill").key("btn_drill"))
                    .child(
                        button_secondary(
                            if self.choreographer.overview_mode {
                                "Focus"
                            } else {
                                "Overview"
                            },
                            "nav.overview",
                        )
                        .key("btn_overview"),
                    )
                    .child(
                        button_secondary(
                            if self.wireframe { "Solid" } else { "X-Ray" },
                            "view.wireframe",
                        )
                        .key("btn_wireframe"),
                    )
                    .child(
                        button_secondary(motion_label, "motion.cycle").key("btn_motion_cycle"),
                    )
                    .child(button("Cmd+K", "palette.toggle").key("btn_palette")),
            );

        let breadcrumbs_str = self
            .navigator
            .breadcrumbs
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>()
            .join(" > ");

        let breadcrumb_bar = row()
            .key("breadcrumb_bar")
            .width_px(canvas_w)
            .gap(10.0)
            .wrap(true)
            .align(AlignMode::Center)
            .child(
                text(format!("Path: {breadcrumbs_str}"))
                    .key("breadcrumbs_text")
                    .font_size(12.0)
                    .text_color([210, 224, 248, 255]),
            )
            .child(
                text(&self.status_banner)
                    .key("status_banner_text")
                    .font_size(12.0)
                    .text_color([168, 218, 255, 255]),
            );

        let stage_canvas_el = vector_canvas(stage_cmds)
            .key("stage_canvas")
            .width_px(canvas_w)
            .height_px(canvas_h)
            .aria_label(format!(
                "3D Presentation Stage — Active Slide: {active_title}"
            ))
            .aria_description(format!(
                "Coordinates [{},{},{}], Breadcrumbs: {breadcrumbs_str}",
                active_coord[0], active_coord[1], active_coord[2]
            ));

        let stage_footer = match active_node.map(|n| &n.payload) {
            Some(NodePayload::Narrative {
                headline, bullets, ..
            }) => {
                let mut c = card()
                    .key("stage_footer")
                    .width_px(canvas_w)
                    .pad(10.0)
                    .gap(4.0)
                    .child(
                        text(headline)
                            .font_size(14.0)
                            .font_weight(700.0)
                            .text_color([240, 246, 255, 255]),
                    );
                for (i, b) in bullets.iter().take(3).enumerate() {
                    c = c.child(
                        text(format!("• {b}"))
                            .key(format!("bullet_{i}"))
                            .font_size(12.0)
                            .text_color([216, 226, 245, 255]),
                    );
                }
                c
            }
            Some(NodePayload::EmbeddedScene {
                headline,
                scene_kind,
                param_name,
                param_min,
                param_max,
                param_value,
                ..
            }) => card()
                .key("stage_footer")
                .width_px(canvas_w)
                .pad(10.0)
                .gap(6.0)
                .child(
                    row()
                        .gap(8.0)
                        .wrap(true)
                        .align(AlignMode::Center)
                        .child(
                            text(format!("{headline} ({})", scene_kind.label()))
                                .font_size(13.0)
                                .font_weight(700.0)
                                .text_color([240, 246, 255, 255]),
                        )
                        .child(
                            badge(format!("{param_name}: {param_value:.2}"))
                                .key("embedded_param_badge")
                                .bg([28, 62, 132, 255])
                                .text_color([244, 248, 255, 255]),
                        ),
                )
                .child(
                    row()
                        .gap(8.0)
                        .wrap(true)
                        .align(AlignMode::Center)
                        .child(
                            slider(param_name, *param_value, *param_min, *param_max)
                                .key("embedded_scene_slider")
                                .width_px(240.0),
                        )
                        .child(
                            button_secondary("Scrub -", "scene.scrub.down")
                                .key("btn_scrub_down"),
                        )
                        .child(
                            button_secondary("Scrub +", "scene.scrub.up")
                                .key("btn_scrub_up"),
                        ),
                ),
            Some(NodePayload::EmbeddedWidget {
                headline, summary, ..
            }) => card()
                .key("stage_footer")
                .width_px(canvas_w)
                .pad(10.0)
                .gap(4.0)
                .child(
                    text(headline)
                        .font_size(14.0)
                        .font_weight(700.0)
                        .text_color([240, 246, 255, 255]),
                )
                .child(
                    text(summary)
                        .font_size(12.0)
                        .text_color([216, 226, 245, 255]),
                ),
            None => card().key("stage_footer").width_px(canvas_w).pad(8.0),
        };

        let stage_col = col()
            .key("stage_col")
            .grow(1.0)
            .gap(6.0)
            .child(breadcrumb_bar)
            .child(stage_canvas_el)
            .child(stage_footer);

        // Right cockpit panel
        let active_tab_idx = match self.inspector_tab {
            InspectorTab::Playback => 0,
            InspectorTab::Author => 1,
        };
        let tab_el = tabs(["Playback", "Author"], active_tab_idx).key("cockpit_tabs");

        let minimap_el = vector_canvas(minimap_cmds)
            .key("minimap_canvas")
            .width_px(272.0)
            .height_px(116.0)
            .aria_label("3D Constellation Minimap");

        let mut cockpit_inner = col().gap(8.0).child(tab_el);

        match self.inspector_tab {
            InspectorTab::Playback => {
                cockpit_inner = cockpit_inner.child(minimap_el);
                let notes = active_node
                    .map(|n| n.speaker_notes.as_str())
                    .unwrap_or("");
                cockpit_inner = cockpit_inner.child(
                    card()
                        .key("speaker_notes_card")
                        .pad(10.0)
                        .gap(4.0)
                        .child(
                            text("Speaker Notes")
                                .font_size(13.0)
                                .font_weight(700.0)
                                .text_color([240, 246, 255, 255]),
                        )
                        .child(
                            text(notes)
                                .key("speaker_notes_text")
                                .font_size(12.0)
                                .text_color([216, 226, 245, 255]),
                        ),
                );

                // Outgoing edge quick jumps
                let outgoing = self.graph.outgoing(&self.navigator.current);
                if !outgoing.is_empty() {
                    let mut edges_col = col().key("outgoing_edges").gap(4.0);
                    for (idx, e) in outgoing.iter().enumerate() {
                        edges_col = edges_col.child(
                            button_secondary(&e.label, format!("edge.jump.{}", e.to))
                                .key(format!("btn_edge_jump_{idx}")),
                        );
                    }
                    cockpit_inner = cockpit_inner.child(
                        card()
                            .key("edges_card")
                            .pad(10.0)
                            .gap(6.0)
                            .child(
                                text("3D Graph Transitions")
                                    .font_size(13.0)
                                    .font_weight(700.0)
                                    .text_color([240, 246, 255, 255]),
                            )
                            .child(edges_col),
                    );
                }

                // Live Embedded Widget Form during playback!
                if let Some(NodePayload::EmbeddedWidget { form, .. }) =
                    active_node.map(|n| &n.payload)
                {
                    let embedded_el = lower_form_to_element(
                        form,
                        None,
                        "embedded.apply",
                        "Apply Live Control",
                    );
                    cockpit_inner = cockpit_inner.child(
                        card()
                            .key("embedded_widget_card")
                            .pad(10.0)
                            .gap(6.0)
                            .child(
                                text("Live Embedded Controls")
                                    .font_size(13.0)
                                    .font_weight(700.0)
                                    .text_color([240, 246, 255, 255]),
                            )
                            .child(embedded_el),
                    );
                }
            }
            InspectorTab::Author => {
                let undo_row = row()
                    .gap(6.0)
                    .wrap(true)
                    .child(button_secondary("Undo (Ctrl+Z)", "author.undo").key("btn_undo"))
                    .child(button_secondary("Redo (Ctrl+Y)", "author.redo").key("btn_redo"));

                let author_actions = row()
                    .gap(6.0)
                    .wrap(true)
                    .child(
                        button("Add Node", "author.add_node")
                            .key("btn_author_add_node"),
                    )
                    .child(
                        button_secondary("Edit Active", "author.edit_node")
                            .key("btn_author_edit_node"),
                    )
                    .child(
                        button_secondary("Delete Node", "author.remove_node")
                            .key("btn_author_remove_node"),
                    )
                    .child(
                        button_secondary("Add Edge", "author.add_edge")
                            .key("btn_author_add_edge"),
                    )
                    .child(
                        button_secondary("Set Keyframe", "author.set_keyframe")
                            .key("btn_author_set_keyframe"),
                    );

                // Omit redundant submit button since `btn_author_add_node` is in `author_actions`.
                let author_form_el = lower_form_to_element(&self.author_form, None, "", "");

                cockpit_inner = cockpit_inner.child(
                    card()
                        .key("author_card")
                        .pad(10.0)
                        .gap(8.0)
                        .child(
                            text(format!(
                                "3D Graph Authoring (Nodes: {}, Edges: {})",
                                self.graph.nodes.len(),
                                self.graph.edges.len()
                            ))
                            .key("author_stats_text")
                            .font_size(13.0)
                            .font_weight(700.0)
                            .text_color([240, 246, 255, 255]),
                        )
                        .child(undo_row)
                        .child(author_actions)
                        .child(author_form_el),
                );
            }
        }

        let cockpit_panel = scroll_view()
            .key("cockpit_scroll")
            .width_px(cockpit_w)
            .height_px((ctx.viewport_h - 108.0).max(240.0))
            .pad(8.0)
            .child(cockpit_inner);

        let body = row()
            .key("p3d_body")
            .width_pct(100.0)
            .grow(1.0)
            .pad_xy(12.0, 6.0)
            .gap(10.0)
            .align(AlignMode::Start)
            .child(stage_col)
            .child(cockpit_panel);

        let modal_w = (ctx.viewport_w - 32.0).clamp(300.0, 480.0);
        let matches = self.commands.search(&self.palette_query, 5);
        let mut palette_list = col().key("palette_results").gap(6.0);
        for (item, _) in matches {
            let label = match &item.shortcut {
                Some(sc) => format!("[{}] {} ({sc})", item.category, item.label),
                None => format!("[{}] {}", item.category, item.label),
            };
            palette_list = palette_list.child(
                button_secondary(label, format!("cmd.exec.{}", item.id))
                    .key(format!("pal_cmd_{}", item.id)),
            );
        }

        let palette_modal_el = modal("Command Palette", self.palette_open, [6, 10, 18, 210])
            .key("palette_modal")
            .width_px(modal_w)
            .child(
                col()
                    .gap(8.0)
                    .child(
                        input(&self.palette_query, "Search presentation commands...")
                            .key("palette_search")
                            .aria_label("Command Palette Search"),
                    )
                    .child(palette_list)
                    .child(divider())
                    .child(
                        button_secondary("Close (Esc)", "palette.close").key("btn_palette_close"),
                    ),
            );

        col()
            .key("root")
            .width_pct(100.0)
            .height_pct(100.0)
            .pad(0.0)
            .gap(4.0)
            .child(header)
            .child(body)
            .child(palette_modal_el)
    }

    fn update(&mut self, msg: Self::Message, cmds: &mut CommandQueue<Self::Message>) {
        match msg {
            Present3dMsg::Next => {
                if let Some((to, kind)) =
                    self.pick_outgoing(&[EdgeKind::Next, EdgeKind::AxisStep, EdgeKind::Hyperlink])
                {
                    self.fly_to_node(to, kind, cmds);
                }
            }
            Present3dMsg::Prev => self.navigate_prev(cmds),
            Present3dMsg::Branch => {
                if let Some((to, kind)) =
                    self.pick_outgoing(&[EdgeKind::Branch, EdgeKind::Hyperlink])
                {
                    self.fly_to_node(to, kind, cmds);
                }
            }
            Present3dMsg::DrillDown => {
                if let Some((to, kind)) = self.pick_outgoing(&[EdgeKind::DrillDown]) {
                    self.fly_to_node(to, kind, cmds);
                }
            }
            Present3dMsg::Overview => self.toggle_overview(cmds),
            Present3dMsg::GoBack => self.navigate_prev(cmds),
            Present3dMsg::GoForward => {
                if let Some(next) = self.navigator.go_forward().cloned()
                    && let Some(node) = self.graph.node(&next)
                {
                    let pose = node.camera_pose;
                    let title = node.title.clone();
                    let _ = self.choreographer.fly_to(pose, false);
                    self.status_banner = format!("Forward: {title}");
                    cmds.set_title(format!("Present3D — {title}"));
                }
            }
            Present3dMsg::NavigateTo(target, kind) => self.fly_to_node(target, kind, cmds),
            Present3dMsg::StepChoreography(dt_s) => {
                if dt_s.is_finite() && dt_s >= 0.0 {
                    let _ = self.choreographer.step(dt_s);
                }
            }
            Present3dMsg::TickFrame(now_ms) => {
                let dt_s = match self.last_tick_ms {
                    Some(prev) if now_ms >= prev => {
                        ((now_ms - prev) as f64 / 1000.0).clamp(0.0, 0.1)
                    }
                    _ => 0.016,
                };
                self.last_tick_ms = Some(now_ms);
                let _ = self.choreographer.step(dt_s);
            }
            Present3dMsg::ToggleWireframe => {
                self.wireframe = !self.wireframe;
                cmds.set_wireframe(self.wireframe);
                self.status_banner = if self.wireframe {
                    String::from("X-Ray Wireframe Dissection Active")
                } else {
                    String::from("Solid Vector Mode Active")
                };
            }
            Present3dMsg::SetMotionProfile(profile) => {
                self.choreographer.set_motion_profile(profile, false);
                self.status_banner = format!("MotionProfile -> {}", profile.as_str());
            }
            Present3dMsg::CycleMotionProfile => {
                let next = match self.choreographer.clock.app_profile {
                    MotionProfile::Full => MotionProfile::Reduce,
                    MotionProfile::Reduce => MotionProfile::Still,
                    MotionProfile::Still => MotionProfile::Full,
                };
                self.choreographer.set_motion_profile(next, false);
                self.status_banner = format!("MotionProfile -> {}", next.as_str());
            }
            Present3dMsg::TogglePalette => {
                if self.palette_open {
                    self.close_palette(cmds);
                } else {
                    self.open_palette(1, "btn_palette");
                }
            }
            Present3dMsg::RunCommand(cmd_id) => self.run_command_id(&cmd_id, cmds),
            Present3dMsg::SetInspectorTab(tab) => {
                self.inspector_tab = tab;
            }
            Present3dMsg::ScrubEmbeddedParam(val) => {
                self.rebuild_active_embedded_scene(Some(val));
            }
            Present3dMsg::NudgeEmbeddedParam(delta) => {
                if let Some(NodePayload::EmbeddedScene { param_value, .. }) =
                    self.active_node().map(|n| &n.payload)
                {
                    let next = *param_value + delta;
                    self.rebuild_active_embedded_scene(Some(next));
                }
            }
            Present3dMsg::OrbitEmbeddedScene { dyaw, dpitch } => {
                if dyaw.is_finite() && dpitch.is_finite() {
                    let is_embedded = !self.choreographer.overview_mode
                        && matches!(
                            self.active_node().map(|n| &n.payload),
                            Some(NodePayload::EmbeddedScene { .. })
                        );
                    if is_embedded {
                        self.embedded_yaw_rad =
                            (self.embedded_yaw_rad + dyaw) % core::f64::consts::TAU;
                        self.embedded_pitch_rad =
                            (self.embedded_pitch_rad + dpitch).clamp(-1.25, 1.25);
                        self.rebuild_active_embedded_scene(None);
                    } else {
                        self.choreographer.orbit_stage_camera(-dyaw * 0.5, dpitch * 0.45);
                    }
                }
            }
            Present3dMsg::ZoomStage(factor) => {
                if factor.is_finite() && factor > 0.0 {
                    let z = (self.navigator.zoom_level * factor).clamp(0.4, 3.0);
                    let _ = self.navigator.set_zoom(z);
                    self.rebuild_active_embedded_scene(None);
                }
            }
            Present3dMsg::ResetStageView => {
                let _ = self.navigator.set_zoom(1.0);
                self.embedded_yaw_rad = 0.55;
                self.embedded_pitch_rad = 0.35;
                self.rebuild_active_embedded_scene(None);
                if let Some(n) = self.graph.node(&self.navigator.current) {
                    let _ = self.choreographer.fly_to(n.camera_pose, false);
                }
            }
            Present3dMsg::AuthorAddNode => self.execute_author_add_node(),
            Present3dMsg::AuthorEditActiveNode => self.execute_author_edit_active(),
            Present3dMsg::AuthorRemoveActiveNode => self.execute_author_remove_active(cmds),
            Present3dMsg::AuthorAddEdge => self.execute_author_add_edge(),
            Present3dMsg::AuthorRemoveEdge => self.execute_author_remove_edge(),
            Present3dMsg::AuthorSetKeyframe => self.execute_author_set_keyframe(),
            Present3dMsg::UndoAuthor => {
                if self.graph.undo().unwrap_or(false) {
                    let sg = self.graph.to_spatial_graph();
                    self.navigator.prune_missing(&sg);
                    if let Some(n) = self.graph.node(&self.navigator.current) {
                        let _ = self.choreographer.fly_to(n.camera_pose, false);
                    }
                    self.status_banner = String::from("Undid last graph edit");
                }
            }
            Present3dMsg::RedoAuthor => {
                if self.graph.redo().unwrap_or(false) {
                    let sg = self.graph.to_spatial_graph();
                    self.navigator.prune_missing(&sg);
                    self.status_banner = String::from("Redid graph edit");
                }
            }
        }
    }

    fn on_ui_event_with_tree(
        &mut self,
        event: UiEvent,
        tree: &UiTree,
        cmds: &mut CommandQueue<Self::Message>,
    ) {
        match event {
            UiEvent::Click { node_id, action_id } => match action_id.as_str() {
                "nav.next" => cmds.emit(Present3dMsg::Next),
                "nav.prev" => cmds.emit(Present3dMsg::Prev),
                "nav.branch" => cmds.emit(Present3dMsg::Branch),
                "nav.drill" => cmds.emit(Present3dMsg::DrillDown),
                "nav.overview" => cmds.emit(Present3dMsg::Overview),
                "view.wireframe" => cmds.emit(Present3dMsg::ToggleWireframe),
                "motion.cycle" => cmds.emit(Present3dMsg::CycleMotionProfile),
                "palette.toggle" => {
                    if self.palette_open {
                        self.close_palette(cmds);
                    } else {
                        let key = tree.key_of(node_id).unwrap_or("btn_palette").to_string();
                        self.open_palette(node_id, key);
                    }
                }
                "palette.close" => self.close_palette(cmds),
                "scene.scrub.down" => cmds.emit(Present3dMsg::NudgeEmbeddedParam(-0.4)),
                "scene.scrub.up" => cmds.emit(Present3dMsg::NudgeEmbeddedParam(0.4)),
                "author.add_node" => cmds.emit(Present3dMsg::AuthorAddNode),
                "author.edit_node" => cmds.emit(Present3dMsg::AuthorEditActiveNode),
                "author.remove_node" => cmds.emit(Present3dMsg::AuthorRemoveActiveNode),
                "author.add_edge" => cmds.emit(Present3dMsg::AuthorAddEdge),
                "author.remove_edge" => cmds.emit(Present3dMsg::AuthorRemoveEdge),
                "author.set_keyframe" => cmds.emit(Present3dMsg::AuthorSetKeyframe),
                "author.undo" => cmds.emit(Present3dMsg::UndoAuthor),
                "author.redo" => cmds.emit(Present3dMsg::RedoAuthor),
                "embedded.apply" => {
                    if let Some(node) = self.graph.node_mut(&self.navigator.current)
                        && let NodePayload::EmbeddedWidget { form, summary, .. } = &mut node.payload
                    {
                        let valid = form.validate_all();
                        *summary = if valid {
                            String::from("Live widget state applied & validated")
                        } else {
                            String::from("Live widget validation errors present")
                        };
                    }
                }
                other if other.starts_with("edge.jump.") => {
                    let target = other.trim_start_matches("edge.jump.");
                    let kind = self
                        .graph
                        .outgoing(&self.navigator.current)
                        .into_iter()
                        .find(|e| e.to.as_str() == target)
                        .map(|e| e.kind)
                        .unwrap_or(EdgeKind::Hyperlink);
                    cmds.emit(Present3dMsg::NavigateTo(SpatialNodeId::new(target), kind));
                }
                other if other.starts_with("cmd.exec.") => {
                    let cmd = other.trim_start_matches("cmd.exec.");
                    cmds.emit(Present3dMsg::RunCommand(cmd.to_string()));
                }
                _ => {}
            },
            UiEvent::TabChanged { node_id, index, .. } => {
                if tree.key_of(node_id) == Some("cockpit_tabs") {
                    let tab = if index == 1 {
                        InspectorTab::Author
                    } else {
                        InspectorTab::Playback
                    };
                    cmds.emit(Present3dMsg::SetInspectorTab(tab));
                }
            }
            UiEvent::KeyShortcut { command_id } => {
                // Modal scope isolation: when Command Palette is open, NEVER leak navigation shortcuts!
                if self.palette_open {
                    match command_id.as_str() {
                        "palette.toggle" | "modal.escape" => self.close_palette(cmds),
                        _ => {}
                    }
                    return;
                }
                match command_id.as_str() {
                    "palette.toggle" => {
                        let (ret_id, ret_key) = tree
                            .focused_node
                            .and_then(|fid| tree.key_of(fid).map(|k| (fid, k.to_string())))
                            .or_else(|| {
                                tree.find_by_key("btn_palette")
                                    .map(|id| (id, String::from("btn_palette")))
                            })
                            .unwrap_or((1, String::from("btn_palette")));
                        self.open_palette(ret_id, ret_key);
                    }
                    "modal.escape" if self.choreographer.overview_mode => {
                        cmds.emit(Present3dMsg::Overview);
                    }
                    "modal.escape" => {}
                    other => cmds.emit(Present3dMsg::RunCommand(other.to_string())),
                }
            }
            UiEvent::ModalClosed { .. } => self.close_palette(cmds),
            UiEvent::CanvasPointerDown {
                node_id,
                rel_x,
                rel_y,
            } => {
                if !rel_x.is_finite() || !rel_y.is_finite() {
                    return;
                }
                match tree.key_of(node_id) {
                    Some("minimap_canvas") => {
                        if let Some(target) = pick_minimap_node(&self.graph, 272.0, 116.0, rel_x, rel_y) {
                            cmds.emit(Present3dMsg::NavigateTo(target, EdgeKind::Hyperlink));
                        }
                    }
                    Some("stage_canvas") => {
                        self.pointer_norm = (rel_x - 0.5, rel_y - 0.5);
                        self.last_drag_norm = Some((rel_x, rel_y));
                        let (sw, sh) = self.last_stage_dims.get();
                        if let Some(hit) = pick_stage_node(
                            &self.graph,
                            &self.choreographer,
                            self.navigator.zoom_level,
                            sw,
                            sh,
                            rel_x,
                            rel_y,
                        ) && (self.choreographer.overview_mode || hit != self.navigator.current)
                        {
                            cmds.emit(Present3dMsg::NavigateTo(hit, EdgeKind::Hyperlink));
                        }
                    }
                    _ => {}
                }
            }
            UiEvent::CanvasPointerDrag {
                node_id,
                rel_x,
                rel_y,
            } => {
                if rel_x.is_finite()
                    && rel_y.is_finite()
                    && tree.key_of(node_id) == Some("stage_canvas")
                {
                    let (px, py) = self.last_drag_norm.unwrap_or((0.5, 0.5));
                    let dx = rel_x - px;
                    let dy = rel_y - py;
                    self.last_drag_norm = Some((rel_x, rel_y));
                    self.pointer_norm = (rel_x - 0.5, rel_y - 0.5);
                    cmds.emit(Present3dMsg::OrbitEmbeddedScene {
                        dyaw: dx * 3.0,
                        dpitch: dy * 2.0,
                    });
                }
            }
            UiEvent::CanvasPointerUp { .. } => {
                self.last_drag_norm = None;
            }
            UiEvent::CanvasWheel {
                node_id, delta_y, ..
            } => {
                if delta_y.is_finite() && tree.key_of(node_id) == Some("stage_canvas") {
                    let factor = (1.0 - (delta_y as f64) * 0.002).clamp(0.6, 1.8);
                    cmds.emit(Present3dMsg::ZoomStage(factor));
                }
            }
            UiEvent::TextChanged { node_id, value } => {
                if let Some(key) = tree.key_of(node_id) {
                    if key == "palette_search" {
                        self.palette_query = value;
                    } else if let Some(fid) = key.strip_prefix("field_") {
                        if fid.starts_with("author_") {
                            let _ = self.author_form.set_value(fid, FieldValue::Text(value));
                        } else if let Some(node) = self.graph.node_mut(&self.navigator.current)
                            && let NodePayload::EmbeddedWidget { form, .. } = &mut node.payload
                        {
                            let _ = form.set_value(fid, FieldValue::Text(value));
                        }
                    }
                }
            }
            UiEvent::NumberChanged { node_id, value }
            | UiEvent::SliderChanged { node_id, value } => {
                if let Some(key) = tree.key_of(node_id) {
                    if key == "embedded_scene_slider" {
                        cmds.emit(Present3dMsg::ScrubEmbeddedParam(value));
                    } else if let Some(fid) = key.strip_prefix("field_") {
                        if fid.starts_with("author_") {
                            let _ = self.author_form.set_value(fid, FieldValue::Number(value));
                        } else if let Some(node) = self.graph.node_mut(&self.navigator.current)
                            && let NodePayload::EmbeddedWidget { form, .. } = &mut node.payload
                        {
                            let _ = form.set_value(fid, FieldValue::Number(value));
                        }
                    }
                }
            }
            UiEvent::Toggle { node_id, checked } => {
                if let Some(key) = tree.key_of(node_id)
                    && let Some(fid) = key.strip_prefix("field_")
                {
                    if fid.starts_with("author_") {
                        let _ = self.author_form.set_value(fid, FieldValue::Bool(checked));
                    } else if let Some(node) = self.graph.node_mut(&self.navigator.current)
                        && let NodePayload::EmbeddedWidget { form, .. } = &mut node.payload
                    {
                        let _ = form.set_value(fid, FieldValue::Bool(checked));
                    }
                }
            }
            UiEvent::RadioSelected { node_id, index, .. }
            | UiEvent::SelectChanged { node_id, index, .. } => {
                if let Some(key) = tree.key_of(node_id)
                    && let Some(fid) = key.strip_prefix("field_")
                {
                    if fid.starts_with("author_") {
                        let _ = self
                            .author_form
                            .set_value(fid, FieldValue::OptionIndex(Some(index)));
                    } else if let Some(node) = self.graph.node_mut(&self.navigator.current)
                        && let NodePayload::EmbeddedWidget { form, .. } = &mut node.payload
                    {
                        let _ = form.set_value(fid, FieldValue::OptionIndex(Some(index)));
                    }
                }
            }
            _ => {}
        }
    }
}

fn build_author_form() -> Result<FormModel, vux_semantic::SemError> {
    FormModel::new(vec![
        FieldSpec::new(
            "author_node_id",
            "Node ID",
            SemanticFieldKind::Text,
            FieldValue::Text(String::from("authored_node")),
        )
        .rule(ValidationRule::Required),
        FieldSpec::new(
            "author_title",
            "Node Title",
            SemanticFieldKind::Text,
            FieldValue::Text(String::from("Authored 3D Slide")),
        )
        .rule(ValidationRule::Required),
        FieldSpec::new(
            "author_notes",
            "Speaker Notes",
            SemanticFieldKind::Text,
            FieldValue::Text(String::from("Runtime authored 3D node notes.")),
        ),
        FieldSpec::new(
            "author_from",
            "Link From Node",
            SemanticFieldKind::Text,
            FieldValue::Text(String::from("semantic_core")),
        ),
        FieldSpec::new(
            "author_lat_x",
            "Lattice X",
            SemanticFieldKind::Numeric {
                min: -8.0,
                max: 8.0,
                step: 1.0,
            },
            FieldValue::Number(1.0),
        ),
        FieldSpec::new(
            "author_lat_y",
            "Lattice Y",
            SemanticFieldKind::Numeric {
                min: -8.0,
                max: 8.0,
                step: 1.0,
            },
            FieldValue::Number(2.0),
        ),
        FieldSpec::new(
            "author_lat_z",
            "Lattice Z",
            SemanticFieldKind::Numeric {
                min: -8.0,
                max: 8.0,
                step: 1.0,
            },
            FieldValue::Number(0.0),
        ),
        FieldSpec::new(
            "author_cam_z",
            "Camera Z Offset",
            SemanticFieldKind::Numeric {
                min: 1.5,
                max: 16.0,
                step: 0.5,
            },
            FieldValue::Number(4.5),
        ),
        FieldSpec::new(
            "author_payload_kind",
            "Payload Type",
            SemanticFieldKind::DropdownChoice {
                options: vec![
                    String::from("Narrative"),
                    String::from("Live 3D"),
                    String::from("Widget"),
                ],
            },
            FieldValue::OptionIndex(Some(0)),
        ),
        FieldSpec::new(
            "author_edge_kind",
            "Edge Kind",
            SemanticFieldKind::DropdownChoice {
                options: vec![
                    String::from("Next"),
                    String::from("Branch"),
                    String::from("Drill"),
                    String::from("Link"),
                ],
            },
            FieldValue::OptionIndex(Some(1)),
        ),
    ])
}
