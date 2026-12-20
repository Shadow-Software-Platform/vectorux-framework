//! Domain 2 Interactive 3D Visualization Cockpit (`VuxApp`) (`VUX-SPEC-11` §4.2).
//!
//! Integrates:
//! - View Mode Switcher (`MathPlot`, `BigData`, `Telemetry`)
//! - Interactive 3D orbit & zoom (`CanvasPointerDown`, `CanvasPointerDrag`, `CanvasWheel`, `+`/`-`/Reset)
//! - Live `vux_semantic::forms::FormModel` parameter inspector (`lower_form_to_element`)
//! - Dual rendering: CPU `VectorCanvas` (`project_scene_to_vector_canvas`) + GPU `SplatViewport`
//!   (`lower_to_splat_viewport` with `DataFieldAdditive`/`DataFieldOit`)
//! - `RenderMode::Wireframe` toggle (`Primary+W`), `Primary+K` `CommandRegistry`, `Subscription::Every`

use std::cell::RefCell;
use std::time::Duration;

use vux_math::det_f64::sincos_f64;
use vux_math::splat::SplatRenderMode;
use vux_math::{Camera3D, MotionProfile, Vec3};
use vux_runtime::builder::{
    Element, badge, button, button_secondary, card, col, divider, input, modal, row, scroll_view,
    text, vector_canvas, vector_chart,
};
use vux_runtime::keymap::{KeyChord, KeyCode, KeyMap};
use vux_runtime::scene::{
    AlignMode, JustifyMode, UiEvent, UiNodeId, UiTree, VectorChartKind, VectorDrawCmd,
};
use vux_runtime::theme::Theme;
use vux_runtime::{CommandQueue, Subscription, ViewContext, VuxApp};
use vux_semantic::dataviz::{Analytical3DScene, CameraBasis, project_scene_to_vector_canvas};
use vux_semantic::forms::{FieldSpec, FieldValue, FormModel, SemanticFieldKind, lower_form_to_element};
use vux_semantic::gate::{verify_semantic_dataviz, verify_semantic_form, verify_semantic_motion};
use vux_semantic::navigation::{
    CommandItem, CommandRegistry, FocusTrapFrame, FocusTrapStack, NavigatorState, SpatialGraph,
};
use vux_semantic::{
    ChoreographyClock, EdgeKind, NavigationEdge, PerceptualFocusRig, SemanticCoord, SpatialNode,
};

use crate::bigdata::{BigDataChartKind, BigDataPipeline};
use crate::math_plot::{MathPlotConfig, MathPlotDiagnostics, MathPlotKind, build_math_plot_scene};
use crate::telemetry::{TelemetrySample, TelemetryStreamModel};

/// Active Domain-2 visualization mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Viz3dMode {
    #[default]
    MathPlot,
    BigData,
    Telemetry,
}

impl Viz3dMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::MathPlot => "Math Plot",
            Self::BigData => "Big Data (VUXB)",
            Self::Telemetry => "Live Telemetry",
        }
    }
}

/// Typed messages driving [`Viz3dApp`].
#[derive(Debug, Clone)]
pub enum Viz3dMsg {
    SetMode(Viz3dMode),
    SetMathKind(MathPlotKind),
    SetBigDataChart(BigDataChartKind),
    ToggleWireframe,
    ToggleSplatMode,
    ZoomIn,
    ZoomOut,
    ResetCamera,
    OrbitDelta { dyaw: f64, dpitch: f64 },
    TickTelemetry(u64),
    IngestTelemetrySample(TelemetrySample),
    CycleMotionProfile,
    TogglePalette,
    RunCommand(String),
    ApplyInspector,
}

/// Interactive 3D Visualization Workbench implementing [`VuxApp`].
pub struct Viz3dApp {
    pub mode: Viz3dMode,
    pub math_cfg: MathPlotConfig,
    pub math_diag: MathPlotDiagnostics,
    pub bigdata: BigDataPipeline,
    pub bigdata_chart: BigDataChartKind,
    pub splat_mode: SplatRenderMode,
    pub geodesic_angle: f64,
    pub show_splats: bool,
    pub telemetry: TelemetryStreamModel,
    pub yaw_rad: f64,
    pub pitch_rad: f64,
    pub distance: f64,
    pub wireframe: bool,
    pub clock: ChoreographyClock,
    pub focus_rig: PerceptualFocusRig,
    pub navigator: NavigatorState,
    pub commands: CommandRegistry,
    pub palette_open: bool,
    pub palette_query: String,
    pub focus_traps: FocusTrapStack,
    pub last_restored_focus_key: Option<String>,
    pub selected_entity: Option<String>,
    pub inspector_form: FormModel,
    pub last_drag_norm: Option<(f64, f64)>,
    pub cached_scene: Analytical3DScene,
    cached_projection: RefCell<(f32, f32, bool, Vec<VectorDrawCmd>)>,
}

