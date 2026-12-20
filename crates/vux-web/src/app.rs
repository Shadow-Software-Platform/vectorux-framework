//! Domain-1 Web Replacement Workbench Application (`VuxApp`) (`VUX-SPEC-11`, R3.1).

use vux_math::MotionProfile;
use vux_runtime::builder::{
    ButtonVariant, Element, badge, button, button_secondary, col, divider, input, modal,
    row, scroll_view, text, toast_stack,
};
use vux_runtime::keymap::{KeyChord, KeyCode, KeyMap};
use vux_runtime::scene::{AlignMode, JustifyMode, UiEvent, UiNodeId, UiTree};
use vux_runtime::theme::Theme;
use vux_runtime::{CommandQueue, ViewContext, VuxApp};
use vux_semantic::{
    ChoreographyClock, CommandItem, CommandRegistry, FieldValue, FocusTrapFrame, FocusTrapStack,
    PerceptualFocusRig, UndoStack, WizardCheckpoint,
};

use crate::forms::WebWizardController;
use crate::grid::{WebBreakpoint, WebColumn, WebContainer, WebContainerKind, WebRow};

/// Typed messages driving [`WebReplacementApp`].
#[derive(Debug, Clone)]
pub enum WebMsg {
    ToggleWireframe,
    ToggleContainerKind,
    CycleMotionProfile,
    SetMotionProfile(MotionProfile),
    TogglePalette,
    RunCommand(String),
    WizardNext,
    WizardSubmit,
    WizardJump(String),
    WizardReset,
    ConfirmModalAccept,
    ConfirmModalCancel,
    DismissToast(String),
}

/// Reversible wizard transition command stored in [`UndoStack`].
#[derive(Debug, Clone, PartialEq)]
pub struct WizardUndoStep {
    pub before: WizardCheckpoint,
    pub after: WizardCheckpoint,
}

/// Complete native pure-vector Web Replacement Workbench showcasing:
/// - Bootstrap-class 8-column responsive grid (`WebContainer`/`WebRow`/`WebColumn`)
/// - Nested 8-column subgrid contained inside parent tracks
/// - Constraint-validated multi-step wizard (`WebWizardController`)
/// - `Primary+K` fuzzy command palette (`CommandRegistry`)
/// - `FocusTrapStack` modal trapping, `UndoStack` checkpoints, `RenderMode::Wireframe`, and `K-P-4` `MotionProfile`
pub struct WebReplacementApp {
    pub wizard: WebWizardController,
    pub container_kind: WebContainerKind,
    pub wireframe: bool,
    pub clock: ChoreographyClock,
    pub focus_rig: PerceptualFocusRig,
    pub commands: CommandRegistry,
    pub palette_open: bool,
    pub palette_query: String,
    pub focus_traps: FocusTrapStack,
    pub undo_stack: UndoStack<WizardUndoStep>,
    pub last_restored_focus_id: Option<UiNodeId>,
    pub last_restored_focus_key: Option<String>,
}

impl Default for WebReplacementApp {
    fn default() -> Self {
        Self::new()
    }
}

impl WebReplacementApp {
    pub fn new() -> Self {
        let mut commands = CommandRegistry::new();
        for (id, label, cat, shortcut) in [
            ("view.wireframe", "Toggle Wireframe Inspection", "View", Some("Ctrl+W")),
            ("view.container", "Toggle Container Standard / Fluid", "Layout", None),
            ("motion.cycle", "Cycle Motion Profile (Full / Reduce / Still)", "Accessibility", None),
            ("wizard.next", "Wizard: Next Step / Validate", "Form", None),
            ("wizard.reset", "Wizard: Reset All Fields", "Form", None),
            ("edit.undo_step", "Wizard: Undo Last Checkpoint", "Edit", None),
            ("edit.redo_step", "Wizard: Redo Checkpoint", "Edit", None),
        ] {
            commands.register(CommandItem {
                id: String::from(id),
                label: String::from(label),
                category: String::from(cat),
                shortcut: shortcut.map(String::from),
            });
        }

        let wizard = WebWizardController::default();
        let undo_stack = UndoStack::default();

        Self {
            wizard,
            container_kind: WebContainerKind::Standard,
            wireframe: false,
            clock: ChoreographyClock::new(MotionProfile::Full, false),
            focus_rig: PerceptualFocusRig::default(),
            commands,
            palette_open: false,
            palette_query: String::new(),
            focus_traps: FocusTrapStack::new(),
            undo_stack,
            last_restored_focus_id: None,
            last_restored_focus_key: None,
        }
    }

