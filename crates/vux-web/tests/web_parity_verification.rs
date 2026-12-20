//! Comprehensive Domain-1 (Web Replacement) Verification Suite (`VUX-SPEC-11` Milestone M1 + Rubric C).

use std::collections::BTreeSet;

use vux_math::MotionProfile;
use vux_runtime::LayoutRect;
use vux_runtime::keymap::{KeyCode, Modifiers};
use vux_runtime::prelude::*;
use vux_semantic::{
    FieldValue, SemError, solve_responsive_grid, verify_semantic_form, verify_semantic_grid,
    verify_semantic_motion,
};
use vux_web::{WebBreakpoint, WebColumn, WebContainer, WebMsg, WebReplacementApp, WebRow};

fn is_valid_png(bytes: &[u8]) -> bool {
    bytes.len() > 64 && bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
}

fn assert_masked_accesskit(h: &mut AppTestHarness<WebReplacementApp>, raw_secret: &str) {
    let ak = h.build_a11y();
    let secret_nid = h
        .tree()
        .find_by_key("field_access_secret")
        .expect("field_access_secret node");
    let (_, secret_ak) = ak
        .nodes
        .iter()
        .find(|(id, _)| id.0 == secret_nid)
        .expect("AccessKit node for field_access_secret");
    let exposed = secret_ak.value().unwrap_or("");
    assert!(
        !exposed.contains(raw_secret),
        "Cleartext secret leaked in AccessKit value: {exposed}"
    );
    assert_eq!(
        exposed.chars().count(),
        raw_secret.chars().count(),
        "Masked bullet count must match secret char length"
    );
    assert!(
        exposed.chars().all(|c| c == '\u{2022}'),
        "Password AccessKit value must consist strictly of U+2022 bullets, got {exposed:?}"
    );
    for (_, node) in &ak.nodes {
        let lbl = node.label().unwrap_or("");
        let val = node.value().unwrap_or("");
        assert!(
            !lbl.contains(raw_secret) && !val.contains(raw_secret),
            "Cleartext secret leaked anywhere in AccessKit tree!"
        );
    }
}

fn dismiss_all_toasts(h: &mut AppTestHarness<WebReplacementApp>, vw: u32, vh: u32) {
    while let Some(last_toast) = h.app().wizard.toasts.last().cloned() {
        let idx = h.app().wizard.toasts.len() - 1;
        let w = 336.0_f32.min(((vw as f32) - 24.0).max(180.0));
        let x = ((vw as f32) - w - 16.0).max(8.0) + w * 0.5;
        let bottom_anchor = ((vh as f32) - 42.0).max(78.0);
        let y = (bottom_anchor - ((idx + 1) as f32) * 72.0 + 10.0).max(16.0) + 20.0;
        assert!(h.click_at(x, y), "Failed to dismiss toast {}", last_toast.id);
    }
    assert!(h.app().wizard.toasts.is_empty());
}

fn scroll_into_view(h: &mut AppTestHarness<WebReplacementApp>, key: &str) -> LayoutRect {
    for _ in 0..10 {
        let r = h.rect_of_key(key).expect("target key must exist");
        let sv = h.rect_of_key("main_scroll").expect("main_scroll must exist");
        let margin_top = 12.0;
        let margin_bot = 110.0_f32.min(sv.h * 0.35);
        if r.y >= sv.y + margin_top && r.y + r.h <= sv.y + sv.h - margin_bot {
            return r;
        }
        let dy = if r.y + r.h > sv.y + sv.h - margin_bot {
            (r.y + r.h - (sv.y + sv.h * 0.45)).max(48.0)
        } else {
            (r.y - (sv.y + sv.h * 0.35)).min(-48.0)
        };
        if !h.scroll_at(sv.x + sv.w * 0.5, sv.y + sv.h * 0.5, 0.0, dy) {
            return r;
        }
    }
    h.rect_of_key(key).expect("target key after scroll")
}

fn click_visible_key(h: &mut AppTestHarness<WebReplacementApp>, key: &str) -> bool {
    let r = scroll_into_view(h, key);
    h.click_at(r.x + r.w * 0.5, r.y + r.h * 0.5)
}