impl Default for Viz3dApp {
    fn default() -> Self {
        Self::new_with_dataset_size(12_000)
    }
}

impl Viz3dApp {
    /// Constructs a [`Viz3dApp`] ingesting `bigdata_records` (e.g. `10_000..=50_000`) into `VUXB`.
    pub fn new_with_dataset_size(bigdata_records: usize) -> Self {
        let bigdata = BigDataPipeline::generate_and_ingest(bigdata_records.max(100), 6, 1337)
            .expect("canonical bigdata ingest must succeed");
        let telemetry = TelemetryStreamModel::new(48, 65.0).expect("telemetry model init");
        let math_cfg = MathPlotConfig::default();

        let mut commands = CommandRegistry::new();
        for (id, label, cat, shortcut) in [
            ("mode.math", "Switch to Math 3D Plotter", "Mode", None),
            ("mode.bigdata", "Switch to Big Data VUXB + Splats", "Mode", None),
            ("mode.telemetry", "Switch to Live 3D Telemetry", "Mode", None),
            ("view.wireframe", "Toggle Wireframe Inspection", "View", Some("Ctrl+W")),
            ("view.splat_mode", "Toggle Splat Additive / OIT", "View", None),
            ("cam.zoom_in", "Camera Zoom In", "Camera", None),
            ("cam.zoom_out", "Camera Zoom Out", "Camera", None),
            ("cam.reset", "Camera Reset Orbit & Zoom", "Camera", None),
            ("motion.cycle", "Cycle Motion Profile (Full / Reduce / Still)", "Accessibility", None),
        ] {
            commands.register(CommandItem {
                id: String::from(id),
                label: String::from(label),
                category: String::from(cat),
                shortcut: shortcut.map(String::from),
            });
        }

        let inspector_form = build_inspector_form().expect("inspector form valid");
        let navigator = NavigatorState::new("math_plot", 1.0).expect("navigator init");

        let mut app = Self {
            mode: Viz3dMode::MathPlot,
            math_cfg,
            math_diag: MathPlotDiagnostics::default(),
            bigdata,
            bigdata_chart: BigDataChartKind::Scatter3D,
            splat_mode: SplatRenderMode::DataFieldAdditive,
            geodesic_angle: 0.0,
            show_splats: true,
            telemetry,
            yaw_rad: 0.65,
            pitch_rad: 0.42,
            distance: 6.2,
            wireframe: false,
            clock: ChoreographyClock::new(MotionProfile::Full, false),
            focus_rig: PerceptualFocusRig::default(),
            navigator,
            commands,
            palette_open: false,
            palette_query: String::new(),
            focus_traps: FocusTrapStack::new(),
            last_restored_focus_key: None,
            selected_entity: None,
            inspector_form,
            last_drag_norm: None,
            cached_scene: Analytical3DScene::default(),
            cached_projection: RefCell::new((0.0, 0.0, false, Vec::new())),
        };
        app.refresh_scene();
        app
    }

    pub fn active_camera3d(&self) -> Camera3D {
        let pitch = self.pitch_rad.clamp(-1.32, 1.32);
        let (sp, cp) = sincos_f64(pitch);
        let (sy, cy) = sincos_f64(self.yaw_rad);
        let r = self.distance.clamp(2.2, 24.0);
        let eye = Vec3::new(r * cp * sy, r * sp, r * cp * cy);
        Camera3D {
            eye,
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
            z_near: 0.1,
            z_far: 200.0,
            zoom: self.navigator.zoom_level.clamp(0.25, 6.0),
            orthographic: false,
        }
    }

    /// Rebuilds the active `Analytical3DScene` for the current mode, camera, and inspector params.
    pub fn refresh_scene(&mut self) {
        let cam = self.active_camera3d();
        match self.mode {
            Viz3dMode::MathPlot => {
                if let Ok(out) = build_math_plot_scene(&self.math_cfg, cam) {
                    self.cached_scene = out.scene;
                    self.math_diag = out.diagnostics;
                }
            }
            Viz3dMode::BigData => {
                if let Ok(scene) = self.bigdata.build_scene(
                    self.bigdata_chart,
                    cam,
                    self.geodesic_angle,
                    480,
                ) {
                    self.cached_scene = scene;
                }
            }
            Viz3dMode::Telemetry => {
                if let Ok(scene) = self.telemetry.build_scene(cam) {
                    self.cached_scene = scene;
                }
            }
        }
        // Invalidate cached 2D projection so next view() re-projects cleanly.
        self.cached_projection.borrow_mut().0 = 0.0;
    }