    fn restore_focus_frame(
        &mut self,
        frame: Option<FocusTrapFrame>,
        fallback_key: &str,
        cmds: &mut CommandQueue<WebMsg>,
    ) {
        if let Some(f) = frame {
            self.last_restored_focus_id = Some(f.return_focus_id);
            let key = f
                .return_focus_key
                .unwrap_or_else(|| fallback_key.to_string());
            self.last_restored_focus_key = Some(key.clone());
            cmds.set_focus_key(key);
        }
    }

    /// Constructs the responsive 8-column dashboard + nested subgrid + wizard container.
    pub fn build_web_container(&self) -> WebContainer {
        let kpi_row = WebRow::new()
            .key("kpi_row")
            .gutter(16.0)
            .col(
                WebColumn::with_key("kpi_alpha")
                    .xs(8)
                    .sm(4)
                    .md(3)
                    .lg(2)
                    .order_xs(0)
                    .order_md(2)
                    .card_surface(true)
                    .pad(10.0)
                    .min_height(64.0)
                    .child(text("Throughput").font_size(12.0).muted())
                    .child(text("99.94%").font_size(16.0).font_weight(700.0)),
            )
            .col(
                WebColumn::with_key("kpi_beta")
                    .xs(8)
                    .sm(4)
                    .md(3)
                    .lg(2)
                    .order_xs(1)
                    .order_md(1)
                    .card_surface(true)
                    .pad(10.0)
                    .min_height(64.0)
                    .child(text("Active Regions").font_size(12.0).muted())
                    .child(text("3 Clusters").font_size(16.0).font_weight(700.0)),
            )
            .col(
                WebColumn::with_key("kpi_gamma")
                    .xs(8)
                    .sm(4)
                    .md(2)
                    .lg(2)
                    .offset_lg(1)
                    .order_xs(2)
                    .order_md(3)
                    .card_surface(true)
                    .pad(10.0)
                    .min_height(64.0)
                    .child(text("SLA Gate").font_size(12.0).muted())
                    .child(text("0 B Z-Buf").font_size(15.0).font_weight(700.0)),
            );

        let nested_subgrid = WebRow::new()
            .key("nested_row")
            .gutter(12.0)
            .col(
                WebColumn::with_key("nested_left")
                    .xs(8)
                    .md(4)
                    .card_surface(true)
                    .pad(8.0)
                    .min_height(52.0)
                    .child(text("Sub A").font_size(12.0).font_weight(600.0))
                    .child(text("4/8 md").font_size(12.0).muted()),
            )
            .col(
                WebColumn::with_key("nested_right")
                    .xs(8)
                    .md(4)
                    .card_surface(true)
                    .pad(8.0)
                    .min_height(52.0)
                    .child(text("Sub B").font_size(12.0).font_weight(600.0))
                    .child(text("4/8 md").font_size(12.0).muted()),
            );

        let main_row = WebRow::new()
            .key("workspace_row")
            .gutter(16.0)
            .col(
                WebColumn::with_key("subgrid_panel")
                    .xs(8)
                    .md(3)
                    .lg(3)
                    .card_surface(true)
                    .pad(10.0)
                    .min_height(160.0)
                    .child(text("Nested 8-Col Subgrid").font_size(14.0).font_weight(700.0))
                    .child(
                        text(format!(
                            "Motion: {:?} (px={:.1})",
                            self.clock.effective_profile(),
                            self.clock.parallax_scale()
                        ))
                        .key("motion_status_text")
                        .font_size(12.0)
                        .muted(),
                    )
                    .nest(nested_subgrid),
            )
            .col(
                WebColumn::with_key("wizard_panel")
                    .xs(8)
                    .md(5)
                    .lg(5)
                    .card_surface(true)
                    .pad(12.0)
                    .min_height(240.0)
                    .child(self.wizard.view_panel()),
            );

        WebContainer::new(self.container_kind)
            .key("web_container")
            .gutter(16.0)
            .row(kpi_row)
            .row(main_row)
    }