fn run_full_wizard_flow_for_viewport(vw: u32, vh: u32) {
    let mut h = AppTestHarness::new(WebReplacementApp::new(), vw, vh);
    let audit_initial = h.audit_ux();
    assert!(
        audit_initial.passed,
        "Initial UX audit failed at {vw}x{vh}: {:#?}",
        audit_initial.violations
    );

    // 1. Invalid submit on step 1 ('account') must block advance & announce ValidityState errors.
    assert!(click_visible_key(&mut h, "btn_wizard.next"));
    assert_eq!(h.app().wizard.wizard.current_step(), "account");
    assert!(
        !h.app().wizard.error_summary.is_empty(),
        "Invalid submit at {vw}x{vh} must populate live error summary"
    );
    assert!(h.tree().find_by_key("form_error_summary").is_some());
    assert!(!h.app().wizard.toasts.is_empty());

    // 2. Type invalid email & weak secret to verify type_mismatch / too_short / pattern_mismatch.
    assert!(click_visible_key(&mut h, "field_full_name"));
    h.type_text("Ada Lovelace");
    assert!(click_visible_key(&mut h, "field_email"));
    h.type_text("not-an-email");
    assert!(click_visible_key(&mut h, "field_access_secret"));
    h.type_text("short");

    assert!(click_visible_key(&mut h, "btn_wizard.next"));
    assert_eq!(h.app().wizard.wizard.current_step(), "account");
    assert!(
        h.app()
            .wizard
            .form
            .get("email")
            .unwrap()
            .validity
            .type_mismatch
    );
    assert!(
        h.app()
            .wizard
            .form
            .get("access_secret")
            .unwrap()
            .validity
            .too_short
    );

    // Dismiss active error toasts via Pass 4 overlay click before continuing.
    dismiss_all_toasts(&mut h, vw, vh);

    // 3. Fix email + secret, and select Enterprise (index 2) on RadioGroup to trigger conditional branch!
    assert!(click_visible_key(&mut h, "field_email"));
    h.press_key(KeyCode::Char('a'), Modifiers::CTRL);
    h.type_text("ada@vectorux.dev");

    let raw_secret = "VectorUX99";
    assert!(click_visible_key(&mut h, "field_access_secret"));
    h.press_key(KeyCode::Char('a'), Modifiers::CTRL);
    h.type_text(raw_secret);

    // Verify AccessKit exposes strictly U+2022 bullets (0 cleartext leaks).
    assert_masked_accesskit(&mut h, raw_secret);

    // Select option 2 ("Enterprise") on vertical RadioGroup (bottom third).
    let rr = scroll_into_view(&mut h, "field_plan_tier");
    assert!(h.click_at(rr.x + rr.w * 0.5, rr.y + rr.h * 0.85));
    assert_eq!(
        h.app().wizard.form.get("plan_tier").unwrap().value,
        FieldValue::OptionIndex(Some(2))
    );

    // Advance -> conditional branch lands on "compliance"!
    assert!(click_visible_key(&mut h, "btn_wizard.next"));
    assert_eq!(h.app().wizard.wizard.current_step(), "compliance");
    dismiss_all_toasts(&mut h, vw, vh);
    let audit_comp = h.audit_ux();
    assert!(
        audit_comp.passed,
        "Compliance UX audit failed at {vw}x{vh}: {:#?}",
        audit_comp.violations
    );

    // Test pattern_mismatch on AsciiSlug then fix.
    assert!(click_visible_key(&mut h, "field_compliance_code"));
    h.type_text("BAD SLUG");
    assert!(click_visible_key(&mut h, "btn_wizard.next"));
    assert_eq!(h.app().wizard.wizard.current_step(), "compliance");
    assert!(
        h.app()
            .wizard
            .form
            .get("compliance_code")
            .unwrap()
            .validity
            .pattern_mismatch
    );
    dismiss_all_toasts(&mut h, vw, vh);

    assert!(click_visible_key(&mut h, "field_compliance_code"));
    h.press_key(KeyCode::Char('a'), Modifiers::CTRL);
    h.type_text("iso-27001");
    assert!(click_visible_key(&mut h, "btn_wizard.next"));
    assert_eq!(h.app().wizard.wizard.current_step(), "workspace");
    dismiss_all_toasts(&mut h, vw, vh);

    // 4. Interact with Workspace widgets: NumberInput, Select, Switch, Slider, ColorPicker.
    let audit_ws = h.audit_ux();
    assert!(
        audit_ws.passed,
        "Workspace UX audit failed at {vw}x{vh}: {:#?}",
        audit_ws.violations
    );

    // NumberInput '+' (right third) bumps 4.0 -> 6.0.
    let nr = scroll_into_view(&mut h, "field_seat_count");
    assert!(h.click_at(nr.x + nr.w * 0.88, nr.y + nr.h * 0.5));
    assert_eq!(
        h.app().wizard.form.get("seat_count").unwrap().value,
        FieldValue::Number(6.0)
    );

    // Select dropdown: click to open, then click 2nd item in Pass 4 overlay ("eu-central").
    let sr = scroll_into_view(&mut h, "field_region");
    assert!(h.click_at(sr.x + sr.w * 0.5, sr.y + sr.h * 0.5));
    assert!(h.click_at(sr.x + 20.0, sr.y + sr.h + 44.0));
    assert_eq!(
        h.app().wizard.form.get("region").unwrap().value,
        FieldValue::OptionIndex(Some(1))
    );

    // Combobox (`role_search`): click, type "Audit" to filter, then click matching Pass 4 item ("Security Auditor").
    let cbr = scroll_into_view(&mut h, "field_role_search");
    assert!(h.click_at(cbr.x + cbr.w * 0.5, cbr.y + cbr.h * 0.5));
    h.type_text("Audit");
    assert!(h.click_at(cbr.x + 20.0, cbr.y + cbr.h + 16.0));
    assert_eq!(
        h.app().wizard.form.get("role_search").unwrap().value,
        FieldValue::Text(String::from("Security Auditor"))
    );

    // Toggle Switch (`enable_audit` true -> false).
    assert!(click_visible_key(&mut h, "field_enable_audit"));
    assert_eq!(
        h.app().wizard.form.get("enable_audit").unwrap().value,
        FieldValue::Bool(false)
    );

    // Drag Slider (`sla_target`).
    let slr = scroll_into_view(&mut h, "field_sla_target");
    assert!(h.drag(
        slr.x + slr.w * 0.2,
        slr.y + slr.h * 0.5,
        slr.x + slr.w * 0.75,
        slr.y + slr.h * 0.5
    ));
    if let FieldValue::Number(sla) = h.app().wizard.form.get("sla_target").unwrap().value {
        assert!((90.0..=100.0).contains(&sla));
    } else {
        panic!("expected numeric sla_target");
    }

    // ColorPicker click updates OKLCH color.
    let cr = scroll_into_view(&mut h, "field_accent_oklch");
    assert!(h.click_at(cr.x + cr.w * 0.8, cr.y + cr.h * 0.85));

    // Advance to "confirm".
    assert!(click_visible_key(&mut h, "btn_wizard.next"));
    assert_eq!(h.app().wizard.wizard.current_step(), "confirm");
    dismiss_all_toasts(&mut h, vw, vh);

    // 5. Non-linear jump-back to "account" preserves all downstream edits + triggers NeedsReview!
    assert!(click_visible_key(&mut h, "step_btn_account"));
    assert_eq!(h.app().wizard.wizard.current_step(), "account");
    assert_eq!(
        h.app().wizard.form.get("seat_count").unwrap().value,
        FieldValue::Number(6.0)
    );
    assert_eq!(
        h.app().wizard.form.get("region").unwrap().value,
        FieldValue::OptionIndex(Some(1))
    );
    assert_eq!(
        h.app().wizard.form.get("compliance_code").unwrap().value,
        FieldValue::Text(String::from("iso-27001"))
    );
    assert_masked_accesskit(&mut h, raw_secret);

    // Edit full_name -> marks downstream completed steps NeedsReview without losing data.
    assert!(click_visible_key(&mut h, "field_full_name"));
    h.type_text(" II");
    assert_eq!(
        h.app()
            .wizard
            .wizard
            .status("workspace"),
        Some(vux_semantic::WizardStepStatus::NeedsReview)
    );
    assert_eq!(
        h.app().wizard.form.get("seat_count").unwrap().value,
        FieldValue::Number(6.0)
    );

    // Jump directly back to "confirm" (already visited).
    assert!(click_visible_key(&mut h, "step_btn_confirm"));
    assert_eq!(h.app().wizard.wizard.current_step(), "confirm");

    // 6. Invalid submit on "confirm" (accept_terms unchecked) blocks submission.
    assert!(click_visible_key(&mut h, "btn_wizard.submit"));
    assert!(!h.app().wizard.confirm_modal_open);
    assert!(!h.app().wizard.submitted);
    assert!(
        h.app()
            .wizard
            .form
            .get("accept_terms")
            .unwrap()
            .validity
            .value_missing
    );

    // Check accept_terms -> valid submit opens Confirmation Modal with FocusTrapStack!
    dismiss_all_toasts(&mut h, vw, vh);
    assert!(click_visible_key(&mut h, "field_accept_terms"));
    assert!(click_visible_key(&mut h, "btn_wizard.submit"));
    assert!(h.app().wizard.confirm_modal_open);
    assert_eq!(h.app().focus_traps.depth(), 1);
    let modal_audit = h.audit_ux();
    assert!(
        modal_audit.passed,
        "Modal UX audit failed at {vw}x{vh}: {:#?}",
        modal_audit.violations
    );

    // Ensure confirmation modal never exposes raw secret in AccessKit!
    let modal_ak = h.build_a11y();
    for (_, n) in &modal_ak.nodes {
        assert!(!n.label().unwrap_or("").contains(raw_secret));
        assert!(!n.value().unwrap_or("").contains(raw_secret));
    }

    // Confirm inside modal -> submitted = true & FocusTrapStack restored!
    assert!(h.click_key("btn_modal_confirm"));
    assert!(!h.app().wizard.confirm_modal_open);
    assert!(h.app().wizard.submitted);
    assert_eq!(h.app().focus_traps.depth(), 0);
    assert!(h.app().last_restored_focus_id.is_some());
}