    /// Fast O(1) camera update when only orbit/zoom changes (avoids rebuilding static 3D BSP).
    pub fn refresh_camera_only(&mut self) {
        self.cached_scene.camera = self.active_camera3d();
        self.cached_projection.borrow_mut().0 = 0.0;
    }

    fn project_for_viewport(&self, canvas_w: f32, canvas_h: f32, wireframe: bool) -> Vec<VectorDrawCmd> {
        let w = canvas_w.max(120.0);
        let h = canvas_h.max(120.0);
        let mut cache = self.cached_projection.borrow_mut();
        if (cache.0 - w).abs() < 0.5 && (cache.1 - h).abs() < 0.5 && cache.2 == wireframe {
            return cache.3.clone();
        }
        let cmds = project_scene_to_vector_canvas(&self.cached_scene, w, h, wireframe)
            .unwrap_or_default();
        *cache = (w, h, wireframe, cmds.clone());
        cmds
    }

    fn restore_focus_frame(
        &mut self,
        frame: Option<FocusTrapFrame>,
        cmds: &mut CommandQueue<Viz3dMsg>,
    ) {
        if let Some(f) = frame {
            let key = f
                .return_focus_key
                .unwrap_or_else(|| String::from("btn_palette"));
            self.last_restored_focus_key = Some(key.clone());
            cmds.set_focus_key(key);
        }
    }

    fn close_palette(&mut self, cmds: &mut CommandQueue<Viz3dMsg>) {
        self.palette_open = false;
        let frame = self.focus_traps.pop_trap();
        self.restore_focus_frame(frame, cmds);
    }

    fn open_palette(&mut self, return_focus_id: UiNodeId, return_focus_key: impl Into<String>) {
        self.palette_open = true;
        self.palette_query.clear();
        self.focus_traps
            .push_trap_with_key("palette_modal", return_focus_id, return_focus_key);
    }

    fn pick_entity_at_canvas(&mut self, rel_x: f64, rel_y: f64) {
        let (cw, ch) = {
            let c = self.cached_projection.borrow();
            (c.0.max(320.0) as f64, c.1.max(240.0) as f64)
        };
        let Ok(basis) = CameraBasis::from_camera(&self.cached_scene.camera, cw, ch) else {
            return;
        };
        let px = rel_x * cw;
        let py = rel_y * ch;
        match self.mode {
            Viz3dMode::Telemetry => {
                let candidates: Vec<(String, Vec3, f64)> = self
                    .telemetry
                    .nodes
                    .iter()
                    .map(|n| {
                        (
                            format!(
                                "{} ({:.1} ms, {})",
                                n.label,
                                n.latency_ms,
                                n.severity.label()
                            ),
                            n.pos,
                            24.0,
                        )
                    })
                    .collect();
                if let Some(hit) = basis.pick_nearest_screen(px, py, &candidates) {
                    self.selected_entity = Some(hit);
                }
            }
            Viz3dMode::BigData => {
                let candidates: Vec<(String, Vec3, f64)> = self
                    .cached_scene
                    .cluster_landmarks
                    .iter()
                    .map(|lm| {
                        (
                            format!("{} ({} recs)", lm.label, lm.sample_count),
                            Vec3::new(lm.centroid[0], lm.centroid[1], lm.centroid[2]),
                            28.0,
                        )
                    })
                    .collect();
                if let Some(hit) = basis.pick_nearest_screen(px, py, &candidates) {
                    self.selected_entity = Some(hit);
                }
            }
            Viz3dMode::MathPlot => {}
        }
    }

    /// Runs the shared `vux_semantic::gate` checks against the active scene, inspector form, and motion rig.
    pub fn run_semantic_gate_audit(&self, canvas_w: f32, canvas_h: f32) -> bool {
        let dv = verify_semantic_dataviz(&self.cached_scene, canvas_w, canvas_h);
        let fm = verify_semantic_form(&self.inspector_form, None);
        let mo = verify_semantic_motion(
            &self.focus_rig,
            None,
            self.clock.parallax_scale(),
            self.clock.ua_prefers_reduced,
        );
        dv.passed && fm.passed && mo.passed
    }

