//! Web Forms & Conditional Multi-Step Wizard built atop `vux_semantic::forms` (`REQ-SEM-02`).

use vux_runtime::builder::{Element, badge, button, button_secondary, card, col, divider, row, text};
use vux_runtime::scene::{ToastItem, ToastLevel, UiNodeId};
use vux_semantic::{
    FieldSpec, FieldValue, FocusTrapFrame, FocusTrapStack, FormModel, PatternSpec, SemError,
    SemanticFieldKind, TransitionGuard, ValidationRule, WizardCheckpoint, WizardFsm,
    WizardStepSpec, WizardStepStatus, WizardTransition, lower_form_to_element,
    verify_semantic_form,
};

/// Builds the canonical domain-1 multi-step registration & workspace provisioning form + wizard FSM.
pub fn build_web_wizard_form() -> Result<(FormModel, WizardFsm), SemError> {
    let specs = vec![
        FieldSpec::new(
            "full_name",
            "Full Name",
            SemanticFieldKind::Text,
            FieldValue::Text(String::new()),
        )
        .placeholder("Ada Lovelace")
        .rule(ValidationRule::Required)
        .rule(ValidationRule::MinLen(2))
        .step("account"),
        FieldSpec::new(
            "email",
            "Work Email",
            SemanticFieldKind::Text,
            FieldValue::Text(String::new()),
        )
        .placeholder("ada@vectorux.dev")
        .rule(ValidationRule::Required)
        .rule(ValidationRule::Pattern(PatternSpec::EmailShape))
        .step("account"),
        FieldSpec::new(
            "access_secret",
            "Access Passphrase",
            SemanticFieldKind::MaskedSecret,
            FieldValue::Text(String::new()),
        )
        .placeholder("Min 8 chars, Aa1")
        .rule(ValidationRule::Required)
        .rule(ValidationRule::MinLen(8))
        .rule(ValidationRule::Pattern(PatternSpec::MinComplexity {
            min_upper: 1,
            min_lower: 1,
            min_digit: 1,
        }))
        .step("account"),
        FieldSpec::new(
            "plan_tier",
            "Deployment Tier",
            SemanticFieldKind::SingleChoice {
                options: vec![
                    String::from("Starter"),
                    String::from("Pro"),
                    String::from("Enterprise"),
                ],
            },
            FieldValue::OptionIndex(Some(0)),
        )
        .step("account"),
        FieldSpec::new(
            "compliance_code",
            "Compliance Slug",
            SemanticFieldKind::Text,
            FieldValue::Text(String::new()),
        )
        .placeholder("iso-27001-strict")
        .rule(ValidationRule::Required)
        .rule(ValidationRule::Pattern(PatternSpec::AsciiSlug))
        .step("compliance"),
        FieldSpec::new(
            "seat_count",
            "Provisioned Seats",
            SemanticFieldKind::Numeric {
                min: 2.0,
                max: 100.0,
                step: 2.0,
            },
            FieldValue::Number(4.0),
        )
        .rule(ValidationRule::Range {
            min: 2.0,
            max: 100.0,
        })
        .rule(ValidationRule::Step {
            base: 0.0,
            step: 2.0,
        })
        .step("workspace"),
        FieldSpec::new(
            "region",
            "Primary Region",
            SemanticFieldKind::DropdownChoice {
                options: vec![
                    String::from("us-east"),
                    String::from("eu-central"),
                    String::from("ap-northeast"),
                ],
            },
            FieldValue::OptionIndex(Some(0)),
        )
        .rule(ValidationRule::Required)
        .step("workspace"),
        FieldSpec::new(
            "role_search",
            "Workspace Role",
            SemanticFieldKind::SearchChoice {
                options: vec![
                    String::from("Platform Architect"),
                    String::from("Security Auditor"),
                    String::from("Systems Lead"),
                ],
            },
            FieldValue::Text(String::new()),
        )
        .placeholder("Search role...")
        .rule(ValidationRule::Required)
        .step("workspace"),
        FieldSpec::new(
            "enable_audit",
            "Enable Audit Ledger",
            SemanticFieldKind::Switch,
            FieldValue::Bool(true),
        )
        .step("workspace"),
        FieldSpec::new(
            "sla_target",
            "Target Uptime (%)",
            SemanticFieldKind::Range {
                min: 90.0,
                max: 100.0,
            },
            FieldValue::Number(99.0),
        )
        .rule(ValidationRule::Range {
            min: 90.0,
            max: 100.0,
        })
        .step("workspace"),
        FieldSpec::new(
            "accent_oklch",
            "Brand Accent (OKLCH)",
            SemanticFieldKind::Color,
            FieldValue::ColorOklch([0.65, 0.16, 240.0, 1.0]),
        )
        .step("workspace"),
        FieldSpec::new(
            "accept_terms",
            "Accept Service Terms",
            SemanticFieldKind::Toggle,
            FieldValue::Bool(false),
        )
        .rule(ValidationRule::Required)
        .step("confirm"),
    ];

    let steps = vec![
        WizardStepSpec {
            id: String::from("account"),
            title: String::from("Account"),
            field_ids: vec![
                String::from("full_name"),
                String::from("email"),
                String::from("access_secret"),
                String::from("plan_tier"),
            ],
            dependent_steps: vec![
                String::from("compliance"),
                String::from("workspace"),
                String::from("confirm"),
            ],
        },
        WizardStepSpec {
            id: String::from("compliance"),
            title: String::from("Compliance"),
            field_ids: vec![String::from("compliance_code")],
            dependent_steps: vec![String::from("workspace"), String::from("confirm")],
        },
        WizardStepSpec {
            id: String::from("workspace"),
            title: String::from("Workspace"),
            field_ids: vec![
                String::from("seat_count"),
                String::from("region"),
                String::from("role_search"),
                String::from("enable_audit"),
                String::from("sla_target"),
                String::from("accent_oklch"),
            ],
            dependent_steps: vec![String::from("confirm")],
        },
        WizardStepSpec {
            id: String::from("confirm"),
            title: String::from("Confirm"),
            field_ids: vec![String::from("accept_terms")],
            dependent_steps: vec![],
        },
    ];

    let transitions = vec![
        WizardTransition {
            from: String::from("account"),
            to: String::from("compliance"),
            guard: TransitionGuard::FieldEquals {
                field_id: String::from("plan_tier"),
                expected: FieldValue::OptionIndex(Some(2)),
            },
        },
        WizardTransition {
            from: String::from("account"),
            to: String::from("workspace"),
            guard: TransitionGuard::CurrentStepValid,
        },
        WizardTransition {
            from: String::from("compliance"),
            to: String::from("workspace"),
            guard: TransitionGuard::CurrentStepValid,
        },
        WizardTransition {
            from: String::from("workspace"),
            to: String::from("confirm"),
            guard: TransitionGuard::CurrentStepValid,
        },
    ];

    let form = FormModel::new(specs)?;
    let wizard = WizardFsm::new(steps, transitions, "account")?;
    Ok((form, wizard))
}

