//! VectorUX `VUX-SPEC-10` Flagship Showcase: Pure-Vector Desktop Workbench.
//!
//! Demonstrates 100% pure analytical vectors across ALL 28+ interactive widgets, OKLCH themes,
//! `RenderMode::Wireframe` inspection (`DIR-05`), virtualized 10,000-row `Table`, pure-vector
//! `FileBrowser`, OKLCH `ColorPicker`, analytical `VectorChart`s + `VectorIcon`s + `VectorCanvas`,
//! live IME/selection/clipboard editing, floating `MenuBar`/`Select`/`ToastStack`, and Tier-0
//! pure-vector SVG lowering (`0 <text>`, `0 <image>`, `0 B` hardware Z-buffer).
//!
//! Usage:
//! - Interactive window: `cargo run -p vux-runtime --example vector_workbench --release`
//! - Headless solid + wireframe + SVG proof:
//!   `cargo run -p vux-runtime --example vector_workbench --release -- --snapshot out.png --wireframe-snapshot out_wf.png --svg out.svg`

use std::path::PathBuf;
use vux_runtime::prelude::*;

struct WorkbenchApp {
    theme_kind: ThemeKind,
    wireframe: bool,
    active_tab: usize,
    search_query: String,
    notes: String,
    precision_step: f64,
    gain_slider: f64,
    dark_checks: bool,
    realtime_sync: bool,
    backend_radio: usize,
    target_select: Option<usize>,
    picker_l: f64,
    picker_c: f64,
    picker_h: f64,
    split_ratio: f32,
    accordion_open: bool,
    table_rows: Vec<Vec<String>>,
    tree_items: Vec<TreeItem>,
    selected_tree: Option<String>,
    file_entries: Vec<FileBrowserEntry>,
    selected_file: Option<usize>,
    toasts: Vec<ToastItem>,
    status_line: String,
}

impl WorkbenchApp {
    fn new() -> Self {
        let table_rows: Vec<Vec<String>> = (0..10_000)
            .map(|i| {
                vec![
                    format!("VEC-{i:05}"),
                    match i % 4 {
                        0 => "BezPath".into(),
                        1 => "OKLCH".into(),
                        2 => "BSP-2T".into(),
                        _ => "Splat3D".into(),
                    },
                    format!("{:.2} ms", 0.42 + (i % 19) as f64 * 0.13),
                    "0 B Z-Buf".into(),
                ]
            })
            .collect();

        let tree_items = vec![
            TreeItem {
                id: "ws".into(),
                label: "VectorUXFramework".into(),
                depth: 0,
                has_children: true,
                expanded: true,
                icon: Some(VectorIconName::FolderOpen),
            },
            TreeItem {
                id: "math".into(),
                label: "vux-math (no_std, 0 deps)".into(),
                depth: 1,
                has_children: false,
                expanded: false,
                icon: Some(VectorIconName::Sliders),
            },
            TreeItem {
                id: "runtime".into(),
                label: "vux-runtime (28+ widgets)".into(),
                depth: 1,
                has_children: false,
                expanded: false,
                icon: Some(VectorIconName::Layers),
            },
            TreeItem {
                id: "spec10".into(),
                label: "VUX-SPEC-10.md".into(),
                depth: 1,
                has_children: false,
                expanded: false,
                icon: Some(VectorIconName::File),
            },
        ];

        let file_entries = vec![
            FileBrowserEntry {
                name: "crates".into(),
                path: "/workspace/crates".into(),
                is_dir: true,
                size_bytes: 0,
            },
            FileBrowserEntry {
                name: "vector_workbench.rs".into(),
                path: "/workspace/vector_workbench.rs".into(),
                is_dir: false,
                size_bytes: 11_420,
            },
            FileBrowserEntry {
                name: "scene_export.svg".into(),
                path: "/workspace/scene_export.svg".into(),
                is_dir: false,
                size_bytes: 48_912,
            },
            FileBrowserEntry {
                name: "app_config.json".into(),
                path: "/workspace/app_config.json".into(),
                is_dir: false,
                size_bytes: 1_024,
            },
        ];

        Self {
            theme_kind: ThemeKind::Obsidian,
            wireframe: false,
            active_tab: 0,
            search_query: String::from("Analytical Bezier"),
            notes: String::from("VectorUX Law: 100% pure vectors.\n0 B Z-buffer, multi-script IME ready."),
            precision_step: 4.0,
            gain_slider: 72.0,
            dark_checks: true,
            realtime_sync: true,
            backend_radio: 0,
            target_select: Some(0),
            picker_l: 0.72,
            picker_c: 0.19,
            picker_h: 228.0,
            split_ratio: 0.34,
            accordion_open: true,
            table_rows,
            tree_items,
            selected_tree: Some(String::from("runtime")),
            file_entries,
            selected_file: Some(1),
            toasts: vec![ToastItem {
                id: String::from("t_law"),
                title: String::from("VectorUX Law Verified"),
                message: String::from("10,000-row virtual table + 36 analytical icons active"),
                level: ToastLevel::Success,
                dismissible: true,
            }],
            status_line: String::from("Ready — 100% Pure Analytical Vectors (0 B Z-Buffer)"),
        }
    }
}