    /// Builds a 3-node `SpatialGraph` representing the 3 visualization modes for shared navigation contract checks.
    pub fn mode_spatial_graph(&self) -> SpatialGraph {
        let mut g = SpatialGraph::new(2, "math_plot");
        g.nodes = vec![
            SpatialNode {
                id: "math_plot".into(),
                title: String::from("Math Plot"),
                coord: SemanticCoord::new([0, 0, 0], Vec3::ZERO, vec![]).expect("coord"),
                motion_override: None,
            },
            SpatialNode {
                id: "big_data".into(),
                title: String::from("Big Data"),
                coord: SemanticCoord::new([1, 0, 0], Vec3::new(4.0, 0.0, 0.0), vec![]).expect("coord"),
                motion_override: None,
            },
            SpatialNode {
                id: "telemetry".into(),
                title: String::from("Telemetry"),
                coord: SemanticCoord::new([1, 1, 0], Vec3::new(4.0, 3.0, 0.0), vec![]).expect("coord"),
                motion_override: None,
            },
        ];
        g.edges = vec![
            NavigationEdge {
                from: "math_plot".into(),
                to: "big_data".into(),
                kind: EdgeKind::Next,
                label: String::from("Next"),
            },
            NavigationEdge {
                from: "big_data".into(),
                to: "telemetry".into(),
                kind: EdgeKind::AxisStep,
                label: String::from("Stream"),
            },
        ];
        g
    }

    fn sync_inspector_to_params(&mut self) {
        if let Some(FieldValue::Number(amp)) = self.inspector_form.get("amplitude").map(|s| &s.value) {
            self.math_cfg.amplitude = amp.clamp(0.1, 4.0);
        }
        if let Some(FieldValue::Number(freq)) = self.inspector_form.get("frequency").map(|s| &s.value) {
            self.math_cfg.frequency = freq.clamp(0.2, 6.0);
        }
        if let Some(FieldValue::Number(iso)) = self.inspector_form.get("iso_level").map(|s| &s.value) {
            self.math_cfg.iso_level = iso.clamp(-1.0, 1.0);
        }
        if let Some(FieldValue::Number(ang)) = self.inspector_form.get("stiefel_angle").map(|s| &s.value) {
            self.geodesic_angle = ang.clamp(0.0, core::f64::consts::TAU);
        }
        if let Some(FieldValue::Number(th)) = self.inspector_form.get("alert_threshold").map(|s| &s.value) {
            let _ = self.telemetry.set_alert_threshold(*th);
        }
        if let Some(FieldValue::Bool(sp)) = self.inspector_form.get("show_splats").map(|s| &s.value) {
            self.show_splats = *sp;
        }
        self.refresh_scene();
    }

    fn execute_command(&mut self, cmd_id: &str, cmds: &mut CommandQueue<Viz3dMsg>) {
        match cmd_id {
            "mode.math" => cmds.emit(Viz3dMsg::SetMode(Viz3dMode::MathPlot)),
            "mode.bigdata" => cmds.emit(Viz3dMsg::SetMode(Viz3dMode::BigData)),
            "mode.telemetry" => cmds.emit(Viz3dMsg::SetMode(Viz3dMode::Telemetry)),
            "view.wireframe" => cmds.emit(Viz3dMsg::ToggleWireframe),
            "view.splat_mode" => cmds.emit(Viz3dMsg::ToggleSplatMode),
            "cam.zoom_in" => cmds.emit(Viz3dMsg::ZoomIn),
            "cam.zoom_out" => cmds.emit(Viz3dMsg::ZoomOut),
            "cam.reset" => cmds.emit(Viz3dMsg::ResetCamera),
            "motion.cycle" => cmds.emit(Viz3dMsg::CycleMotionProfile),
            _ => {}
        }
        self.close_palette(cmds);
    }
}

impl VuxApp for Viz3dApp {
    type Message = Viz3dMsg;

    fn theme(&self) -> Theme {
        Theme::obsidian()
    }

    fn keymap(&self) -> KeyMap {
        let mut km = KeyMap::new();
        km.bind(KeyChord::primary('k'), "palette.toggle");
        km.bind(KeyChord::primary('w'), "view.wireframe");
        km.bind(KeyChord::named(KeyCode::Escape), "modal.escape");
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
        if self.mode == Viz3dMode::Telemetry {
            vec![Subscription::Every {
                id: String::from("telemetry_tick"),
                interval: Duration::from_millis(100),
                on_tick: Box::new(Viz3dMsg::TickTelemetry),
            }]
        } else {
            Vec::new()
        }
    }