    fn execute_command(&mut self, cmd_id: &str, cmds: &mut CommandQueue<WebMsg>) {
        match cmd_id {
            "view.wireframe" => cmds.emit(WebMsg::ToggleWireframe),
            "view.container" => cmds.emit(WebMsg::ToggleContainerKind),
            "motion.cycle" => cmds.emit(WebMsg::CycleMotionProfile),
            "wizard.next" => cmds.emit(WebMsg::WizardNext),
            "wizard.reset" => cmds.emit(WebMsg::WizardReset),
            "edit.undo_step" => {
                if let Some(step) = self.undo_stack.undo().cloned() {
                    let _ = self.wizard.restore(&step.before);
                }
            }
            "edit.redo_step" => {
                if let Some(step) = self.undo_stack.redo().cloned() {
                    let _ = self.wizard.restore(&step.after);
                }
            }
            _ => {}
        }
        self.palette_open = false;
        let frame = self.focus_traps.pop_trap();
        self.restore_focus_frame(frame, "btn_palette", cmds);
    }

    fn open_palette(&mut self, return_focus_id: UiNodeId, return_focus_key: impl Into<String>) {
        self.palette_open = true;
        self.palette_query.clear();
        self.focus_traps
            .push_trap_with_key("palette_modal", return_focus_id, return_focus_key);
    }

    fn close_palette(&mut self, cmds: &mut CommandQueue<WebMsg>) {
        self.palette_open = false;
        let frame = self.focus_traps.pop_trap();
        self.restore_focus_frame(frame, "btn_palette", cmds);
    }
}

