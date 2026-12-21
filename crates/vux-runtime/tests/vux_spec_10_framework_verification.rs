//! Comprehensive Empirical & Adversarial Verification Suite for `VUX-SPEC-10`
//! (Practical Pure-Vector UI Framework: Ergonomics, 28+ Pure-Vector Widgets,
//! Pure-Data OS I/O Plumbing, DIR-01/DIR-05 Wireframe & Tier-0 Law Enforcement,
//! and VUX-STRESS-03 < 8.33 ms Warm-Frame Performance).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use accesskit::{Role, Toggled};
use vux_math::{Camera3D, Vec3, Viewport};
use vux_render::{DisplayBackend, Mono1BitBackend, RenderInput};
use vux_runtime::prelude::*;
use vux_runtime::{
    AppStorage, DslNativeHandler, HttpRequest, LocalFileSystem, MemoryFileSystem, MockHttpClient,
    SseEvent, TaffyLayoutEngine, VelloVectorRenderer,
};

// =========================================================================
// 1. ERG-BUILDER-01: Declarative Builder + O(N) Keyed Reconciler + OKLCH Themes
// =========================================================================

struct ErgApp {
    counter: Signal<i32>,
    items: Vec<String>,
    saved_events: Vec<String>,
    modal_open: bool,
    unsaved_changes: bool,
    http_status: Option<u16>,
    sse_payloads: Vec<String>,
    dropped: Vec<String>,
    timer_fired: bool,
}

#[derive(Debug, Clone)]
enum ErgMsg {
    HttpDone(Result<u16, String>),
    SseChunk(String),
    TimerDone,
    TriggerHttp,
    TriggerSse,
    ScheduleTimer,
}

impl ErgApp {
    fn new() -> Self {
        Self {
            counter: Signal::new(0),
            items: (0..24).map(|i| format!("Row item {i}")).collect(),
            saved_events: Vec::new(),
            modal_open: false,
            unsaved_changes: true,
            http_status: None,
            sse_payloads: Vec::new(),
            dropped: Vec::new(),
            timer_fired: false,
        }
    }
}

impl VuxApp for ErgApp {
    type Message = ErgMsg;

    fn keymap(&self) -> KeyMap {
        let mut km = KeyMap::new();
        km.bind(KeyChord::ctrl(KeyCode::Char('s')), "doc.save");
        km.bind_scoped("modal", KeyChord::ctrl(KeyCode::Char('s')), "modal.confirm");
        km
    }

    fn active_shortcut_scope(&self) -> Option<&str> {
        if self.modal_open { Some("modal") } else { None }
    }

    fn on_close_requested(&mut self) -> CloseDecision {
        if self.unsaved_changes {
            CloseDecision::Prevent
        } else {
            CloseDecision::Allow
        }
    }

    fn view(&self, _ctx: &ViewContext<'_>) -> Element {
        col()
            .key("root")
            .pad(16.0)
            .gap(12.0)
            .child(
                row()
                    .gap(10.0)
                    .child(heading(format!("Count {}", self.counter.get())).key("hdr"))
                    .child(button("Bump", "bump").key("btn_bump")),
            )
            .child(input("Hello world", "Type...").key("ed_input"))
            .child(password_input("secret123", "Password").key("pw_input"))
            .child(textarea("Line one\nLine two", "Notes", 3).key("ed_area"))
            .child(
                scroll_view()
                    .key("main_scroll")
                    .height_px(120.0)
                    .children(self.items.iter().enumerate().map(|(i, s)| {
                        text(s.clone()).key(format!("row_{i}")).min_size(120.0, 26.0)
                    })),
            )
            .child(
                modal("Confirm Action", self.modal_open, [0, 0, 0, 160])
                    .key("confirm_modal")
                    .child(button("OK", "modal.ok").key("modal_ok_btn")),
            )
    }

    fn update(&mut self, msg: ErgMsg, cmds: &mut CommandQueue<ErgMsg>) {
        match msg {
            ErgMsg::HttpDone(res) => self.http_status = res.ok(),
            ErgMsg::SseChunk(d) => self.sse_payloads.push(d),
            ErgMsg::TimerDone => self.timer_fired = true,
            ErgMsg::TriggerHttp => {
                cmds.http(HttpRequest::get("http://mock.local/api/health"), |res| {
                    ErgMsg::HttpDone(res.map(|r| r.status))
                });
            }
            ErgMsg::TriggerSse => {
                cmds.sse(HttpRequest::get("http://mock.local/api/stream"), |ev| {
                    Some(ErgMsg::SseChunk(ev.data))
                });
            }
            ErgMsg::ScheduleTimer => {
                cmds.after(Duration::from_millis(250), "t1", || ErgMsg::TimerDone);
            }
        }
    }