    fn view(&self, ctx: &ViewContext<'_>) -> Element {
        let effective_wf = self.wireframe || ctx.wireframe;
        let inspector_w = 286.0_f32;
        let canvas_w = (ctx.viewport_w - inspector_w - 36.0).max(320.0);
        let splat_reserved = if self.mode == Viz3dMode::BigData && self.show_splats {
            188.0
        } else if self.mode == Viz3dMode::Telemetry {
            132.0
        } else {
            0.0
        };
        let canvas_h = (ctx.viewport_h - 148.0 - splat_reserved).max(240.0);
        let cmds = self.project_for_viewport(canvas_w, canvas_h, effective_wf);

        let header = row()
            .key("viz_header")
            .width_pct(100.0)
            .pad_xy(12.0, 8.0)
            .gap(8.0)
            .wrap(true)
            .justify(JustifyMode::SpaceBetween)
            .align(AlignMode::Center)
            .bg([20, 26, 40, 255])
            .child(
                row()
                    .gap(6.0)
                    .wrap(true)
                    .child(text("VectorUX 3D Viz").font_size(17.0).font_weight(700.0))
                    .child(
                        badge(self.mode.label())
                            .key("mode_badge")
                            .bg([30, 62, 128, 255])
                            .text_color([242, 246, 255, 255]),
                    )
                    .child(
                        button_secondary("Math", "mode.math")
                            .key("btn_mode_math")
                            .aria_label("Math Plot Mode"),
                    )
                    .child(
                        button_secondary("BigData", "mode.bigdata")
                            .key("btn_mode_bigdata")
                            .aria_label("Big Data Mode"),
                    )
                    .child(
                        button_secondary("Telemetry", "mode.telemetry")
                            .key("btn_mode_telemetry")
                            .aria_label("Telemetry Mode"),
                    ),
            )
            .child(
                row()
                    .gap(6.0)
                    .wrap(true)
                    .child(
                        button_secondary("+", "cam.zoom_in")
                            .key("btn_zoom_in")
                            .aria_label("Zoom In"),
                    )
                    .child(
                        button_secondary("-", "cam.zoom_out")
                            .key("btn_zoom_out")
                            .aria_label("Zoom Out"),
                    )
                    .child(
                        button_secondary("Reset", "cam.reset")
                            .key("btn_reset_cam")
                            .aria_label("Reset Camera"),
                    )
                    .child(
                        button_secondary(
                            if self.wireframe { "Solid" } else { "Wireframe" },
                            "view.wireframe",
                        )
                        .key("btn_wireframe"),
                    )
                    .child(button("Cmd+K", "palette.toggle").key("btn_palette")),
            );

        let sub_toolbar = match self.mode {
            Viz3dMode::MathPlot => {
                let mut r = row().key("sub_toolbar").gap(6.0).wrap(true);
                for (idx, mk) in MathPlotKind::ALL.iter().enumerate() {
                    r = r.child(
                        button_secondary(mk.label(), format!("math.kind.{idx}"))
                            .key(format!("btn_math_kind_{idx}")),
                    );
                }
                r
            }
            Viz3dMode::BigData => {
                let mut r = row().key("sub_toolbar").gap(6.0).wrap(true);
                for (idx, bk) in BigDataChartKind::ALL.iter().enumerate() {
                    r = r.child(
                        button_secondary(bk.label(), format!("bigdata.kind.{idx}"))
                            .key(format!("btn_bd_kind_{idx}")),
                    );
                }
                r.child(
                    button_secondary(
                        format!("Splat: {}", self.splat_mode.as_str()),
                        "view.splat_mode",
                    )
                    .key("btn_splat_mode"),
                )
            }
            Viz3dMode::Telemetry => {
                let (opt, sub, crit) = self.telemetry.alert_counts();
                let latest = self.telemetry.latest_sample();
                let p99 = latest.map(|s| s.p99_latency_ms).unwrap_or(0.0);
                let rps = latest.map(|s| s.throughput_rps).unwrap_or(0.0);
                row()
                    .key("sub_toolbar")
                    .gap(10.0)
                    .wrap(true)
                    .child(
                        badge(format!("Optimal: {opt} | Warn: {sub} | Crit: {crit}"))
                            .key("tel_alert_badge")
                            .bg([30, 62, 128, 255])
                            .text_color([242, 246, 255, 255]),
                    )
                    .child(
                        text(format!("p99: {p99:.1} ms | Throughput: {rps:.0} rps"))
                            .key("tel_kpi_text")
                            .font_size(13.0),
                    )
            }
        };

        let canvas_el = vector_canvas(cmds)
            .key("viz_canvas")
            .width_px(canvas_w)
            .height_px(canvas_h)
            .aria_label("Interactive 3D Pure-Vector Canvas");

        let mut viewport_col = col()
            .key("viewport_col")
            .grow(1.0)
            .gap(8.0)
            .child(sub_toolbar)
            .child(canvas_el);

        if self.mode == Viz3dMode::BigData && self.show_splats {
            if let Ok(splat_el) =
                self.bigdata
                    .lower_splat_element(&self.cached_scene, self.splat_mode, effective_wf)
            {
                viewport_col = viewport_col.child(
                    splat_el
                        .key("viz_splat_viewport")
                        .width_px(canvas_w)
                        .height_px(176.0),
                );
            }
        } else if self.mode == Viz3dMode::Telemetry {
            let lat = self.telemetry.latency_sparkline();
            let cpu = self.telemetry.cpu_sparkline();
            let rps = self.telemetry.throughput_sparkline();
            viewport_col = viewport_col.child(
                row()
                    .key("tel_hud_charts")
                    .gap(8.0)
                    .width_px(canvas_w)
                    .child(
                        vector_chart(
                            VectorChartKind::Sparkline,
                            "p99 Latency (ms)",
                            lat,
                            [96, 188, 255, 255],
                        )
                        .key("chart_latency")
                        .grow(1.0)
                        .height_px(118.0),
                    )
                    .child(
                        vector_chart(
                            VectorChartKind::Gauge,
                            "CPU Util (%)",
                            cpu,
                            [112, 232, 168, 255],
                        )
                        .key("chart_cpu")
                        .grow(1.0)
                        .height_px(118.0),
                    )
                    .child(
                        vector_chart(
                            VectorChartKind::Bar,
                            "Throughput (rps)",
                            rps,
                            [255, 196, 92, 255],
                        )
                        .key("chart_rps")
                        .grow(1.0)
                        .height_px(118.0),
                    ),
            );
        }

        let summary_card = card()
            .key("diag_card")
            .pad(10.0)
            .gap(4.0)
            .child(text("Scene Diagnostics").font_size(14.0).font_weight(700.0))
            .child(
                text(format!(
                    "Zoom: {:.2}x | Yaw: {:.2} | Pitch: {:.2}",
                    self.navigator.zoom_level, self.yaw_rad, self.pitch_rad
                ))
                .key("cam_telemetry_text")
                .font_size(12.0),
            )
            .child(
                text(format!(
                    "VUXB: {} recs -> {} / {} BFOS | T(8)={:.3}",
                    self.bigdata.record_count,
                    self.bigdata.bfos_pruned_leaves,
                    self.bigdata.leaf_summaries.len(),
                    self.bigdata.trustworthiness_k8
                ))
                .key("vuxb_stats_text")
                .font_size(12.0),
            )
            .child(
                text(format!(
                    "BSP Nodes: {} | Div: {:.3e}",
                    self.math_diag.bsp_node_count, self.math_diag.divergence_at_probe
                ))
                .key("math_stats_text")
                .font_size(12.0),
            )
            .child(
                text(
                    self.selected_entity
                        .as_deref()
                        .unwrap_or("Pick: click 3D node/cluster"),
                )
                .key("picked_entity_text")
                .font_size(11.5)
                .text_color([154, 212, 255, 255]),
            );

        let inspector_el = lower_form_to_element(
            &self.inspector_form,
            None,
            "inspector.apply",
            "Apply Params",
        );

        let inspector_panel = scroll_view()
            .key("inspector_scroll")
            .width_px(inspector_w)
            .height_px((ctx.viewport_h - 92.0).max(240.0))
            .pad(8.0)
            .child(
                col()
                    .gap(10.0)
                    .child(summary_card)
                    .child(card().key("inspector_card").pad(10.0).child(inspector_el)),
            );

        let body = row()
            .key("viz_body")
            .width_pct(100.0)
            .grow(1.0)
            .pad_xy(12.0, 8.0)
            .gap(10.0)
            .align(AlignMode::Start)
            .child(viewport_col)
            .child(inspector_panel);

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
                        input(&self.palette_query, "Search commands...")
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
            Viz3dMsg::SetMode(m) => {
                self.mode = m;
                let target = match m {
                    Viz3dMode::MathPlot => "math_plot".into(),
                    Viz3dMode::BigData => "big_data".into(),
                    Viz3dMode::Telemetry => "telemetry".into(),
                };
                let g = self.mode_spatial_graph();
                let _ = self.navigator.navigate_to(&g, &target, EdgeKind::Next);
                self.refresh_scene();
            }
            Viz3dMsg::SetMathKind(mk) => {
                self.math_cfg.kind = mk;
                self.mode = Viz3dMode::MathPlot;
                self.refresh_scene();
            }
            Viz3dMsg::SetBigDataChart(bk) => {
                self.bigdata_chart = bk;
                self.mode = Viz3dMode::BigData;
                self.refresh_scene();
            }
            Viz3dMsg::ToggleWireframe => {
                self.wireframe = !self.wireframe;
                cmds.set_wireframe(self.wireframe);
                self.cached_projection.borrow_mut().0 = 0.0;
            }
            Viz3dMsg::ToggleSplatMode => {
                self.splat_mode = match self.splat_mode {
                    SplatRenderMode::DataFieldAdditive => SplatRenderMode::DataFieldOit,
                    _ => SplatRenderMode::DataFieldAdditive,
                };
            }
            Viz3dMsg::ZoomIn => {
                let z = (self.navigator.zoom_level * 1.25).clamp(0.25, 6.0);
                let _ = self.navigator.set_zoom(z);
                self.refresh_camera_only();
            }
            Viz3dMsg::ZoomOut => {
                let z = (self.navigator.zoom_level * 0.80).clamp(0.25, 6.0);
                let _ = self.navigator.set_zoom(z);
                self.refresh_camera_only();
            }
            Viz3dMsg::ResetCamera => {
                self.yaw_rad = 0.65;
                self.pitch_rad = 0.42;
                self.distance = 6.2;
                let _ = self.navigator.set_zoom(1.0);
                self.refresh_camera_only();
            }
            Viz3dMsg::OrbitDelta { dyaw, dpitch } => {
                if dyaw.is_finite() && dpitch.is_finite() {
                    self.yaw_rad = (self.yaw_rad + dyaw) % core::f64::consts::TAU;
                    self.pitch_rad = (self.pitch_rad + dpitch).clamp(-1.32, 1.32);
                    self.refresh_camera_only();
                }
            }
            Viz3dMsg::TickTelemetry(now_ms) => {
                let next_tick = self.telemetry.tick_counter;
                let _ = self.telemetry.push_tick(next_tick, now_ms);
                if self.mode == Viz3dMode::Telemetry {
                    self.refresh_scene();
                }
            }
            Viz3dMsg::IngestTelemetrySample(sample) => {
                let _ = self.telemetry.push_sample(sample);
                if self.mode == Viz3dMode::Telemetry {
                    self.refresh_scene();
                }
            }
            Viz3dMsg::CycleMotionProfile => {
                self.clock.app_profile = match self.clock.app_profile {
                    MotionProfile::Full => MotionProfile::Reduce,
                    MotionProfile::Reduce => MotionProfile::Still,
                    MotionProfile::Still => MotionProfile::Full,
                };
                self.focus_rig.display.motion_profile = self.clock.app_profile;
            }
            Viz3dMsg::TogglePalette => {
                if self.palette_open {
                    self.close_palette(cmds);
                } else {
                    self.open_palette(1, "btn_palette");
                }
            }
            Viz3dMsg::RunCommand(cmd_id) => {
                self.execute_command(&cmd_id, cmds);
            }
            Viz3dMsg::ApplyInspector => {
                self.sync_inspector_to_params();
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
                "mode.math" => cmds.emit(Viz3dMsg::SetMode(Viz3dMode::MathPlot)),
                "mode.bigdata" => cmds.emit(Viz3dMsg::SetMode(Viz3dMode::BigData)),
                "mode.telemetry" => cmds.emit(Viz3dMsg::SetMode(Viz3dMode::Telemetry)),
                "view.wireframe" => cmds.emit(Viz3dMsg::ToggleWireframe),
                "view.splat_mode" => cmds.emit(Viz3dMsg::ToggleSplatMode),
                "cam.zoom_in" => cmds.emit(Viz3dMsg::ZoomIn),
                "cam.zoom_out" => cmds.emit(Viz3dMsg::ZoomOut),
                "cam.reset" => cmds.emit(Viz3dMsg::ResetCamera),
                "palette.toggle" => {
                    if self.palette_open {
                        self.close_palette(cmds);
                    } else {
                        let key = tree.key_of(node_id).unwrap_or("btn_palette").to_string();
                        self.open_palette(node_id, key);
                    }
                }
                "palette.close" => self.close_palette(cmds),
                "inspector.apply" => cmds.emit(Viz3dMsg::ApplyInspector),
                other if other.starts_with("math.kind.") => {
                    if let Ok(idx) = other.trim_start_matches("math.kind.").parse::<usize>()
                        && let Some(&mk) = MathPlotKind::ALL.get(idx)
                    {
                        cmds.emit(Viz3dMsg::SetMathKind(mk));
                    }
                }
                other if other.starts_with("bigdata.kind.") => {
                    if let Ok(idx) = other.trim_start_matches("bigdata.kind.").parse::<usize>()
                        && let Some(&bk) = BigDataChartKind::ALL.get(idx)
                    {
                        cmds.emit(Viz3dMsg::SetBigDataChart(bk));
                    }
                }
                other if other.starts_with("cmd.exec.") => {
                    let cmd = other.trim_start_matches("cmd.exec.");
                    cmds.emit(Viz3dMsg::RunCommand(cmd.to_string()));
                }
                _ => {}
            },
            UiEvent::KeyShortcut { command_id } => match command_id.as_str() {
                "palette.toggle" => {
                    if self.palette_open {
                        self.close_palette(cmds);
                    } else {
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
                }
                "view.wireframe" => cmds.emit(Viz3dMsg::ToggleWireframe),
                "modal.escape" if self.palette_open => self.close_palette(cmds),
                _ => {}
            },
            UiEvent::ModalClosed { .. } => self.close_palette(cmds),
            UiEvent::CanvasPointerDown { rel_x, rel_y, .. } => {
                if rel_x.is_finite() && rel_y.is_finite() {
                    self.last_drag_norm = Some((rel_x, rel_y));
                    self.pick_entity_at_canvas(rel_x, rel_y);
                }
            }
            UiEvent::CanvasPointerDrag { rel_x, rel_y, .. } => {
                if rel_x.is_finite() && rel_y.is_finite() {
                    let (px, py) = self.last_drag_norm.unwrap_or((0.5, 0.5));
                    let dx = rel_x - px;
                    let dy = rel_y - py;
                    self.last_drag_norm = Some((rel_x, rel_y));
                    cmds.emit(Viz3dMsg::OrbitDelta {
                        dyaw: dx * 3.2,
                        dpitch: dy * 2.2,
                    });
                }
            }
            UiEvent::CanvasPointerUp { .. } => {
                self.last_drag_norm = None;
            }
            UiEvent::CanvasWheel { delta_y, .. } => {
                if delta_y.is_finite() {
                    let factor = (1.0 - (delta_y as f64) * 0.002).clamp(0.5, 2.0);
                    let next_z = (self.navigator.zoom_level * factor).clamp(0.25, 6.0);
                    let _ = self.navigator.set_zoom(next_z);
                    self.refresh_camera_only();
                }
            }
            UiEvent::TextChanged { node_id, value } => {
                if let Some(key) = tree.key_of(node_id) {
                    if key == "palette_search" {
                        self.palette_query = value;
                    } else if let Some(fid) = key.strip_prefix("field_") {
                        let _ = self.inspector_form.set_value(fid, FieldValue::Text(value));
                        self.sync_inspector_to_params();
                    }
                }
            }
            UiEvent::NumberChanged { node_id, value }
            | UiEvent::SliderChanged { node_id, value } => {
                if let Some(key) = tree.key_of(node_id)
                    && let Some(fid) = key.strip_prefix("field_")
                {
                    let _ = self.inspector_form.set_value(fid, FieldValue::Number(value));
                    self.sync_inspector_to_params();
                }
            }
            UiEvent::Toggle { node_id, checked } => {
                if let Some(key) = tree.key_of(node_id)
                    && let Some(fid) = key.strip_prefix("field_")
                {
                    let _ = self.inspector_form.set_value(fid, FieldValue::Bool(checked));
                    self.sync_inspector_to_params();
                }
            }
            _ => {}
        }
    }
}