impl VuxApp for WorkbenchApp {
    type Message = ();

    fn theme(&self) -> Theme {
        match self.theme_kind {
            ThemeKind::Porcelain => Theme::porcelain(),
            ThemeKind::HighContrast => Theme::high_contrast(),
            _ => Theme::obsidian(),
        }
    }

    fn keymap(&self) -> KeyMap {
        let mut km = KeyMap::new();
        km.bind(KeyChord::ctrl(KeyCode::Char('w')), "toggle.wireframe");
        km.bind(KeyChord::ctrl(KeyCode::Char('t')), "cycle.theme");
        km
    }

    fn view(&self, ctx: &ViewContext<'_>) -> Element {
        let t = ctx.theme;
        let menus = vec![
            MenuSpec {
                title: "File".into(),
                items: vec![
                    MenuItemSpec::action("file.new", "New Vector Scene"),
                    MenuItemSpec::action("file.export", "Export Tier-0 SVG"),
                    MenuItemSpec::separator(),
                    MenuItemSpec::action("file.quit", "Close Window"),
                ],
            },
            MenuSpec {
                title: "View".into(),
                items: vec![
                    MenuItemSpec::action("toggle.wireframe", "Toggle Wireframe (Ctrl+W)"),
                    MenuItemSpec::action("cycle.theme", "Cycle Theme (Ctrl+T)"),
                ],
            },
            MenuSpec {
                title: "Law".into(),
                items: vec![MenuItemSpec::action("law.audit", "Verify 0 B Z-Buffer")],
            },
        ];

        let left_pane = col()
            .gap(10.0)
            .child(
                card()
                    .gap(8.0)
                    .child(
                        row()
                            .gap(8.0)
                            .child(vector_icon(VectorIconName::Layers, 18.0, t.accent))
                            .child(text("Project Explorer").font_size(14.0).font_weight(700.0)),
                    )
                    .child(tree_view(self.tree_items.clone(), self.selected_tree.clone()).key("explorer_tree").height_px(136.0)),
            )
            .child(
                card()
                    .gap(8.0)
                    .child(
                        row()
                            .gap(8.0)
                            .child(vector_icon(VectorIconName::FolderOpen, 18.0, t.accent))
                            .child(text("Pure-Vector File Browser").font_size(14.0).font_weight(700.0)),
                    )
                    .child(
                        file_browser("/workspace", self.file_entries.clone(), self.selected_file)
                            .key("file_browser")
                            .height_px(154.0),
                    ),
            )
            .child(
                accordion("OKLCH Color Inspector", self.accordion_open)
                    .key("color_accordion")
                    .child(
                        color_picker("Accent OKLCH", self.picker_l, self.picker_c, self.picker_h)
                            .key("oklch_picker"),
                    ),
            );

        let right_pane = col()
            .gap(10.0)
            .child(
                tabs(["Controls & Data", "Charts & Canvas", "Telemetry"], self.active_tab)
                    .key("main_tabs"),
            )
            .child(
                card()
                    .gap(10.0)
                    .child(
                        row()
                            .gap(10.0)
                            .child(input(self.search_query.clone(), "Search vectors...").key("search_input").grow(1.0))
                            .child(number_input("Steps", self.precision_step, 1.0, 64.0, 1.0).key("step_num"))
                            .child(
                                select(
                                    "Target",
                                    ["Vello SIMD", "Tier-0 SVG", "HP-GL/2 Plotter", "1-Bit Flipper"],
                                    self.target_select,
                                    "Backend",
                                )
                                .key("backend_select"),
                            ),
                    )
                    .child(
                        row()
                            .gap(14.0)
                            .child(checkbox("Strict Vector Law", self.dark_checks).key("law_check"))
                            .child(switch("Live Bridge Sync", self.realtime_sync).key("sync_switch"))
                            .child(slider("Tessellation", self.gain_slider, 0.0, 100.0).key("gain_slider").grow(1.0)),
                    )
                    .child(
                        row()
                            .gap(12.0)
                            .child(
                                radio_group("Pipeline", ["Solid", "Wireframe", "Tier-0"], self.backend_radio)
                                    .key("pipe_radio")
                                    .width_px(210.0),
                            )
                            .child(textarea(self.notes.clone(), "Multiline notes...", 3).key("notes_area").grow(1.0)),
                    ),
            )
            .child(
                grid(3)
                    .gap(10.0)
                    .child(
                        vector_chart(
                            VectorChartKind::Line,
                            "Frame Time (ms)",
                            vec![2.1, 1.8, 2.4, 1.6, 1.9, 1.5, 1.7, 1.4],
                            t.accent,
                        )
                        .key("chart_line"),
                    )
                    .child(
                        vector_chart(
                            VectorChartKind::Bar,
                            "Widgets by Category",
                            vec![8.0, 6.0, 7.0, 5.0, 4.0],
                            t.success,
                        )
                        .key("chart_bar"),
                    )
                    .child(
                        vector_canvas(vec![
                            VectorDrawCmd::Rect {
                                x: 10.0,
                                y: 12.0,
                                w: 150.0,
                                h: 86.0,
                                radius: 8.0,
                                fill: Some(t.surface_elevated),
                                stroke: Some(t.accent),
                                stroke_width: 1.5,
                            },
                            VectorDrawCmd::CubicBezier {
                                p0: [20.0, 82.0],
                                p1: [58.0, 18.0],
                                p2: [112.0, 94.0],
                                p3: [150.0, 26.0],
                                color: t.success,
                                width: 2.4,
                            },
                            VectorDrawCmd::Circle {
                                cx: 85.0,
                                cy: 55.0,
                                r: 14.0,
                                fill: None,
                                stroke: Some(t.warning),
                                stroke_width: 2.0,
                            },
                        ])
                        .key("custom_canvas"),
                    ),
            )
            .child(
                table(
                    vec![
                        TableColumn::new("ID", 110.0),
                        TableColumn::new("Primitive", 110.0),
                        TableColumn::new("Eval", 96.0),
                        TableColumn::new("Depth", 104.0),
                    ],
                    self.table_rows.clone(),
                )
                .key("virtual_table")
                .height_px(184.0),
            );

        col()
            .key("root")
            .pad(12.0)
            .gap(10.0)
            .child(menu_bar(menus).key("top_menubar"))
            .child(
                row()
                    .justify(JustifyMode::SpaceBetween)
                    .gap(10.0)
                    .child(
                        row()
                            .gap(10.0)
                            .child(vector_icon(VectorIconName::Terminal, 20.0, t.accent))
                            .child(heading("VectorUX Practical Workbench").key("wb_title").font_size(20.0))
                            .child(badge("VUX-SPEC-10").bg(t.accent).text_color(t.accent_ink)),
                    )
                    .child(
                        row()
                            .gap(8.0)
                            .child(spinner("SIMD 60fps", (ctx.now_ms as f32) * 0.005).key("live_spinner"))
                            .child(button_secondary("Theme", "cycle.theme").key("btn_theme").tooltip("Cycle Obsidian / Porcelain / HighContrast"))
                            .child(button(if self.wireframe { "Solid Mode" } else { "Wireframe" }, "toggle.wireframe").key("btn_wf")),
                    ),
            )
            .child(
                split_pane(true, self.split_ratio)
                    .key("main_split")
                    .grow(1.0)
                    .child(left_pane)
                    .child(right_pane),
            )
            .child(
                row()
                    .justify(JustifyMode::SpaceBetween)
                    .child(text(&self.status_line).key("status_text").font_size(12.5).muted())
                    .child(progress(self.gain_slider, 100.0).key("status_prog").width_px(180.0)),
            )
            .child(toast_stack(self.toasts.clone()).key("toast_layer"))
    }