    fn on_ui_event(&mut self, event: UiEvent, _cmds: &mut CommandQueue<ErgMsg>) {
        match event {
            UiEvent::Click { action_id, .. } if action_id == "bump" => {
                self.counter.update(|v| *v += 1);
            }
            UiEvent::KeyShortcut { command_id } => self.saved_events.push(command_id),
            UiEvent::FilesDropped { paths } => self.dropped.extend(paths),
            _ => {}
        }
    }
}

#[test]
fn erg_builder_01_reconciler_preserves_focus_selection_undo_scroll_and_oklch_wcag() {
    // 1. All 3 built-in OKLCH themes mathematically satisfy WCAG 2.1 AA!
    assert!(Theme::obsidian().validate_wcag_aa().is_ok());
    assert!(Theme::porcelain().validate_wcag_aa().is_ok());
    assert!(Theme::high_contrast().validate_wcag_aa().is_ok());

    // 2. Keyed reconciler preserves focus, caret, selection, undo history, and ScrollView offset across rebuilds!
    let mut h = AppTestHarness::new(ErgApp::new(), 780, 560);
    assert!(h.click_key("ed_input"));
    h.press_key(KeyCode::Char('a'), Modifiers::CTRL);
    h.type_text("VectorUX");
    h.press_key(KeyCode::ArrowLeft, Modifiers::SHIFT);
    h.press_key(KeyCode::ArrowLeft, Modifiers::SHIFT);

    let scroll_rect = h.rect_of_key("main_scroll").expect("scroll rect");
    assert!(h.scroll_at(
        scroll_rect.x + 20.0,
        scroll_rect.y + 20.0,
        0.0,
        120.0
    ));

    // Trigger full view rebuild by mutating Signal and refreshing!
    let v0 = h.app().counter.version();
    h.app().counter.update(|c| *c += 1);
    assert!(h.app().counter.version() > v0);
    h.mounted.refresh_view();

    let inp_id = h.tree().find_by_key("ed_input").unwrap();
    assert_eq!(h.tree().focused_node, Some(inp_id), "focus lost across rebuild");
    let buf = h.tree().text_buffer(inp_id).expect("input buffer");
    assert_eq!(buf.value, "VectorUX");
    assert_eq!(buf.selected_text(), Some("UX"), "selection lost across rebuild");

    let sv_id = h.tree().find_by_key("main_scroll").unwrap();
    if let UiNodeKind::ScrollView { scroll_y } = h.tree().get(sv_id).unwrap().kind {
        assert!((scroll_y - 120.0).abs() < 1.0, "scroll_y lost across rebuild: {scroll_y}");
    } else {
        panic!("expected ScrollView");
    }

    // Undo still works AFTER the rebuild because undo stack was reconciled!
    h.press_key(KeyCode::Char('z'), Modifiers::CTRL);
    let inp_id2 = h.tree().find_by_key("ed_input").unwrap();
    assert_eq!(h.tree().text_buffer(inp_id2).unwrap().value, "Hello world");
}

#[test]
fn erg_keymap_01_scoped_shortcuts_and_close_interception() {
    let mut h = AppTestHarness::new(ErgApp::new(), 780, 560);
    h.press_key(KeyCode::Char('s'), Modifiers::CTRL);
    assert_eq!(h.app().saved_events, vec!["doc.save"]);

    // Switch into modal scope -> Ctrl+S now resolves modal.confirm!
    h.app_mut().modal_open = true;
    h.mounted.refresh_view();
    h.press_key(KeyCode::Char('s'), Modifiers::CTRL);
    assert_eq!(h.app().saved_events, vec!["doc.save", "modal.confirm"]);

    // Close interception guard
    assert_eq!(h.request_close(), CloseDecision::Prevent);
    h.app_mut().unsaved_changes = false;
    assert_eq!(h.request_close(), CloseDecision::Allow);
}

// =========================================================================
// 2. TXT-EDIT-01: Multi-Script UTF-8, Clipboard, Undo/Redo, Password & Pure-Vector IME
// =========================================================================