/// Stateful controller coordinating [`FormModel`], [`WizardFsm`], live error summary,
/// `ToastStack`, and confirmation modal focus trapping (`FocusTrapStack`).
#[derive(Debug, Clone)]
pub struct WebWizardController {
    pub form: FormModel,
    pub wizard: WizardFsm,
    pub error_summary: Vec<String>,
    pub first_invalid_field: Option<String>,
    pub toasts: Vec<ToastItem>,
    pub confirm_modal_open: bool,
    pub submitted: bool,
    next_toast_seq: u64,
}

impl Default for WebWizardController {
    fn default() -> Self {
        Self::new().expect("default web wizard form must be valid")
    }
}

impl WebWizardController {
    pub fn new() -> Result<Self, SemError> {
        let (form, wizard) = build_web_wizard_form()?;
        Ok(Self {
            form,
            wizard,
            error_summary: Vec::new(),
            first_invalid_field: None,
            toasts: Vec::new(),
            confirm_modal_open: false,
            submitted: false,
            next_toast_seq: 1,
        })
    }

    pub fn push_toast(
        &mut self,
        level: ToastLevel,
        title: impl Into<String>,
        message: impl Into<String>,
    ) {
        let id = format!("toast_{}", self.next_toast_seq);
        self.next_toast_seq += 1;
        if self.toasts.len() >= 4 {
            self.toasts.remove(0);
        }
        self.toasts.push(ToastItem {
            id,
            title: title.into(),
            message: message.into(),
            level,
            dismissible: true,
        });
    }