    fn update(&mut self, _msg: (), _cmds: &mut CommandQueue<()>) {}

    fn on_ui_event(&mut self, event: UiEvent, cmds: &mut CommandQueue<()>) {
        match event {
            UiEvent::Click { action_id, .. }
            | UiEvent::MenuAction { action_id, .. }
            | UiEvent::KeyShortcut { command_id: action_id } => match action_id.as_str() {
                "toggle.wireframe" => {
                    self.wireframe = !self.wireframe;
                    cmds.set_wireframe(self.wireframe);
                    self.status_line = format!("RenderMode = {}", if self.wireframe { "Wireframe (DIR-05)" } else { "Solid" });
                }
                "cycle.theme" => {
                    self.theme_kind = match self.theme_kind {
                        ThemeKind::Obsidian => ThemeKind::Porcelain,
                        ThemeKind::Porcelain => ThemeKind::HighContrast,
                        _ => ThemeKind::Obsidian,
                    };
                    self.status_line = format!("OKLCH Theme switched to {:?}", self.theme_kind);
                }
                "file.quit" => cmds.window(WindowCommand::RequestClose),
                other => self.status_line = format!("Action triggered: {other}"),
            },
            UiEvent::TabChanged { index, label, .. } => {
                self.active_tab = index;
                self.status_line = format!("Switched to tab '{label}'");
            }
            UiEvent::SliderChanged { value, .. } => self.gain_slider = value,
            UiEvent::NumberChanged { value, .. } => self.precision_step = value,
            UiEvent::RadioSelected { index, .. } => self.backend_radio = index,
            UiEvent::SelectChanged { index, value, .. } => {
                self.target_select = Some(index);
                self.status_line = format!("Backend selected: {value}");
            }
            UiEvent::ColorChanged { l, c, h_deg, .. } => {
                self.picker_l = l;
                self.picker_c = c;
                self.picker_h = h_deg;
            }
            UiEvent::AccordionToggled { expanded, .. } => self.accordion_open = expanded,
            UiEvent::SplitResized { ratio, .. } => self.split_ratio = ratio,
            UiEvent::TreeNodeSelected { item_id, .. } => self.selected_tree = Some(item_id),
            UiEvent::ToastDismissed { toast_id, .. } => {
                self.toasts.retain(|t| t.id != toast_id);
            }
            UiEvent::FileSelected { path, .. } => {
                self.status_line = format!("Selected file: {path}");
            }
            _ => {}
        }
    }
}