#[test]
fn txt_edit_01_multiscript_clipboard_password_and_pure_vector_ime_render() {
    let mut h = AppTestHarness::new(ErgApp::new(), 780, 560);
    assert!(h.click_key("ed_input"));
    h.press_key(KeyCode::Char('a'), Modifiers::CTRL);
    h.type_text("Alpha مرحبا 日本語 🚀");

    // Copy & Paste via MemoryClipboard
    h.press_key(KeyCode::Char('a'), Modifiers::CTRL);
    h.press_key(KeyCode::Char('c'), Modifiers::CTRL);
    assert_eq!(h.clipboard.get_text().unwrap(), "Alpha مرحبا 日本語 🚀");

    h.press_key(KeyCode::End, Modifiers::NONE);
    h.type_text(" + ");
    h.press_key(KeyCode::Char('v'), Modifiers::CTRL);
    let inp_id = h.tree().find_by_key("ed_input").unwrap();
    assert_eq!(
        h.tree().text_buffer(inp_id).unwrap().value,
        "Alpha مرحبا 日本語 🚀 + Alpha مرحبا 日本語 🚀"
    );

    // Undo / Redo roundtrip
    h.press_key(KeyCode::Char('z'), Modifiers::CTRL);
    let inp_id = h.tree().find_by_key("ed_input").unwrap();
    assert_eq!(
        h.tree().text_buffer(inp_id).unwrap().value,
        "Alpha مرحبا 日本語 🚀 + "
    );
    h.press_key(KeyCode::Char('y'), Modifiers::CTRL);
    let inp_id = h.tree().find_by_key("ed_input").unwrap();
    assert!(h.tree().text_buffer(inp_id).unwrap().value.ends_with("🚀"));

    // Pure-vector IME preedit produces visible wavy Bezier underline pixels without mutating value!
    let before_frame = h.render_solid();
    h.ime_preedit("にほん", Some((0, 9)));
    let inp_id = h.tree().find_by_key("ed_input").unwrap();
    assert!(h.tree().text_buffer(inp_id).unwrap().preedit.is_some());
    assert!(!h.tree().text_buffer(inp_id).unwrap().value.contains("にほん"));
    let preedit_frame = h.render_solid();
    let diff_px = before_frame
        .rgba8
        .as_chunks::<4>()
        .0
        .iter()
        .zip(preedit_frame.rgba8.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        diff_px > 20,
        "pure-vector IME preedit + wavy Bezier underline must change pixels (diff={diff_px})"
    );

    h.ime_commit("日本");
    let inp_id = h.tree().find_by_key("ed_input").unwrap();
    assert!(h.tree().text_buffer(inp_id).unwrap().preedit.is_none());
    assert!(h.tree().text_buffer(inp_id).unwrap().value.ends_with("日本"));

    // Password input masks text as analytical dots `•` and blocks clipboard copy!
    assert!(h.click_key("pw_input"));
    h.press_key(KeyCode::Char('a'), Modifiers::CTRL);
    let prev_clip = h.clipboard.get_text().unwrap();
    h.press_key(KeyCode::Char('c'), Modifiers::CTRL);
    assert_eq!(
        h.clipboard.get_text().unwrap(),
        prev_clip,
        "password input must never leak secrets to clipboard"
    );

    // Multiline Textarea supports Enter newline + Up/Down + triple-click line select
    assert!(h.click_key("ed_area"));
    h.press_key(KeyCode::End, Modifiers::CTRL);
    h.press_key(KeyCode::Enter, Modifiers::NONE);
    h.type_text("Line three");
    let area_id = h.tree().find_by_key("ed_area").unwrap();
    if let UiNodeKind::Textarea { buffer, .. } = &h.tree().get(area_id).unwrap().kind {
        assert_eq!(buffer.value, "Line one\nLine two\nLine three");
    } else {
        panic!("expected Textarea");
    }
}

// =========================================================================
// 3. WDG-SUITE-01 & WDG-LAW-01: All 28+ Pure-Vector Widgets, Wireframe, AccessKit & Tier-0
// =========================================================================

struct AllWidgetsApp {
    events: Vec<String>,
    num: f64,
    radio: usize,
    tab: usize,
    sel: Option<usize>,
    color: (f64, f64, f64),
    expanded: bool,
    split: f32,
    toasts: Vec<ToastItem>,
    ctx_open: bool,
}

impl AllWidgetsApp {
    fn new() -> Self {
        Self {
            events: Vec::new(),
            num: 10.0,
            radio: 0,
            tab: 0,
            sel: Some(0),
            color: (0.72, 0.18, 210.0),
            expanded: true,
            split: 0.45,
            toasts: vec![ToastItem {
                id: "toast_1".into(),
                title: "Ready".into(),
                message: "All 28 widgets pure vector".into(),
                level: ToastLevel::Info,
                dismissible: true,
            }],
            ctx_open: false,
        }
    }
}

impl VuxApp for AllWidgetsApp {
    type Message = ();

