//! Permanent Adversarial Regression Tests for `vux-web` (`GATE2_CHALLENGER`).

use vux_runtime::prelude::*;
use vux_semantic::{FieldValue, FocusTrapStack};
use vux_web::{WebMsg, WebReplacementApp, WebWizardController};

#[test]
fn reg_01_wizard_enterprise_to_starter_must_not_jump_to_hidden_compliance_step() {
    let mut wc = WebWizardController::new().unwrap();
    wc.set_field_value("full_name", FieldValue::Text(String::from("Ada Lovelace")))
        .unwrap();
    wc.set_field_value("email", FieldValue::Text(String::from("ada@vectorux.dev")))
        .unwrap();
    wc.set_field_value("access_secret", FieldValue::Text(String::from("VectorUX99")))
        .unwrap();
    // Select Enterprise (index 2) and advance into `compliance` (adds "compliance" to visited).
    wc.set_field_value("plan_tier", FieldValue::OptionIndex(Some(2)))
        .unwrap();
    assert!(wc.try_advance().unwrap());
    assert_eq!(wc.wizard.current_step(), "compliance");

    // Jump back to `account` and switch to Starter (index 0).
    wc.jump_to("account").unwrap();
    wc.set_field_value("plan_tier", FieldValue::OptionIndex(Some(0)))
        .unwrap();
    assert!(!wc.is_enterprise_path());

    // Complete `workspace` and `confirm` on the Starter path.
    assert!(wc.try_advance().unwrap());
    assert_eq!(wc.wizard.current_step(), "workspace");
    wc.set_field_value("role_search", FieldValue::Text(String::from("Systems Lead")))
        .unwrap();
    assert!(wc.try_advance().unwrap());
    assert_eq!(wc.wizard.current_step(), "confirm");
    wc.set_field_value("accept_terms", FieldValue::Bool(true))
        .unwrap();

    // Starter submission must succeed without jumping back to the inactive `compliance` step.
    let mut traps = FocusTrapStack::new();
    let ok = wc.try_submit_with_trap(&mut traps, 1).unwrap();
    assert!(
        ok,
        "Starter submission blocked! current_step={} (stale visited={:?})",
        wc.wizard.current_step(),
        wc.wizard.visited()
    );
}

#[test]
fn reg_02_wizard_starter_to_enterprise_jump_confirm_must_not_bypass_compliance() {
    let mut wc = WebWizardController::new().unwrap();
    wc.set_field_value("full_name", FieldValue::Text(String::from("Ada Lovelace")))
        .unwrap();
    wc.set_field_value("email", FieldValue::Text(String::from("ada@vectorux.dev")))
        .unwrap();
    wc.set_field_value("access_secret", FieldValue::Text(String::from("VectorUX99")))
        .unwrap();
    // Complete Starter flow through `confirm` (so `confirm` is in visited, `compliance` is NOT).
    wc.set_field_value("plan_tier", FieldValue::OptionIndex(Some(0)))
        .unwrap();
    assert!(wc.try_advance().unwrap());
    assert_eq!(wc.wizard.current_step(), "workspace");
    wc.set_field_value("role_search", FieldValue::Text(String::from("Systems Lead")))
        .unwrap();
    assert!(wc.try_advance().unwrap());
    assert_eq!(wc.wizard.current_step(), "confirm");

    // Jump back to `account`, switch to Enterprise (index 2), then jump directly back to `confirm`.
    wc.jump_to("account").unwrap();
    wc.set_field_value("plan_tier", FieldValue::OptionIndex(Some(2)))
        .unwrap();
    assert!(wc.is_enterprise_path());
    wc.jump_to("confirm").unwrap();
    wc.set_field_value("accept_terms", FieldValue::Bool(true))
        .unwrap();

    // Enterprise submission MUST be blocked until `compliance` is completed and valid.
    let mut traps = FocusTrapStack::new();
    let bypassed = wc.try_submit_with_trap(&mut traps, 1).unwrap();
    assert!(
        !bypassed,
        "Enterprise user bypassed required 'compliance' step completely!"
    );
}

#[test]
fn reg_03_web_app_edit_undo_step_restores_previous_wizard_checkpoint() {
    let mut h = AppTestHarness::new(WebReplacementApp::new(), 1280, 800);
    assert!(h.click_key("field_full_name"));
    h.type_text("Ada Lovelace");
    assert!(h.click_key("field_email"));
    h.type_text("ada@vectorux.dev");
    assert!(h.click_key("field_access_secret"));
    h.type_text("VectorUX99");
    h.send(WebMsg::WizardNext);
    assert_eq!(h.app().wizard.wizard.current_step(), "workspace");

    h.send(WebMsg::RunCommand(String::from("edit.undo_step")));
    assert_eq!(
        h.app().wizard.wizard.current_step(),
        "account",
        "edit.undo_step failed to restore previous wizard checkpoint; stayed at {}",
        h.app().wizard.wizard.current_step()
    );
}