fn build_inspector_form() -> Result<FormModel, vux_semantic::SemError> {
    FormModel::new(vec![
        FieldSpec::new(
            "amplitude",
            "Amplitude",
            SemanticFieldKind::Numeric {
                min: 0.2,
                max: 3.0,
                step: 0.2,
            },
            FieldValue::Number(1.1),
        ),
        FieldSpec::new(
            "frequency",
            "Frequency",
            SemanticFieldKind::Numeric {
                min: 0.5,
                max: 5.0,
                step: 0.5,
            },
            FieldValue::Number(2.2),
        ),
        FieldSpec::new(
            "iso_level",
            "SDF Iso Level",
            SemanticFieldKind::Range {
                min: -0.5,
                max: 0.5,
            },
            FieldValue::Number(0.0),
        ),
        FieldSpec::new(
            "stiefel_angle",
            "Stiefel Geodesic",
            SemanticFieldKind::Range { min: 0.0, max: core::f64::consts::PI },
            FieldValue::Number(0.0),
        ),
        FieldSpec::new(
            "alert_threshold",
            "Alert Threshold (ms)",
            SemanticFieldKind::Numeric {
                min: 20.0,
                max: 120.0,
                step: 10.0,
            },
            FieldValue::Number(65.0),
        ),
        FieldSpec::new(
            "show_splats",
            "Show SplatViewport",
            SemanticFieldKind::Switch,
            FieldValue::Bool(true),
        ),
    ])
}