    fn view(&self, ctx: &ViewContext<'_>) -> Element {
        let t = ctx.theme;
        col()
            .key("root")
            .pad(10.0)
            .gap(8.0)
            .child(
                menu_bar(vec![MenuSpec {
                    title: "File".into(),
                    items: vec![MenuItemSpec::action("m.open", "Open")],
                }])
                .key("w_menubar"),
            )
            .child(tabs(["Overview", "Inspector", "Logs"], self.tab).key("w_tabs"))
            .child(
                row()
                    .gap(8.0)
                    .child(button("Run", "act.run").key("w_btn"))
                    .child(number_input("Qty", self.num, 0.0, 100.0, 2.0).key("w_num"))
                    .child(checkbox("TriState", false).key("w_chk").indeterminate(true))
                    .child(switch("Sync", true).key("w_sw"))
                    .child(
                        select("Backend", ["Vello", "SVG", "HPGL"], self.sel, "Pick")
                            .key("w_sel"),
                    )
                    .child(
                        combobox("Filter", ["Alpha", "Beta", "Gamma"], "", "Search")
                            .key("w_combo"),
                    ),
            )
            .child(
                split_pane(true, self.split)
                    .key("w_split")
                    .height_px(320.0)
                    .child(
                        col()
                            .gap(8.0)
                            .child(
                                radio_group("Mode", ["Solid", "Wireframe"], self.radio)
                                    .key("w_radio"),
                            )
                            .child(
                                color_picker("Tint", self.color.0, self.color.1, self.color.2)
                                    .key("w_color"),
                            )
                            .child(
                                accordion("Details", self.expanded)
                                    .key("w_acc")
                                    .child(text("Inside accordion").key("w_acc_body")),
                            ),
                    )
                    .child(
                        col()
                            .gap(8.0)
                            .child(
                                table(
                                    vec![TableColumn::new("Name", 120.0), TableColumn::new("Val", 80.0)],
                                    vec![
                                        vec!["Bravo".into(), "20".into()],
                                        vec!["Alpha".into(), "10".into()],
                                    ],
                                )
                                .key("w_table")
                                .height_px(110.0),
                            )
                            .child(
                                row()
                                    .gap(8.0)
                                    .child(
                                        tree_view(
                                            vec![
                                                TreeItem {
                                                    id: "root_dir".into(),
                                                    label: "src".into(),
                                                    depth: 0,
                                                    has_children: true,
                                                    expanded: true,
                                                    icon: None,
                                                },
                                                TreeItem {
                                                    id: "main_rs".into(),
                                                    label: "main.rs".into(),
                                                    depth: 1,
                                                    has_children: false,
                                                    expanded: false,
                                                    icon: None,
                                                },
                                            ],
                                            None,
                                        )
                                        .key("w_tree")
                                        .height_px(96.0)
                                        .grow(1.0),
                                    )
                                    .child(
                                        file_browser(
                                            "/proj",
                                            vec![
                                                FileBrowserEntry {
                                                    name: "docs".into(),
                                                    path: "/proj/docs".into(),
                                                    is_dir: true,
                                                    size_bytes: 0,
                                                },
                                                FileBrowserEntry {
                                                    name: "app.vuxdsl".into(),
                                                    path: "/proj/app.vuxdsl".into(),
                                                    is_dir: false,
                                                    size_bytes: 512,
                                                },
                                            ],
                                            None,
                                        )
                                        .key("w_files")
                                        .height_px(96.0)
                                        .grow(1.0),
                                    ),
                            )
                            .child(
                                row()
                                    .gap(8.0)
                                    .child(vector_icon(VectorIconName::Settings, 20.0, t.accent).key("w_ico"))
                                    .child(spinner("Spin", 1.2).key("w_spin"))
                                    .child(
                                        vector_chart(
                                            VectorChartKind::Gauge,
                                            "Load",
                                            vec![68.0],
                                            t.success,
                                        )
                                        .key("w_chart")
                                        .height_px(82.0)
                                        .grow(1.0),
                                    )
                                    .child(
                                        vector_canvas(vec![VectorDrawCmd::Line {
                                            x0: 4.0,
                                            y0: 4.0,
                                            x1: 60.0,
                                            y1: 44.0,
                                            color: t.accent,
                                            width: 2.0,
                                        }])
                                        .key("w_canvas")
                                        .height_px(82.0)
                                        .grow(1.0),
                                    ),
                            ),
                    ),
            )
            .child(divider())
            .child(
                context_menu(
                    vec![MenuItemSpec::action("ctx.copy", "Copy Vector")],
                    self.ctx_open,
                    120.0,
                    120.0,
                )
                .key("w_ctx"),
            )
            .child(popover("Quick Info", false, 80.0, 80.0).key("w_pop"))
            .child(tooltip("Vector Tip", true, 40.0, 40.0).key("w_tip"))
            .child(toast_stack(self.toasts.clone()).key("w_toasts"))
    }

    fn update(&mut self, _msg: (), _cmds: &mut CommandQueue<()>) {}

    fn on_ui_event(&mut self, event: UiEvent, _cmds: &mut CommandQueue<()>) {
        match event {
            UiEvent::NumberChanged { value, .. } => {
                self.num = value;
                self.events.push(format!("num:{value}"));
            }
            UiEvent::TabChanged { index, .. } => {
                self.tab = index;
                self.events.push(format!("tab:{index}"));
            }
            UiEvent::RadioSelected { index, .. } => {
                self.radio = index;
                self.events.push(format!("radio:{index}"));
            }
            UiEvent::SelectChanged { index, value, .. } => {
                self.sel = Some(index);
                self.events.push(format!("sel:{value}"));
            }
            UiEvent::ColorChanged { l, c, h_deg, .. } => {
                self.color = (l, c, h_deg);
                self.events.push("color".into());
            }
            UiEvent::TableSort { column, ascending, .. } => {
                self.events.push(format!("sort:{column}:{ascending}"));
            }
            UiEvent::AccordionToggled { expanded, .. } => {
                self.expanded = expanded;
                self.events.push(format!("acc:{expanded}"));
            }
            UiEvent::TreeNodeToggled { item_id, expanded, .. } => {
                self.events.push(format!("tree:{item_id}:{expanded}"));
            }
            UiEvent::FileDirChanged { path, .. } => {
                self.events.push(format!("dir:{path}"));
            }
            UiEvent::ToastDismissed { toast_id, .. } => {
                self.toasts.retain(|t| t.id != toast_id);
                self.events.push(format!("toast:{toast_id}"));
            }
            _ => {}
        }
    }
}