    pub fn dismiss_toast(&mut self, toast_id: &str) {
        self.toasts.retain(|t| t.id != toast_id);
    }

    /// Updates a field's value, marks it touched/dirty, and triggers cross-step `NeedsReview`
    /// invalidation on downstream steps without erasing user-entered data.
    pub fn set_field_value(&mut self, field_id: &str, value: FieldValue) -> Result<(), SemError> {
        let step_of_field = self
            .form
            .spec(field_id)
            .and_then(|sp| sp.step_id.clone());
        self.form.set_value(field_id, value)?;
        self.form.touch(field_id)?;
        if let Some(step_id) = step_of_field {
            self.wizard.on_step_edited(&step_id);
        }
        self.refresh_active_step_errors();
        Ok(())
    }

    /// Refreshes `error_summary` for touched/dirty invalid fields in the active step.
    pub fn refresh_active_step_errors(&mut self) {
        let cur = self.wizard.current_step().to_string();
        let mut errs = Vec::new();
        let mut first_bad = None;
        for id in self.form.field_ids() {
            let Some(spec) = self.form.spec(id) else {
                continue;
            };
            if spec.step_id.as_deref() != Some(cur.as_str()) {
                continue;
            }
            if let Some(state) = self.form.get(id)
                && !state.validity.is_valid()
                && (state.touched || state.dirty)
            {
                if first_bad.is_none() {
                    first_bad = Some(id.clone());
                }
                for m in &state.validity.messages {
                    errs.push(m.clone());
                }
            }
        }
        self.error_summary = errs;
        self.first_invalid_field = first_bad;
    }

    /// Validates the active step and advances along conditional transitions if valid.
    pub fn try_advance(&mut self) -> Result<bool, SemError> {
        let cur = self.wizard.current_step().to_string();
        if cur == "confirm" {
            return self.try_open_confirm_modal_only();
        }
        let step_ok = self.wizard.validate_step(&cur, &mut self.form)?;
        if !step_ok {
            self.refresh_active_step_errors();
            let count = self.error_summary.len();
            self.push_toast(
                ToastLevel::Error,
                "Validation Blocked",
                format!("{count} field error(s) in step '{cur}'"),
            );
            return Ok(false);
        }
        self.error_summary.clear();
        self.first_invalid_field = None;
        let next_step = self.wizard.advance(&mut self.form)?.to_string();
        self.push_toast(
            ToastLevel::Info,
            "Step Completed",
            format!("Advanced from '{cur}' to '{next_step}'"),
        );
        Ok(true)
    }