#[test]
fn dom1_01_responsive_grid_breakpoints_max_widths_order_wrapping_and_subgrids() {
    // 1. Exact breakpoint boundaries (`575/576`, `767/768`, `991/992`, `1199/1200`) & 0x0 guard.
    assert_eq!(
        WebBreakpoint::from_viewport_width(575.0).unwrap(),
        WebBreakpoint::Xs
    );
    assert_eq!(
        WebBreakpoint::from_viewport_width(576.0).unwrap(),
        WebBreakpoint::Sm
    );
    assert_eq!(
        WebBreakpoint::from_viewport_width(767.0).unwrap(),
        WebBreakpoint::Sm
    );
    assert_eq!(
        WebBreakpoint::from_viewport_width(768.0).unwrap(),
        WebBreakpoint::Md
    );
    assert_eq!(
        WebBreakpoint::from_viewport_width(991.0).unwrap(),
        WebBreakpoint::Md
    );
    assert_eq!(
        WebBreakpoint::from_viewport_width(992.0).unwrap(),
        WebBreakpoint::Lg
    );
    assert_eq!(
        WebBreakpoint::from_viewport_width(1199.0).unwrap(),
        WebBreakpoint::Lg
    );
    assert_eq!(
        WebBreakpoint::from_viewport_width(1200.0).unwrap(),
        WebBreakpoint::Xl
    );

    assert!(matches!(
        WebBreakpoint::from_viewport_width(0.0),
        Err(SemError::InvalidDimension { .. })
    ));
    assert!(matches!(
        WebBreakpoint::from_viewport_width(f64::NAN),
        Err(SemError::NonFiniteInput { .. })
    ));

    // 2. Container max-widths (`100%`, `540`, `720`, `960`, `1140`, `Fluid`).
    let std_c = WebContainer::standard();
    let fl_c = WebContainer::fluid();
    assert!((std_c.container_width(390.0).unwrap() - 390.0).abs() < 1e-6);
    assert!((std_c.container_width(600.0).unwrap() - 540.0).abs() < 1e-6);
    assert!((std_c.container_width(768.0).unwrap() - 720.0).abs() < 1e-6);
    assert!((std_c.container_width(1024.0).unwrap() - 960.0).abs() < 1e-6);
    assert!((std_c.container_width(1440.0).unwrap() - 1140.0).abs() < 1e-6);
    for vw in [390.0, 600.0, 768.0, 1024.0, 1440.0] {
        assert!((fl_c.container_width(vw).unwrap() - vw).abs() < 1e-6);
    }

    // 3. AppTestHarness parity across 1440x900, 1280x800, 768x1024, 390x844, boundary widths, and 0x0.
    let mut h = AppTestHarness::new(WebReplacementApp::new(), 1440, 900);
    for &(vw, vh) in &[
        (1440, 900),
        (1280, 800),
        (1200, 800),
        (1199, 800),
        (992, 800),
        (991, 800),
        (768, 1024),
        (767, 900),
        (576, 900),
        (575, 900),
        (390, 844),
    ] {
        h.set_viewport(vw, vh);
        let audit = h.audit_ux();
        assert!(
            audit.passed,
            "UX audit failed at {vw}x{vh}: {:#?}",
            audit.violations
        );

        let container_rect = h.rect_of_key("web_container").expect("web_container rect");
        let expected_cw = h
            .app()
            .build_web_container()
            .container_width(vw as f64)
            .unwrap() as f32;
        assert!(
            (container_rect.w - expected_cw).abs() <= 0.5,
            "Container width mismatch at {vw}: got {}, expected {expected_cw}",
            container_rect.w
        );

        // Verify column pixel widths match `solve_responsive_grid` within <= 0.5 px!
        let wc = h.app().build_web_container();
        let spec = wc.to_grid_spec();
        let solved_rows = wc.solve_all(vw as f64).unwrap();
        for (row_idx, row_rects) in solved_rows.iter().enumerate() {
            let item_specs = wc.rows[row_idx].item_specs("row");
            let mut row_spec = spec.clone();
            row_spec.gutter_x = wc.rows[row_idx].gutter_x;
            row_spec.gutter_y = wc.rows[row_idx].gutter_y;
            let direct = solve_responsive_grid(&row_spec, &item_specs, vw as f64).unwrap();
            assert_eq!(row_rects, &direct);
            assert!(verify_semantic_grid(&row_spec, &item_specs, vw as f64).passed);

            for tr in row_rects {
                let actual = h.rect_of_key(&tr.key).expect("column rect");
                assert!(
                    (actual.w as f64 - tr.w).abs() <= 0.5,
                    "Column '{}' width mismatch at {vw}: actual={}, solved={}",
                    tr.key,
                    actual.w,
                    tr.w
                );
            }
        }

        // Verify nested 8-col subgrid stays strictly contained inside `subgrid_panel`!
        let parent_r = h.rect_of_key("subgrid_panel").unwrap();
        let nl = h.rect_of_key("nested_left").unwrap();
        let nr = h.rect_of_key("nested_right").unwrap();
        assert!(
            nl.x >= parent_r.x - 0.5 && nl.x + nl.w <= parent_r.x + parent_r.w + 0.5,
            "nested_left overflowed subgrid_panel at {vw}"
        );
        assert!(
            nr.x >= parent_r.x - 0.5 && nr.x + nr.w <= parent_r.x + parent_r.w + 0.5,
            "nested_right overflowed subgrid_panel at {vw}"
        );
    }

    // 4. Verify wrapping when sum(span) > 8 (at Sm 576px: kpi_alpha=4, kpi_beta=4, kpi_gamma=4 -> gamma wraps!).
    h.set_viewport(600, 900);
    let r_a_sm = h.rect_of_key("kpi_alpha").unwrap();
    let r_b_sm = h.rect_of_key("kpi_beta").unwrap();
    let r_g_sm = h.rect_of_key("kpi_gamma").unwrap();
    assert!((r_a_sm.y - r_b_sm.y).abs() < 1.0);
    assert!(
        r_g_sm.y > r_a_sm.y + r_a_sm.h - 0.5,
        "kpi_gamma must wrap when 4+4+4 > 8"
    );

    // 5. Verify deterministic breakpoint `order` visual reordering (`xs` vs `md`).
    h.set_viewport(390, 844);
    let r_a_xs = h.rect_of_key("kpi_alpha").unwrap();
    let r_b_xs = h.rect_of_key("kpi_beta").unwrap();
    assert!(
        r_a_xs.y < r_b_xs.y,
        "At xs, order_xs=0 (alpha) must sit above order_xs=1 (beta)"
    );

    h.set_viewport(800, 900);
    let r_a_md = h.rect_of_key("kpi_alpha").unwrap();
    let r_b_md = h.rect_of_key("kpi_beta").unwrap();
    assert!(
        r_b_md.x < r_a_md.x,
        "At md, order_md=1 (beta) must sit left of order_md=2 (alpha)"
    );

    // 6. Safe 0x0 degenerate viewport guard (zero panics).
    assert!(matches!(
        WebContainer::standard().lower(0.0),
        Err(SemError::InvalidDimension { .. })
    ));
    let _deg_el = WebContainer::standard().lower_safe(0.0);
    let mut deg_harness = AppTestHarness::new(WebReplacementApp::new(), 0, 0);
    assert!(!deg_harness.render_solid().rgba8.is_empty());
}