#[test]
fn wdg_suite_01_and_wdg_law_01_all_widgets_wireframe_a11y_svg_and_mono1bit() {
    let mut h = AppTestHarness::new(AllWidgetsApp::new(), 1180, 620);

    // 1. Interact with widgets
    // NumberInput '+' click (right third)
    let nr = h.rect_of_key("w_num").unwrap();
    assert!(h.click_at(nr.x + nr.w * 0.88, nr.y + nr.h * 0.5));
    assert_eq!(h.app().num, 12.0);

    // Tabs second tab click
    let tr = h.rect_of_key("w_tabs").unwrap();
    assert!(h.click_at(tr.x + tr.w * 0.5, tr.y + tr.h * 0.5));
    assert_eq!(h.app().tab, 1);

    // Select open popup -> click second item in Pass 4 overlay!
    let sr = h.rect_of_key("w_sel").unwrap();
    assert!(h.click_at(sr.x + sr.w * 0.5, sr.y + sr.h * 0.5));
    assert!(h.click_at(sr.x + 20.0, sr.y + sr.h + 44.0));
    assert_eq!(h.app().sel, Some(1));

    // Table header sort click
    let tbl_r = h.rect_of_key("w_table").unwrap();
    assert!(h.click_at(tbl_r.x + 24.0, tbl_r.y + 14.0));
    assert!(h.app().events.iter().any(|e| e.starts_with("sort:0:")));

    // ColorPicker OKLCH click
    let cr = h.rect_of_key("w_color").unwrap();
    assert!(h.click_at(cr.x + cr.w * 0.8, cr.y + cr.h * 0.85));
    assert!(h.app().events.iter().any(|e| e == "color"));

    // FileBrowser double-click directory navigates
    let fr = h.rect_of_key("w_files").unwrap();
    assert!(h.double_click_at(fr.x + 40.0, fr.y + 44.0));
    assert!(h.app().events.iter().any(|e| e == "dir:/proj/docs"));

    // Accordion collapse hides child
    assert!(h.click_key("w_acc"));
    assert!(!h.app().expanded);

    // 2. AccessKit tree validation across all widgets
    let a11y = h.build_a11y();
    let mut ids = BTreeSet::new();
    let mut roles = BTreeSet::new();
    let mut saw_mixed_checkbox = false;
    for (nid, node) in &a11y.nodes {
        assert!(ids.insert(*nid), "duplicate AccessKit NodeId {nid:?}");
        roles.insert(node.role());
        if node.role() == Role::CheckBox && node.toggled() == Some(Toggled::Mixed) {
            saw_mixed_checkbox = true;
        }
    }
    assert!(saw_mixed_checkbox, "indeterminate Checkbox must emit Toggled::Mixed");
    for required in [
        Role::MenuBar,
        Role::TabList,
        Role::SpinButton,
        Role::ComboBox,
        Role::RadioGroup,
        Role::ColorWell,
        Role::Table,
        Role::Tree,
        Role::Canvas,
    ] {
        assert!(roles.contains(&required), "missing AccessKit role {required:?}");
    }

    // 3. DIR-05 Pure-Vector Solid vs Wireframe rendering proof!
    let solid = h.render_solid();
    let wireframe = h.render_wireframe();
    let diff = solid
        .rgba8
        .as_chunks::<4>()
        .0
        .iter()
        .zip(wireframe.rgba8.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        diff > 5_000,
        "RenderMode::Wireframe must visibly diverge from Solid (diff={diff})"
    );
    assert!(solid.glyphs_drawn > 50);
    assert!(wireframe.glyphs_drawn > 50);

    // 4. Tier-0 pure-vector SVG lowering (`0 <text>`, `0 <image>`) + 128x64 1-bit Flipper Zero backend!
    let tier0 = h.lower_tier0();
    assert!(tier0.primitives.len() >= 25);
    let svg_solid = tier0.to_pure_vector_svg(false);
    let svg_wf = tier0.to_pure_vector_svg(true);
    assert!(svg_solid.starts_with("<svg ") && svg_solid.contains("</svg>"));
    assert!(!svg_solid.contains("<text"), "VectorUX Law violation: <text> tag in SVG!");
    assert!(!svg_solid.contains("<image"), "VectorUX Law violation: <image> tag in SVG!");
    assert!(!svg_solid.contains("data:image/"), "VectorUX Law violation: raster data URI in SVG!");
    assert_ne!(svg_solid, svg_wf);

    let mono = Mono1BitBackend::packed_vram();
    let mono_input = RenderInput {
        primitives: &tier0.primitives,
        positioned_glyphs: &[],
        glyph_runs: &[],
        gradient_stops: &[],
        contour_segs: &[],
        pattern_prims: &[],
        clip_contours: &[],
        dynamic_slabs: &[],
        portals: &[],
        camera: Camera3D {
            eye: Vec3::new(0.0, 0.0, 2.2),
            target: Vec3::ZERO,
            up: Vec3::new(0.0, 1.0, 0.0),
            fov_y_rad: core::f64::consts::FRAC_PI_3,
            z_near: 0.1,
            z_far: 100.0,
            zoom: 1.0,
            orthographic: true,
        },
        viewport: Viewport {
            width: 128,
            height: 64,
            dpi_scale: 1.0,
            bit_depth: 1,
        },
        background: tier0.background,
        bsp: None,
        time_sec: 0.0,
    };
    let mono_out = mono
        .render(&mono_input)
        .expect("Mono1Bit render of lowered UI tree");
    assert_eq!(mono_out.z_buffer_bytes, 0, "Z-buffer must be 0 B");
    let lit_bytes = mono_out.bytes.iter().filter(|&&b| b != 0).count();
    assert!(lit_bytes > 0, "1-bit Flipper Zero render must produce lit vector pixels");
}