fn find_arg(args: &[String], flag: &str) -> Option<PathBuf> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| PathBuf::from(&w[1]))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let snap = find_arg(&args, "--snapshot");
    let wf_snap = find_arg(&args, "--wireframe-snapshot");
    let svg_out = find_arg(&args, "--svg");

    if snap.is_some() || wf_snap.is_some() || svg_out.is_some() {
        let mut h = AppTestHarness::new(WorkbenchApp::new(), 1320, 820);
        let solid = h.render_solid();
        if let Some(p) = snap {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            std::fs::write(&p, solid.to_png_bytes().expect("solid png")).expect("write solid");
            println!(
                "vector_workbench solid OK: path={} nodes={} glyphs={} render_ms={:.2}",
                p.display(),
                solid.nodes_drawn,
                solid.glyphs_drawn,
                solid.render_time_ms
            );
        }
        if let Some(p) = wf_snap {
            let wf = h.render_wireframe();
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            std::fs::write(&p, wf.to_png_bytes().expect("wf png")).expect("write wf");
            println!(
                "vector_workbench wireframe OK: path={} nodes={} glyphs={} render_ms={:.2}",
                p.display(),
                wf.nodes_drawn,
                wf.glyphs_drawn,
                wf.render_time_ms
            );
        }
        if let Some(p) = svg_out {
            let svg = h.export_tier0_svg(false);
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            std::fs::write(&p, &svg).expect("write svg");
            println!("vector_workbench svg OK: path={} bytes={}", p.display(), svg.len());
        }
        return;
    }

    let gpu_snap = find_arg(&args, "--gpu-snapshot");
    let cfg = WindowConfig {
        title: String::from("VectorUX Practical Pure-Vector Workbench (VUX-SPEC-10)"),
        width: 1320,
        height: 820,
        snapshot_and_exit_path: gpu_snap,
    };
    if let Err(e) = run_vux_app(cfg, WorkbenchApp::new()) {
        eprintln!("vector_workbench error: {e}");
        std::process::exit(1);
    }
}