impl VuxApp for WebReplacementApp {
    type Message = WebMsg;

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
        } else if self.wizard.confirm_modal_open {
            Some("confirm_modal")
        } else {
            None
        }
    }

    fn view(&self, ctx: &ViewContext<'_>) -> Element {
        let bp_label = WebBreakpoint::from_viewport_width(ctx.viewport_w as f64)
            .map(|b| b.label())
            .unwrap_or("xs (<576)");
        let container_label = match self.container_kind {
            WebContainerKind::Standard => "Std",
            WebContainerKind::Fluid => "Fluid",
        };
        let motion_label = match self.clock.effective_profile() {
            MotionProfile::Full => "Motion: Full",
            MotionProfile::Reduce => "Motion: Reduce",
            MotionProfile::Still => "Motion: Still",
        };

        let header = row()
            .key("web_header")
            .width_pct(100.0)
            .pad_xy(12.0, 8.0)
            .gap(8.0)
            .wrap(true)
            .justify(JustifyMode::SpaceBetween)
            .align(AlignMode::Center)
            .bg([20, 26, 40, 255])
            .child(
                row()
                    .gap(8.0)
                    .wrap(true)
                    .child(text("VectorUX Web").font_size(18.0).font_weight(700.0))
                    .child(
                        badge(bp_label)
                            .key("bp_badge")
                            .bg([30, 62, 128, 255])
                            .text_color([242, 246, 255, 255]),
                    ),
            )
            .child(
                row()
                    .gap(6.0)
                    .wrap(true)
                    .child(
                        button_secondary(
                            if self.wireframe { "Solid" } else { "Wireframe" },
                            "view.wireframe",
                        )
                        .key("btn_wireframe"),
                    )
                    .child(
                        button_secondary(format!("Grid: {container_label}"), "view.container")
                            .key("btn_container"),
                    )
                    .child(button_secondary(motion_label, "motion.cycle").key("btn_motion"))
                    .child(button("Cmd+K", "palette.toggle").key("btn_palette")),
            );

        let web_grid_el = self.build_web_container().lower_safe(ctx.viewport_w as f64);

        let body = scroll_view()
            .key("main_scroll")
            .width_pct(100.0)
            .grow(1.0)
            .pad(0.0)
            .align(AlignMode::Center)
            .child(web_grid_el);

        let modal_w = (ctx.viewport_w - 32.0).clamp(300.0, 480.0);

        // Confirmation Modal (never exposes cleartext password!)
        let email_val = match self.wizard.form.get("email").map(|s| &s.value) {
            Some(FieldValue::Text(s)) => s.clone(),
            _ => String::new(),
        };
        let secret_len = match self.wizard.form.get("access_secret").map(|s| &s.value) {
            Some(FieldValue::Text(s)) => s.chars().count(),
            _ => 0,
        };
        let masked_secret: String = core::iter::repeat_n('\u{2022}', secret_len).collect();

        let confirm_modal_el = modal(
            "Confirm Provisioning",
            self.wizard.confirm_modal_open,
            [6, 10, 18, 210],
        )
        .key("confirm_modal")
        .width_px(modal_w)
        .child(
            col()
                .gap(6.0)
                .child(text(format!("Email: {email_val}")).key("confirm_email_txt"))
                .child(text(format!("Passphrase: {masked_secret}")).key("confirm_secret_txt"))
                .child(
                    row()
                        .gap(8.0)
                        .child(
                            button("Confirm Submit", "modal.confirm")
                                .key("btn_modal_confirm")
                                .variant(ButtonVariant::Success),
                        )
                        .child(
                            button_secondary("Cancel", "modal.cancel").key("btn_modal_cancel"),
                        ),
                ),
        );

        // Command Palette Modal (`Primary+K`)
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

        let palette_modal_el = modal(
            "Command Palette",
            self.palette_open,
            [6, 10, 18, 210],
        )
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
                .child(button_secondary("Close (Esc)", "palette.close").key("btn_palette_close")),
        );

        col()
            .key("root")
            .width_pct(100.0)
            .height_pct(100.0)
            .pad(0.0)
            .gap(8.0)
            .child(header)
            .child(body)
            .child(toast_stack(self.wizard.toasts.clone()).key("web_toasts"))
            .child(confirm_modal_el)
            .child(palette_modal_el)
    }

    fn update(&mut self, msg: Self::Message, cmds: &mut CommandQueue<Self::Message>) {
        match msg {
            WebMsg::ToggleWireframe => {
                self.wireframe = !self.wireframe;
                cmds.set_wireframe(self.wireframe);
            }
            WebMsg::ToggleContainerKind => {
                self.container_kind = match self.container_kind {
                    WebContainerKind::Standard => WebContainerKind::Fluid,
                    WebContainerKind::Fluid => WebContainerKind::Standard,
                };
            }
            WebMsg::CycleMotionProfile => {
                self.clock.app_profile = match self.clock.app_profile {
                    MotionProfile::Full => MotionProfile::Reduce,
                    MotionProfile::Reduce => MotionProfile::Still,
                    MotionProfile::Still => MotionProfile::Full,
                };
            }
            WebMsg::SetMotionProfile(profile) => {
                self.clock.app_profile = profile;
            }
            WebMsg::TogglePalette => {
                if self.palette_open {
                    self.close_palette(cmds);
                } else {
                    self.open_palette(1, "btn_palette");
                }
            }
            WebMsg::RunCommand(cmd_id) => {
                self.execute_command(&cmd_id, cmds);
            }
            WebMsg::WizardNext => {
                let before = self.wizard.checkpoint();
                if let Ok(true) = self.wizard.try_advance() {
                    let after = self.wizard.checkpoint();
                    self.undo_stack.push(WizardUndoStep { before, after });
                }
            }
            WebMsg::WizardSubmit => {
                let _ = self
                    .wizard
                    .try_submit_with_trap(&mut self.focus_traps, 1);
            }
            WebMsg::WizardJump(step_id) => {
                let _ = self.wizard.jump_to(&step_id);
            }
            WebMsg::WizardReset => {
                let before = self.wizard.checkpoint();
                let _ = self.wizard.reset();
                let after = self.wizard.checkpoint();
                self.undo_stack.push(WizardUndoStep { before, after });
            }
            WebMsg::ConfirmModalAccept => {
                let frame = self.wizard.confirm_submit_frame(&mut self.focus_traps);
                self.restore_focus_frame(frame, "btn_wizard.submit", cmds);
            }
            WebMsg::ConfirmModalCancel => {
                let frame = self.wizard.cancel_confirm_modal_frame(&mut self.focus_traps);
                self.restore_focus_frame(frame, "btn_wizard.submit", cmds);
            }
            WebMsg::DismissToast(id) => {
                self.wizard.dismiss_toast(&id);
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
                "view.wireframe" => cmds.emit(WebMsg::ToggleWireframe),
                "view.container" => cmds.emit(WebMsg::ToggleContainerKind),
                "motion.cycle" => cmds.emit(WebMsg::CycleMotionProfile),
                "palette.toggle" => {
                    if self.palette_open {
                        self.close_palette(cmds);
                    } else {
                        let ret_key = tree.key_of(node_id).unwrap_or("btn_palette").to_string();
                        self.open_palette(node_id, ret_key);
                    }
                }
                "palette.close" => self.close_palette(cmds),
                "wizard.next" => cmds.emit(WebMsg::WizardNext),
                "wizard.submit" => {
                    let _ = self
                        .wizard
                        .try_submit_with_trap(&mut self.focus_traps, node_id);
                }
                "wizard.reset" => cmds.emit(WebMsg::WizardReset),
                "modal.confirm" => cmds.emit(WebMsg::ConfirmModalAccept),
                "modal.cancel" => cmds.emit(WebMsg::ConfirmModalCancel),
                other if other.starts_with("wizard.jump.") => {
                    let step = other.trim_start_matches("wizard.jump.");
                    cmds.emit(WebMsg::WizardJump(step.to_string()));
                }
                other if other.starts_with("cmd.exec.") => {
                    let cmd = other.trim_start_matches("cmd.exec.");
                    cmds.emit(WebMsg::RunCommand(cmd.to_string()));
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
                "view.wireframe" => cmds.emit(WebMsg::ToggleWireframe),
                "modal.escape" => {
                    if self.palette_open {
                        self.close_palette(cmds);
                    } else if self.wizard.confirm_modal_open {
                        let frame = self.wizard.cancel_confirm_modal_frame(&mut self.focus_traps);
                        self.restore_focus_frame(frame, "btn_wizard.submit", cmds);
                    }
                }
                _ => {}
            },
            UiEvent::ModalClosed { .. } => {
                if self.palette_open {
                    self.close_palette(cmds);
                } else if self.wizard.confirm_modal_open {
                    let frame = self.wizard.cancel_confirm_modal_frame(&mut self.focus_traps);
                    self.restore_focus_frame(frame, "btn_wizard.submit", cmds);
                }
            }
            UiEvent::ToastDismissed { toast_id, .. } => {
                self.wizard.dismiss_toast(&toast_id);
            }
            UiEvent::TextChanged { node_id, value } => {
                if let Some(key) = tree.key_of(node_id) {
                    if key == "palette_search" {
                        self.palette_query = value;
                    } else if let Some(fid) = key.strip_prefix("field_") {
                        let _ = self.wizard.set_field_value(fid, FieldValue::Text(value));
                    }
                }
            }
            UiEvent::Toggle { node_id, checked } => {
                if let Some(key) = tree.key_of(node_id)
                    && let Some(fid) = key.strip_prefix("field_")
                {
                    let _ = self.wizard.set_field_value(fid, FieldValue::Bool(checked));
                }
            }
            UiEvent::NumberChanged { node_id, value }
            | UiEvent::SliderChanged { node_id, value } => {
                if let Some(key) = tree.key_of(node_id)
                    && let Some(fid) = key.strip_prefix("field_")
                {
                    let _ = self.wizard.set_field_value(fid, FieldValue::Number(value));
                }
            }
            UiEvent::RadioSelected { node_id, index, .. } => {
                if let Some(key) = tree.key_of(node_id)
                    && let Some(fid) = key.strip_prefix("field_")
                {
                    let _ = self
                        .wizard
                        .set_field_value(fid, FieldValue::OptionIndex(Some(index)));
                }
            }
            UiEvent::SelectChanged {
                node_id,
                index,
                value,
            } => {
                if let Some(key) = tree.key_of(node_id)
                    && let Some(fid) = key.strip_prefix("field_")
                {
                    let val = match self.wizard.form.spec(fid).map(|s| &s.kind) {
                        Some(vux_semantic::SemanticFieldKind::SearchChoice { .. }) => {
                            FieldValue::Text(value)
                        }
                        _ => FieldValue::OptionIndex(Some(index)),
                    };
                    let _ = self.wizard.set_field_value(fid, val);
                }
            }
            UiEvent::ColorChanged {
                node_id,
                l,
                c,
                h_deg,
                alpha,
                ..
            } => {
                if let Some(key) = tree.key_of(node_id)
                    && let Some(fid) = key.strip_prefix("field_")
                {
                    let _ = self
                        .wizard
                        .set_field_value(fid, FieldValue::ColorOklch([l, c, h_deg, alpha]));
                }
            }
            _ => {}
        }
    }
}