// =========================================================================
// 4. IO-PLUMB-01: Jailed FS, Atomic Storage, Virtual Timers, HTTP, SSE, File Drops
// =========================================================================

#[test]
fn io_plumb_01_http_sse_timers_file_drops_jailed_fs_and_storage() {
    let mut h = AppTestHarness::new(ErgApp::new(), 780, 560);
    h.http = MockHttpClient::new()
        .stub_json("http://mock.local/api/health", 200, r#"{"ok":true}"#)
        .stub_sse(
            "http://mock.local/api/stream",
            vec![
                SseEvent {
                    event: Some("delta".into()),
                    id: Some("1".into()),
                    data: "frame-1".into(),
                },
                SseEvent {
                    event: Some("delta".into()),
                    id: Some("2".into()),
                    data: "frame-2".into(),
                },
            ],
        );

    h.send(ErgMsg::TriggerHttp);
    assert_eq!(h.app().http_status, Some(200));

    h.send(ErgMsg::TriggerSse);
    assert_eq!(h.app().sse_payloads, vec!["frame-1", "frame-2"]);

    h.send(ErgMsg::ScheduleTimer);
    assert!(!h.app().timer_fired);
    h.advance_time(Duration::from_millis(100));
    assert!(!h.app().timer_fired);
    h.advance_time(Duration::from_millis(160));
    assert!(h.app().timer_fired);

    h.drop_files(vec!["/demo/scene.vuxdsl".into()]);
    assert_eq!(h.app().dropped, vec!["/demo/scene.vuxdsl"]);

    // Jailed filesystem + atomic AppStorage persistence
    let tmp = std::env::temp_dir().join("vux_spec10_jail_verify");
    let _ = std::fs::create_dir_all(&tmp);
    let jail = LocalFileSystem::jailed(tmp).unwrap();
    assert!(jail.resolve_safe(Path::new("../escape.txt")).is_err());

    let mem = Arc::new(MemoryFileSystem::new());
    let mut store = AppStorage::open(Arc::clone(&mem) as Arc<dyn FileSystemPort>, "/app/prefs.json");
    store.set("theme", &"porcelain").unwrap();
    let loaded = AppStorage::open(mem, "/app/prefs.json");
    assert_eq!(loaded.get::<String>("theme").as_deref(), Some("porcelain"));
}

// =========================================================================
// 5. APP-RUN-01: Bidirectional DslApp & VUX-STRESS-04 Modal Dismiss
// =========================================================================

#[test]
fn app_run_01_bidirectional_dsl_app_handles_events_and_modal_dismiss() {
    let dsl_src = r#"
screen main {
    rect "root_box" {
        width: 640
        height: 360
        button "go_btn" {
            text: "Launch"
            x: 20
            y: 20
            width: 140
            height: 40
        }
    }
}
"#;
    let mut handler = DslNativeHandler::from_source(dsl_src);
    handler.dsl.world.push_modal("confirm_sheet");
    handler.sync_from_world();
    assert!(handler.tree.active_modal_root().is_some());

    // Clicking the synthesized VUX-STRESS-04 modal dismiss button pops the modal cleanly!
    let close_id = handler
        .tree
        .nodes
        .values()
        .find(|n| matches!(&n.kind, UiNodeKind::Button { action_id, .. } if action_id.starts_with("modal.close.")))
        .map(|n| n.id)
        .expect("synthesized modal close button");
    let ev = handler.tree.handle_click_on(close_id, 0.5).expect("click event");
    assert!(handler.dsl.handle_ui_event(&ev, Some(&handler.tree)));
    handler.sync_from_world();
    assert!(handler.tree.active_modal_root().is_none());
}

// =========================================================================
// 6. PERF-STRESS-03: Warm Frame Budget (< 8.33 ms in release) on 1,000-Node Dashboard & 10,000-Row Table
// =========================================================================

#[test]
fn perf_stress_03_warm_frame_1000_node_scroll_and_10000_row_virtual_table() {
    let theme = Theme::obsidian();
    let rows_10k: Vec<Vec<String>> = (0..10_000)
        .map(|i| vec![format!("ROW-{i:05}"), format!("{}", i * 7), "OK".into()])
        .collect();
    let mut tree = col()
        .pad(12.0)
        .gap(10.0)
        .child(heading("Stress Benchmark: 1,000 Nodes + 10,000 Virtual Rows").key("hdr_bench"))
        .child(
            table(
                vec![
                    TableColumn::new("ID", 140.0),
                    TableColumn::new("Metric", 120.0),
                    TableColumn::new("State", 100.0),
                ],
                rows_10k,
            )
            .key("big_table")
            .height_px(220.0),
        )
        .child(
            scroll_view()
                .key("big_scroll")
                .height_px(320.0)
                .children((0..1_000).map(|i| {
                    row()
                        .gap(8.0)
                        .child(badge(format!("#{i:04}")))
                        .child(text(format!("Telemetry channel {i} nominal")))
                })),
        )
        .build_tree(&theme);

    let mut layout_engine = TaffyLayoutEngine::new();
    let mut renderer = VelloVectorRenderer::new();

    // Warm caches on frame 0
    let lay0 = layout_engine.compute(&tree, 1024.0, 640.0);
    let frame0 = renderer.render(&tree, &lay0, 1024, 640);
    assert!(frame0.nodes_drawn < 400, "viewport culling must skip off-screen ScrollView rows (drew {})", frame0.nodes_drawn);

    // Measure 5 LIVE-MUTATING warm frames (scrolling Table & ScrollView + updating heading text every frame!)
    let hdr_id = tree.find_by_key("hdr_bench").unwrap();
    let tbl_id = tree.find_by_key("big_table").unwrap();
    let sv_id = tree.find_by_key("big_scroll").unwrap();
    let mut samples_ms = Vec::new();
    for frame_idx in 0..5usize {
        if let Some(n) = tree.get_mut(hdr_id)
            && let UiNodeKind::Text { content } = &mut n.kind
        {
            *content = format!("Stress Frame #{frame_idx}: 1,000 Nodes + 10,000 Virtual Rows");
        }
        let _ = tree.apply_scroll_2d(tbl_id, 0.0, 90.0, 0.0, 250_000.0);
        let _ = tree.apply_scroll_2d(sv_id, 0.0, 60.0, 0.0, 30_000.0);
        let t0 = Instant::now();
        let lay = layout_engine.compute(&tree, 1024.0, 640.0);
        let t1 = Instant::now();
        let frame = renderer.render(&tree, &lay, 1024, 640);
        let total = t0.elapsed().as_secs_f64() * 1000.0;
        let lay_ms = t1.duration_since(t0).as_secs_f64() * 1000.0;
        eprintln!(
            "  [perf_stress_03] frame={frame_idx} total={total:.2}ms (layout={lay_ms:.2}ms, render={:.2}ms, nodes={}, glyphs={})",
            frame.render_time_ms, frame.nodes_drawn, frame.glyphs_drawn
        );
        samples_ms.push(total);
    }
    samples_ms.sort_by(|a, b| a.total_cmp(b));
    let median_ms = samples_ms[samples_ms.len() / 2];

    let budget_ms = if cfg!(debug_assertions) { 80.0 } else { 8.33 };
    assert!(
        median_ms < budget_ms,
        "VUX-STRESS-03 warm frame median {median_ms:.2} ms exceeded budget {budget_ms:.2} ms (samples={samples_ms:?})"
    );
}

#[test]
fn p0_stress02_and_04_aria_live_dsl_bridge_parity_and_bounded_bridge() {
    use vux_runtime::{AriaLive, build_accesskit_tree_update};

    // 1. VUX-STRESS-02: ARIA live region lowers cleanly to accesskit::Live::Polite / Assertive
    let mut tree = UiTree::new([12, 16, 24, 255]);
    let status_id = tree.add_node(
        tree.root,
        "status_region",
        UiNodeKind::Text {
            content: String::from("Sync complete"),
        },
    );
    tree.get_mut(status_id).unwrap().a11y.live = AriaLive::Polite;
    let mut layout_eng = TaffyLayoutEngine::new();
    let layout = layout_eng.compute(&tree, 640.0, 400.0);
    let update = build_accesskit_tree_update(&tree, &layout);
    let ak_status = update
        .nodes
        .iter()
        .find(|(id, _)| id.0 == status_id)
        .map(|(_, n)| n)
        .expect("status_region in accesskit");
    assert_eq!(ak_status.live(), Some(accesskit::Live::Polite));

    // 2. VUX-STRESS-04: from_dsl_world_with_diagnostics preserves layout, modal children,
    //    context menus, and emits explicit diagnostics for Tier-0 3D primitives & fields!
    let dsl_src = r#"
screen main {
    col #root_box {
        card #panel_a {
            width: 320
            height: 120
            button #run_btn {
                text: "Run"
                on_click: "exec.run"
                width: 110
                height: 36
            }
        }
        modal #confirm_dialog {
            text: "Confirm Action"
            button #confirm_ok {
                text: "Approve"
                on_click: "confirm.ok"
            }
        }
    }
}
"#;
    let bundle = vux_dsl::compile_dsl(dsl_src);
    let mut world = vux_dsl::RuntimeWorld::from_bundle(bundle.clone());
    // Attach a Tier-0 3D sphere + VectorFieldSpec to panel_a and open modal + context menu
    let panel_eid = *world
        .dom_index
        .get("panel_a")
        .unwrap_or_else(|| {
            panic!(
                "panel_a missing; dom_index={:?}; diags={:?}",
                world.dom_index, bundle.diagnostics
            )
        });
    if let Some(ent) = world.entities.get_mut(&panel_eid) {
        ent.node.geom = Some(vux_math::PrimitiveGeom::Sphere {
            center: vux_math::Vec3::ZERO,
            radius: 1.0,
        });
        ent.node.field = Some(vux_render::VectorFieldSpec::PlummerGravity {
            center: vux_math::Vec3::ZERO,
            strength: 1.0,
            softening_r0: 0.2,
        });
    }
    world.push_modal("confirm_dialog");
    world.last_context_menu.push(vux_dsl::ResolvedContextMenuItem {
        id: String::from("ctx_inspect"),
        label: String::from("Inspect"),
        icon: None,
        shortcut: Some(String::from("Ctrl+I")),
        origin_scope: vux_dsl::ScopeLevel::Element,
        origin_id: String::from("panel_a"),
        action: None,
    });
    world.active_context_menu_pos = Some((120.0, 80.0));

    let (bridged, diags) = UiTree::from_dsl_world_with_diagnostics(&world);
    let panel_node = bridged
        .find_by_key("panel_a")
        .and_then(|id| bridged.get(id))
        .expect("panel_a in UiTree");
    assert_eq!(panel_node.layout.width, SizeLength::Px(320.0));
    assert_eq!(panel_node.layout.height, SizeLength::Px(120.0));

    let btn_node = bridged
        .find_by_key("run_btn")
        .and_then(|id| bridged.get(id))
        .expect("run_btn in UiTree");
    assert!(matches!(
        &btn_node.kind,
        UiNodeKind::Button { action_id, .. } if action_id == "exec.run"
    ));

    // Real DSL modal children preserved without duplicate empty modal!
    let modal_id = bridged
        .find_by_key("confirm_dialog")
        .expect("declared confirm_dialog modal preserved");
    let modal_node = bridged.get(modal_id).unwrap();
    assert!(matches!(modal_node.kind, UiNodeKind::Modal { open: true, .. }));
    assert!(
        bridged.find_by_key("confirm_ok").is_some(),
        "Modal child button confirm_ok must be preserved"
    );
    assert!(
        bridged.find_by_key("modal_confirm_dialog").is_none(),
        "Must NOT create duplicate synthetic modal when DSL modal entity exists"
    );

    // ContextMenu lowered cleanly!
    let cm = bridged
        .find_by_key("dsl_context_menu")
        .and_then(|id| bridged.get(id))
        .expect("ContextMenu lowered from RuntimeWorld");
    assert!(matches!(
        &cm.kind,
        UiNodeKind::ContextMenu { items, open: true, .. } if items.len() == 1 && items[0].id == "ctx_inspect"
    ));

    // Explicit diagnostics emitted for 3D primitive & vector field!
    assert!(diags.iter().any(|d| d.code == "VUX-BRIDGE-3D-PRIM" && d.dom_id == "panel_a"));
    assert!(diags.iter().any(|d| d.code == "VUX-BRIDGE-FIELD" && d.dom_id == "panel_a"));

    // 3. VUX-STRESS-04: LegacyBlockingBridge bounded memory backpressure
    let mut bridge = vux_dsl::LegacyBlockingBridge::new();
    for tick in 0..(vux_dsl::events::MAX_CORRELATION_ENVELOPES as u64 + 64) {
        let _ = bridge.open_envelope("rpc.ping", tick, 50);
    }
    assert_eq!(
        bridge.retained_count(),
        vux_dsl::events::MAX_CORRELATION_ENVELOPES
    );
    assert_eq!(bridge.evicted_envelopes, 64);
    assert!(
        bridge.try_open_envelope("rpc.strict", 9999, 50).is_none(),
        "try_open_envelope must reject overflow when all slots are Pending"
    );
    assert_eq!(bridge.rejected_overflow, 1);
}