    /// Returns the ordered step IDs required for the currently selected branch.
    pub fn active_path_steps(&self) -> Vec<&'static str> {
        if self.is_enterprise_path() {
            vec!["account", "compliance", "workspace", "confirm"]
        } else {
            vec!["account", "workspace", "confirm"]
        }
    }

    fn try_open_confirm_modal_only(&mut self) -> Result<bool, SemError> {
        let cur = self.wizard.current_step().to_string();
        let step_ok = self.wizard.validate_step(&cur, &mut self.form)?;
        if !step_ok {
            self.refresh_active_step_errors();
            let count = self.error_summary.len();
            self.push_toast(
                ToastLevel::Error,
                "Submission Blocked",
                format!("{count} validation error(s) prevent submission"),
            );
            return Ok(false);
        }

        // Validate every step along the CURRENT active branch path (`Starter`/`Pro` vs `Enterprise`),
        // ignoring inactive branch steps (`compliance` when not on Enterprise) and preventing
        // bypassed unvisited branch steps (`compliance` when switched to Enterprise).
        let active_steps = self.active_path_steps();
        for &st in &active_steps {
            let is_visited = self.wizard.visited().iter().any(|v| v == st);
            let is_valid = self.wizard.validate_step(st, &mut self.form)?;
            if !is_visited || !is_valid {
                if is_visited {
                    self.wizard.jump_to(st)?;
                    self.refresh_active_step_errors();
                } else {
                    // Unvisited required branch step (e.g. switched Starter -> Enterprise and jumped
                    // straight to confirm): route to the nearest visited predecessor (`account`).
                    let fallback = if self.wizard.visited().iter().any(|v| v == "account") {
                        "account"
                    } else {
                        cur.as_str()
                    };
                    if fallback != self.wizard.current_step() {
                        self.wizard.jump_to(fallback)?;
                    }
                    self.error_summary = vec![format!(
                        "Step '{st}' must be completed before submission"
                    )];
                    self.first_invalid_field = None;
                }
                self.push_toast(
                    ToastLevel::Warning,
                    "Review Required",
                    format!("Required step '{st}' is incomplete"),
                );
                return Ok(false);
            }
        }

        self.error_summary.clear();
        self.first_invalid_field = None;
        self.confirm_modal_open = true;
        Ok(true)
    }

    /// Opens the confirmation modal if valid, pushing a focus trap onto `traps`.
    pub fn try_submit_with_trap(
        &mut self,
        traps: &mut FocusTrapStack,
        return_focus_id: UiNodeId,
    ) -> Result<bool, SemError> {
        let ok = self.try_open_confirm_modal_only()?;
        if ok && self.confirm_modal_open {
            traps.push_trap_with_key("confirm_modal", return_focus_id, "btn_wizard.submit");
        }
        Ok(ok)
    }

    /// Finalizes submission inside the confirmation modal and pops its focus trap frame.
    pub fn confirm_submit_frame(&mut self, traps: &mut FocusTrapStack) -> Option<FocusTrapFrame> {
        self.confirm_modal_open = false;
        self.submitted = true;
        self.push_toast(
            ToastLevel::Success,
            "Workspace Provisioned",
            "All constraints verified via vux_semantic::forms",
        );
        traps.pop_trap()
    }

    /// Finalizes submission inside the confirmation modal and pops its focus trap.
    pub fn confirm_submit(&mut self, traps: &mut FocusTrapStack) -> Option<UiNodeId> {
        self.confirm_submit_frame(traps).map(|f| f.return_focus_id)
    }

    pub fn cancel_confirm_modal_frame(
        &mut self,
        traps: &mut FocusTrapStack,
    ) -> Option<FocusTrapFrame> {
        self.confirm_modal_open = false;
        traps.pop_trap()
    }

    pub fn cancel_confirm_modal(&mut self, traps: &mut FocusTrapStack) -> Option<UiNodeId> {
        self.cancel_confirm_modal_frame(traps)
            .map(|f| f.return_focus_id)
    }

    /// Jumps back to a previously visited step without erasing downstream data.
    pub fn jump_to(&mut self, step_id: &str) -> Result<(), SemError> {
        self.wizard.jump_to(step_id)?;
        self.refresh_active_step_errors();
        Ok(())
    }

    pub fn checkpoint(&self) -> WizardCheckpoint {
        self.wizard.checkpoint(&self.form)
    }

    pub fn restore(&mut self, cp: &WizardCheckpoint) -> Result<(), SemError> {
        self.wizard.restore(&mut self.form, cp)?;
        self.refresh_active_step_errors();
        Ok(())
    }

    pub fn reset(&mut self) -> Result<(), SemError> {
        *self = Self::new()?;
        Ok(())
    }

    pub fn is_enterprise_path(&self) -> bool {
        self.form
            .get("plan_tier")
            .is_some_and(|st| st.value == FieldValue::OptionIndex(Some(2)))
    }

    pub fn verify_gate(&self) -> bool {
        verify_semantic_form(&self.form, None).passed
    }

    /// Renders the wizard step bar, jump-back controls, active step form via
    /// `vux_semantic::forms::lower_form_to_element`, and accessible error summary.
    pub fn view_panel(&self) -> Element {
        let cur = self.wizard.current_step();
        let is_final = cur == "confirm";
        let submit_action = if is_final {
            "wizard.submit"
        } else {
            "wizard.next"
        };
        let submit_label = if is_final {
            "Review & Submit"
        } else {
            "Next Step"
        };

        let mut step_bar = row().key("wizard_step_bar").wrap(true).gap(6.0);
        for step_id in self.wizard.step_order() {
            if step_id == "compliance" && !self.is_enterprise_path() {
                continue;
            }
            let status = self
                .wizard
                .status(step_id)
                .unwrap_or(WizardStepStatus::Pending);
            let tag = match status {
                WizardStepStatus::Active => format!("[*] {step_id}"),
                WizardStepStatus::Completed => format!("[ok] {step_id}"),
                WizardStepStatus::NeedsReview => format!("[!] {step_id}"),
                WizardStepStatus::Pending => format!("[ ] {step_id}"),
            };
            let visited = self.wizard.visited().iter().any(|s| s == step_id);
            if visited && step_id != cur {
                step_bar = step_bar.child(
                    button_secondary(tag, format!("wizard.jump.{step_id}"))
                        .key(format!("step_btn_{step_id}"))
                        .aria_label(format!("Jump to step {step_id}")),
                );
            } else {
                step_bar = step_bar.child(
                    badge(tag)
                        .key(format!("step_badge_{step_id}"))
                        .bg([30, 62, 128, 255])
                        .text_color([242, 246, 255, 255]),
                );
            }
        }

        let mut panel = col()
            .key("wizard_form_col")
            .gap(10.0)
            .child(
                row()
                    .justify(vux_runtime::scene::JustifyMode::SpaceBetween)
                    .wrap(true)
                    .gap(8.0)
                    .child(text(format!("Step: {cur}")).font_size(16.0).font_weight(700.0))
                    .child(
                        badge(if self.submitted { "SUBMITTED" } else { "ACTIVE" })
                            .key("wizard_status_badge")
                            .bg(if self.submitted {
                                [16, 108, 72, 255]
                            } else {
                                [36, 78, 156, 255]
                            })
                            .text_color([246, 250, 255, 255]),
                    ),
            )
            .child(step_bar)
            .child(divider());

        if !self.error_summary.is_empty() {
            let mut summary = card()
                .key("form_error_summary")
                .bg([68, 20, 26, 255])
                .border(1.5, [240, 112, 112, 255])
                .pad(10.0)
                .gap(4.0)
                .child(
                    text(format!(
                        "Validation Summary ({} issue(s))",
                        self.error_summary.len()
                    ))
                    .font_size(13.0)
                    .font_weight(700.0)
                    .text_color([255, 230, 230, 255]),
                );
            for (idx, msg) in self.error_summary.iter().take(4).enumerate() {
                summary = summary.child(
                    text(format!("• {msg}"))
                        .key(format!("err_summary_{idx}"))
                        .font_size(12.0)
                        .text_color([255, 218, 218, 255]),
                );
            }
            panel = panel.child(summary);
        }

        let semantic_form =
            lower_form_to_element(&self.form, Some(cur), submit_action, submit_label)
                .key("semantic_form_fields");
        panel = panel.child(semantic_form);

        if cur != "account" {
            let back_target = if cur == "confirm" {
                "workspace"
            } else if cur == "workspace" && self.is_enterprise_path() {
                "compliance"
            } else {
                "account"
            };
            panel = panel.child(
                row().gap(8.0).child(
                    button_secondary("Back", format!("wizard.jump.{back_target}"))
                        .key("btn_wizard_back")
                        .aria_label("Go back to previous step"),
                ).child(
                    button("Reset Form", "wizard.reset")
                        .key("btn_wizard_reset")
                        .variant(vux_runtime::builder::ButtonVariant::Ghost),
                ),
            );
        }

        panel
    }
}