#[test]
fn dom1_02_forms_and_wizard_desktop_and_mobile_parity() {
    run_full_wizard_flow_for_viewport(1280, 800);
    run_full_wizard_flow_for_viewport(390, 844);

    // Also verify Starter/Pro non-Enterprise conditional branch skips 'compliance'.
    let mut h = AppTestHarness::new(WebReplacementApp::new(), 1280, 800);
    assert!(h.click_key("field_full_name"));
    h.type_text("Grace Hopper");
    assert!(h.click_key("field_email"));
    h.type_text("grace@vectorux.dev");
    assert!(h.click_key("field_access_secret"));
    h.type_text("Compiler99");
    assert!(h.click_key("btn_wizard.next"));
    assert_eq!(h.app().wizard.wizard.current_step(), "workspace");
    assert!(verify_semantic_form(&h.app().wizard.form, None).passed);
}

#[test]
fn dom1_03_command_palette_wireframe_svg_motion_and_rubric_c_gate() {
    let mut h = AppTestHarness::new(WebReplacementApp::new(), 1280, 800);

    // 1. Primary+K opens CommandRegistry palette with FocusTrapStack, filters, & toggles Wireframe.
    h.press_key(KeyCode::Char('k'), Modifiers::primary());
    assert!(h.app().palette_open);
    assert_eq!(h.app().focus_traps.depth(), 1);
    assert!(h.audit_ux().passed);

    assert!(h.click_key("palette_search"));
    h.type_text("wire");
    assert!(h.click_key("pal_cmd_view.wireframe"));
    assert!(!h.app().palette_open);
    assert!(h.app().wireframe);
    assert_eq!(h.app().focus_traps.depth(), 0);

    // Re-open and test Escape closes modal & restores focus trap.
    h.press_key(KeyCode::Char('k'), Modifiers::primary());
    assert!(h.app().palette_open);
    h.press_key(KeyCode::Escape, Modifiers::NONE);
    assert!(!h.app().palette_open);
    assert_eq!(h.app().focus_traps.depth(), 0);

    // 2. Toggle Container Standard (1140) -> Fluid (1280) and verify live layout resize.
    assert!((h.rect_of_key("web_container").unwrap().w - 1140.0).abs() <= 0.5);
    assert!(h.click_key("btn_container"));
    assert!((h.rect_of_key("web_container").unwrap().w - 1280.0).abs() <= 0.5);
    assert!(h.audit_ux().passed);
    assert!(h.click_key("btn_container"));

    // 3. K-P-4 MotionProfile selector (`Full` -> `Reduce` -> `Still` parallax == 0.0).
    h.send(WebMsg::SetMotionProfile(MotionProfile::Still));
    assert_eq!(h.app().clock.effective_profile(), MotionProfile::Still);
    assert_eq!(h.app().clock.parallax_scale(), 0.0);
    assert!(verify_semantic_motion(&h.app().focus_rig, None, 0.0, false).passed);

    // 3. Solid vs Wireframe PNGs + Tier-0 pure-vector SVG (`0 <text>`, `0 <image>`).
    let solid = h.render_solid();
    let wireframe = h.render_wireframe();
    let solid_png = solid.to_png_bytes().expect("solid PNG");
    let wire_png = wireframe.to_png_bytes().expect("wireframe PNG");
    assert!(is_valid_png(&solid_png));
    assert!(is_valid_png(&wire_png));
    assert_ne!(solid_png, wire_png);

    let svg_solid = h.export_tier0_svg(false);
    let svg_wire = h.export_tier0_svg(true);
    assert!(svg_solid.starts_with("<svg ") && svg_solid.contains("</svg>"));
    assert!(!svg_solid.contains("<text"));
    assert!(!svg_solid.contains("<image"));
    assert!(!svg_solid.contains("data:image/"));
    assert_ne!(svg_solid, svg_wire);

    // 4. Automated Rubric C Verification Scorer (>= 88/100, 0 disqualifiers).
    let mut disqualifiers: Vec<&'static str> = Vec::new();
    let mut score = 0.0f64;

    // C1 (30%): 8-col grid math, offsets, order, wrap, nested subgrids.
    let c1_ok = {
        let row_test = WebRow::new()
            .gutter(16.0)
            .col(WebColumn::with_key("a").xs(8).md(3).offset_md(1).order_md(2))
            .col(WebColumn::with_key("b").xs(8).md(4).order_md(1));
        let solved = row_test
            .solve(&WebContainer::standard().to_grid_spec(), 900.0)
            .unwrap();
        let bad_offset = WebRow::new().col(WebColumn::with_key("bad").xs(6).offset_xs(3));
        let rejected_overflow = bad_offset
            .solve(&WebContainer::standard().to_grid_spec(), 900.0)
            .is_err();
        if !rejected_overflow {
            disqualifiers.push("offset + span > 8 unchecked");
        }
        solved[0].key == "b"
            && solved[1].key == "a"
            && solved[1].col_start == 6
            && rejected_overflow
    };
    if c1_ok {
        score += 30.0;
    }

    // C2 (20%): Breakpoint determinism, container max-widths, 0x0 guard.
    let c2_ok = WebBreakpoint::from_viewport_width(575.0).unwrap() == WebBreakpoint::Xs
        && WebBreakpoint::from_viewport_width(576.0).unwrap() == WebBreakpoint::Sm
        && WebBreakpoint::from_viewport_width(767.0).unwrap() == WebBreakpoint::Sm
        && WebBreakpoint::from_viewport_width(768.0).unwrap() == WebBreakpoint::Md
        && WebBreakpoint::from_viewport_width(991.0).unwrap() == WebBreakpoint::Md
        && WebBreakpoint::from_viewport_width(992.0).unwrap() == WebBreakpoint::Lg
        && WebBreakpoint::from_viewport_width(1199.0).unwrap() == WebBreakpoint::Lg
        && WebBreakpoint::from_viewport_width(1200.0).unwrap() == WebBreakpoint::Xl
        && WebContainer::standard().lower(0.0).is_err();
    if c2_ok {
        score += 20.0;
    }

    // C3 (25%): Form & Wizard ValidityState + Desktop/Mobile parity.
    let c3_ok = verify_semantic_form(&h.app().wizard.form, None).passed;
    if c3_ok {
        score += 25.0;
    } else {
        disqualifiers.push("form semantic gate failed");
    }

    // C4 (15%): WCAG 2.1/2.2 & WAI-ARIA 1.2 parity across Desktop & Mobile.
    h.set_viewport(1280, 800);
    let desk_audit = h.audit_ux();
    h.set_viewport(390, 844);
    let mob_audit = h.audit_ux();
    let ak = h.build_a11y();
    let roles: BTreeSet<String> = ak.nodes.iter().map(|(_, n)| format!("{:?}", n.role())).collect();
    let c4_ok = desk_audit.passed
        && mob_audit.passed
        && roles.contains("TextInput")
        && roles.contains("RadioGroup")
        && roles.contains("Button");
    if c4_ok {
        score += 15.0;
    } else {
        disqualifiers.push("WCAG/ARIA audit failed");
    }

    // C5 (10%): Pure-vector & Wireframe & Tier-0 SVG parity.
    let c5_ok = is_valid_png(&solid_png)
        && is_valid_png(&wire_png)
        && solid_png != wire_png
        && !svg_solid.contains("<text")
        && !svg_solid.contains("<image");
    if c5_ok {
        score += 10.0;
    }

    assert!(
        disqualifiers.is_empty(),
        "Rubric C disqualifiers present: {disqualifiers:?}"
    );
    assert!(
        score >= 88.0,
        "Rubric C score {score:.1}/100 below required 88/100"
    );
}
