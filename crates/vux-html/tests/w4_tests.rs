//! Exhaustive Workstream 4 (`w4_forms_inputs.rs`) Verification Suite (`T-HTML-097`..`T-HTML-133` + `T-API-05`).
//!
//! Covers:
//! - All 15 WHATWG form container & control elements (`form`, `label`, `input`, `button`, `select`,
//!   `selectedcontent`, `datalist`, `optgroup`, `option`, `textarea`, `output`, `progress`, `meter`,
//!   `fieldset`, `legend`).
//! - All 22 `<input type="...">` state machines + `<input type="checkbox" switch>`.
//! - All mandatory negative, degenerate, security, and boundary controls (zero-cleartext password
//!   audit, `min == max`, `step == 0`, `max == 0`, `min > max`, `NaN`, invalid ISO dates `2026-02-29`
//!   & `2100-02-29`, 52/53-week ISO-8601 years, invalid hex color `#ZZZ`, `<fieldset disabled>`
//!   first-`<legend>` exemption, unknown `<input type="foo">`, critically damped non-negative springs,
//!   bounded `PeriodicOscillator` indeterminate `<progress>`, bit-exact determinism, and all 5 display classes).

use std::collections::BTreeSet;

use vux_html::w4_forms_inputs::{
    MeterBand, classify_meter_band, is_control_effectively_disabled, validate_email_value,
    validate_html_color_hex, validate_iso_datetime_local, validate_iso_month, validate_iso_time,
    validate_url_value, verify_non_negative_spring_envelope,
};
use vux_html::*;
use vux_math::{
    DisplayClass, PaintStyle, PrimitiveGeom, SpringState, Vec3, Viewport,
    sdf_extruded_rounded_rect_f64,
};

fn default_vp() -> Viewport {
    Viewport::new(1280, 900, 1.0, 8)
}

fn assert_scene_all_finite(scene: &SceneIr) {
    assert!(
        scene.aria_tree.validate().is_ok(),
        "VuxAriaTree validation failed"
    );
    for p in scene
        .primitives
        .iter()
        .chain(scene.top_layer_primitives.iter())
    {
        assert!(p.aabb.min.is_finite(), "non-finite AABB min on prim {}", p.id);
        assert!(p.aabb.max.is_finite(), "non-finite AABB max on prim {}", p.id);
        assert!(
            p.aabb.min.x <= p.aabb.max.x
                && p.aabb.min.y <= p.aabb.max.y
                && p.aabb.min.z <= p.aabb.max.z,
            "inverted AABB on prim {}: {:?}..{:?}",
            p.id,
            p.aabb.min,
            p.aabb.max
        );
        assert!(p.transform.is_finite(), "non-finite transform on prim {}", p.id);
        match p.geom {
            PrimitiveGeom::Sphere { center, radius } => {
                assert!(center.is_finite() && radius.is_finite() && radius >= 0.0);
            }
            PrimitiveGeom::Capsule { a, b, radius } => {
                assert!(a.is_finite() && b.is_finite() && radius.is_finite() && radius >= 0.0);
            }
            PrimitiveGeom::Torus {
                center,
                normal,
                major_r,
                minor_r,
            } => {
                assert!(
                    center.is_finite()
                        && normal.is_finite()
                        && major_r.is_finite()
                        && major_r > 0.0
                        && minor_r.is_finite()
                        && minor_r >= 0.0
                );
            }
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            } => {
                assert!(
                    center.is_finite()
                        && half_extents_xy[0].is_finite()
                        && half_extents_xy[1].is_finite()
                        && half_extents_xy[0] >= 0.0
                        && half_extents_xy[1] >= 0.0
                        && corner_radius.is_finite()
                        && corner_radius >= 0.0
                        && half_depth_z.is_finite()
                        && half_depth_z >= 0.0
                        && bevel_radius.is_finite()
                        && bevel_radius >= 0.0
                );
            }
            PrimitiveGeom::ColorSlice2D {
                center,
                half_extents,
                hue_rad,
            } => {
                assert!(
                    center.is_finite()
                        && half_extents.is_finite()
                        && hue_rad.is_finite()
                        && half_extents.x >= 0.0
                        && half_extents.y >= 0.0
                );
            }
            _ => {}
        }
    }
    for st in scene.interactive_states.values() {
        assert!(
            st.settle_time_sec.is_finite(),
            "non-finite settle_time_sec on node {}: {}",
            st.node_id.0,
            st.settle_time_sec
        );
        assert!(st.spring_current.pos.is_finite());
        assert!(st.spring_current.vel.is_finite());
        assert!(st.z_elevation_offset.is_finite());
    }
    for g in &scene.positioned_glyphs {
        assert!(g.pen_x.is_finite() && g.pen_y.is_finite() && g.pen_z.is_finite() && g.scale.is_finite());
    }
    for sem in &scene.semantic_nodes {
        assert!(!sem.boundary_equation.is_empty());
        assert!(!sem.sdf_equation.is_empty());
        assert!(!sem.depth_equation.is_empty());
        assert!(!sem.kinematics_equation.is_empty());
    }
}

fn prims_for_id<'a>(scene: &'a SceneIr, html_id: &str) -> Vec<&'a vux_math::RenderPrimitive> {
    let nid = scene.dom.get_by_html_id(html_id).expect(html_id).id.0;
    scene
        .primitives
        .iter()
        .chain(scene.top_layer_primitives.iter())
        .filter(|p| p.dom_node_id == nid)
        .collect()
}

fn aria_for_id<'a>(scene: &'a SceneIr, html_id: &str) -> &'a VuxAriaNode {
    let nid = scene.dom.get_by_html_id(html_id).expect(html_id).id;
    scene
        .aria_tree
        .nodes
        .iter()
        .find(|n| n.dom_node_id == nid)
        .unwrap_or_else(|| panic!("ARIA node missing for #{html_id}"))
}

fn sem_for_id<'a>(scene: &'a SceneIr, html_id: &str) -> &'a SemanticElementRecord {
    let nid = scene.dom.get_by_html_id(html_id).expect(html_id).id;
    scene
        .semantic_nodes
        .iter()
        .find(|s| s.node_id == nid)
        .unwrap_or_else(|| panic!("SemanticElementRecord missing for #{html_id}"))
}

// ============================================================================
// 1. Exhaustive Matrix Coverage: ALL 15 Form Elements + ALL 22 <input> Types + switch
// ============================================================================

#[test]
fn w4_all_15_form_elements_and_all_22_input_types_plus_switch_compile_distinctly() {
    let html = r##"
    <form id="f_main" aria-label="Complete VectorUX Form">
      <fieldset id="fs_main">
        <legend id="lg_main">Vector Controls</legend>
        <label id="lbl_txt" for="inp_text">Username</label>
        <input id="inp_hidden" type="hidden" name="csrf" value="tok_987654">
        <input id="inp_text" type="text" value="VectorUX" placeholder="Name">
        <input id="inp_search" type="search" value="SDF query">
        <input id="inp_tel" type="tel" value="+1-555-0199">
        <input id="inp_url" type="url" value="https://vectorux.dev/docs">
        <input id="inp_email" type="email" value="engineer@vectorux.dev">
        <input id="inp_password" type="password" value="VaultKey!42">
        <input id="inp_date" type="date" value="2026-11-27">
        <input id="inp_month" type="month" value="2026-11">
        <input id="inp_week" type="week" value="2020-W53">
        <input id="inp_time" type="time" value="14:30">
        <input id="inp_dtl" type="datetime-local" value="2026-11-27T14:30">
        <input id="inp_number" type="number" min="0" max="100" step="5" value="40">
        <input id="inp_range" type="range" min="0" max="100" value="65">
        <input id="inp_color" type="color" value="#3388ff">
        <input id="inp_checkbox" type="checkbox" checked>
        <input id="inp_switch" type="checkbox" switch checked>
        <input id="inp_radio" type="radio" name="grp" checked>
        <input id="inp_file" type="file" data-vux-files="mesh.vuxb">
        <input id="inp_submit" type="submit" value="Send">
        <input id="inp_image" type="image" src="icon.png" alt="Go">
        <input id="inp_reset" type="reset" value="Clear">
        <input id="inp_button" type="button" value="Action">
        <button id="btn_main" type="button">Execute</button>
        <select id="sel_main" open>
          <button><selectedcontent id="sc_main"></selectedcontent></button>
          <optgroup id="og_main" label="Group A">
            <option id="opt_1" value="one">Alpha</option>
            <option id="opt_2" value="two" selected><span>Beta</span> Prime</option>
          </optgroup>
        </select>
        <datalist id="dl_main">
          <option value="Sphere">Sphere</option>
          <option value="Torus">Torus</option>
        </datalist>
        <textarea id="ta_main">Line One
Line Two</textarea>
        <output id="out_main" for="inp_range">65%</output>
        <progress id="prog_main" value="70" max="100">70%</progress>
        <meter id="meter_main" min="0" max="100" low="30" high="70" optimum="90" value="85">85</meter>
      </fieldset>
    </form>
    "##;

    let scene = compile_html_to_scene(html, default_vp(), 0.05).expect("full W4 scene compiles");
    assert_scene_all_finite(&scene);

    // Verify all 15 W4 HtmlTag kinds (except Input which maps to Input(InputType)) + all 22 InputTypes appear!
    let expected_html_tags = [
        HtmlTag::Form,
        HtmlTag::Label,
        HtmlTag::Button,
        HtmlTag::Select,
        HtmlTag::SelectedContent,
        HtmlTag::Datalist,
        HtmlTag::Optgroup,
        HtmlTag::Option,
        HtmlTag::Textarea,
        HtmlTag::Output,
        HtmlTag::Progress,
        HtmlTag::Meter,
        HtmlTag::Fieldset,
        HtmlTag::Legend,
    ];
    let seen_kinds: BTreeSet<VuxElementKind> = scene.semantic_nodes.iter().map(|s| s.kind).collect();
    for tag in expected_html_tags {
        assert!(
            seen_kinds.contains(&VuxElementKind::Html(tag)),
            "Missing SemanticElementRecord for HtmlTag::{tag:?}"
        );
    }
    for ty in InputType::ALL {
        assert!(
            seen_kinds.contains(&VuxElementKind::Input(ty)),
            "Missing SemanticElementRecord for InputType::{ty:?}"
        );
    }

    // Verify switch API flag recorded
    let sw_sem = sem_for_id(&scene, "inp_switch");
    assert!(sw_sem.flags.contains(InteractiveApiFlag::SWITCH));
    assert_eq!(aria_for_id(&scene, "inp_switch").role, "switch");

    // Verify hidden input has strictly 0 primitives & 0 glyphs
    let hid_sem = sem_for_id(&scene, "inp_hidden");
    assert_eq!(hid_sem.primitive_range.1, 0);
    assert_eq!(hid_sem.glyph_run_range.1, 0);
    assert!(prims_for_id(&scene, "inp_hidden").is_empty());

    // Verify EVERY ONE of the 21 visible <input> types emitted >= 1 vector primitive
    let visible_input_ids = [
        "inp_text", "inp_search", "inp_tel", "inp_url", "inp_email", "inp_password",
        "inp_date", "inp_month", "inp_week", "inp_time", "inp_dtl", "inp_number",
        "inp_range", "inp_color", "inp_checkbox", "inp_switch", "inp_radio", "inp_file",
        "inp_submit", "inp_image", "inp_reset", "inp_button",
    ];
    for id in visible_input_ids {
        assert!(
            !prims_for_id(&scene, id).is_empty(),
            "Expected >= 1 vector primitive for #{id}"
        );
    }

    // Verify password secret NEVER leaked anywhere in this full scene either!
    let aria_json = scene.aria_tree.to_json();
    assert!(!aria_json.contains("VaultKey!42"));
}

// ============================================================================
// 2. CRITICAL SECURITY NEGATIVE CONTROL: <input type="password"> ZERO CLEARTEXT
// ============================================================================

#[test]
fn w4_password_zero_cleartext_audit_across_primitives_glyphs_semantic_forms_and_aria_json() {
    let secret = "TopS3cr3t!VectorUX#99";
    let html = format!(
        r#"<form id="auth">
             <label for="pw">Passphrase</label>
             <input id="pw" type="password" value="{secret}" minlength="30">
           </form>"#
    );
    let scene = compile_html_to_scene(&html, default_vp(), 0.08).unwrap();
    assert_scene_all_finite(&scene);

    let pw_id = scene.dom.get_by_html_id("pw").unwrap().id;
    let pw_prims = prims_for_id(&scene, "pw");

    // 1. Must emit solid mask dots (Sphere) matching the character count (or visible capacity)
    let sphere_count = pw_prims
        .iter()
        .filter(|p| matches!(p.geom, PrimitiveGeom::Sphere { radius, .. } if radius > 0.0))
        .count();
    assert!(
        sphere_count >= 10,
        "Expected solid Sphere mask dots for password, found {sphere_count}"
    );

    // 2. ZERO glyph runs for the password node (zero cleartext glyphs!)
    let pw_glyph_runs: Vec<_> = scene
        .glyph_runs
        .iter()
        .filter(|r| r.dom_node_id == pw_id.0)
        .collect();
    assert!(
        pw_glyph_runs.is_empty(),
        "Password input must NEVER emit cleartext glyph runs!"
    );

    // 3. ZERO cleartext in SemanticElementRecord (attributes + text_content + equations)
    let pw_sem = sem_for_id(&scene, "pw");
    assert!(!pw_sem.text_content.contains(secret));
    assert!(pw_sem.text_content.is_empty());
    assert!(!pw_sem.boundary_equation.contains(secret));
    assert!(!pw_sem.sdf_equation.contains(secret));
    for v in pw_sem.attributes.values() {
        assert!(!v.contains(secret), "Cleartext leaked in semantic attr: {v}");
    }
    let masked_attr = pw_sem.attributes.get("value").expect("masked value attr");
    assert_eq!(masked_attr.chars().count(), secret.chars().count());
    assert!(masked_attr.chars().all(|c| c == PASSWORD_MASK_CHAR));

    // 4. ZERO cleartext in SceneIr::forms (controls & validation_errors)
    for fs in scene.forms.values() {
        for val in fs.controls.values() {
            let dbg = format!("{val:?}");
            assert!(!dbg.contains(secret), "Cleartext leaked in FormControlValue!");
        }
        for err in fs.validation_errors.values() {
            assert!(!err.contains(secret), "Cleartext leaked in validation error!");
        }
    }

    // 5. ZERO cleartext in VuxAriaTree & canonical JSON + validation error sets aria-invalid
    let aria_json = scene.aria_tree.to_json();
    assert!(!aria_json.contains(secret), "Cleartext leaked in ARIA JSON!");
    let pw_aria = aria_for_id(&scene, "pw");
    assert!(pw_aria.is_password_masked);
    assert_eq!(pw_aria.name, "Passphrase");
    assert_eq!(pw_aria.value.chars().count(), secret.chars().count());
    assert!(pw_aria.value.chars().all(|c| c == PASSWORD_MASK_CHAR));
    assert!(pw_aria.states.invalid, "minlength=30 should flag aria-invalid");
}

// ============================================================================
// 3. <input type="hidden"> ZERO Primitives & Semantic/Form Value Only
// ============================================================================

#[test]
fn w4_hidden_input_emits_zero_primitives_and_binds_form_state() {
    let html = r#"<form id="f"><input id="hid" type="hidden" name="session" value="abc-123"></form>"#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    assert_scene_all_finite(&scene);

    let hid_id = scene.dom.get_by_html_id("hid").unwrap().id;
    let form_id = scene.dom.get_by_html_id("f").unwrap().id;
    assert!(prims_for_id(&scene, "hid").is_empty());
    assert!(scene.glyph_runs.iter().all(|g| g.dom_node_id != hid_id.0));
    assert!(!scene.focus_order.contains(&hid_id));
    assert!(
        scene.aria_tree.nodes.iter().all(|n| n.dom_node_id != hid_id),
        "hidden input must not appear in ARIA tree"
    );
    assert_eq!(
        scene.forms[&form_id].controls.get(&hid_id),
        Some(&FormControlValue::Text(String::from("abc-123")))
    );
}

// ============================================================================
// 4. <input type="search"> Thin-Slab Pill SDF + Magnifying Glass + Critically Damped Clear-X
// ============================================================================

#[test]
fn w4_search_input_extruded_pill_sdf_magnifying_glass_and_critically_damped_clear_x() {
    let html = r#"<input id="q" type="search" value="vector" style="width: 200px; height: 28px;">"#;
    let scene = compile_html_to_scene(html, default_vp(), 0.04).unwrap();
    assert_scene_all_finite(&scene);

    let q_prims = prims_for_id(&scene, "q");
    // Must contain ExtrudedRoundedRect pill with corner_radius == half_height (0% collapse!)
    let pill = q_prims
        .iter()
        .find_map(|p| match p.geom {
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            } => Some((center, half_extents_xy, corner_radius, half_depth_z, bevel_radius)),
            _ => None,
        })
        .expect("search pill ExtrudedRoundedRect");
    assert!((pill.1[1] - 14.0).abs() < 1e-6);
    assert!((pill.2 - 14.0).abs() < 1e-6, "Pill radius must equal half_height (zero collapse!)");

    // Verify exact 3D SDF: strictly negative inside, exact 0.0 on pill boundary!
    let interior_sdf = sdf_extruded_rounded_rect_f64(
        Vec3::new(0.0, 0.0, 0.0),
        pill.1,
        pill.2,
        pill.3,
        pill.4,
    )
    .unwrap();
    let boundary_sdf = sdf_extruded_rounded_rect_f64(
        Vec3::new(0.0, pill.1[1], 0.0),
        pill.1,
        pill.2,
        pill.3,
        pill.4,
    )
    .unwrap();
    assert!(interior_sdf < 0.0, "expected interior SDF < 0, got {interior_sdf}");
    assert!(boundary_sdf.abs() < 1e-12, "expected boundary SDF == 0, got {boundary_sdf}");

    // Must contain magnifying glass Torus + handle & clear-X Capsules (>= 3 capsules)
    assert!(q_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::Torus { .. })));
    let caps = q_prims
        .iter()
        .filter(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. }))
        .count();
    assert!(caps >= 3, "Expected magnifying handle + 2 clear-X capsules, got {caps}");

    // Critically damped spring zeta >= 1.0 & strictly non-negative scale envelope
    let q_id = scene.dom.get_by_html_id("q").unwrap().id;
    let st = scene.interactive_states[&q_id.0];
    assert!(st.spring_params.zeta >= 1.0);
    let times: Vec<f64> = (0..100).map(|i| (i as f64) * 0.02).collect();
    assert!(verify_non_negative_spring_envelope(&st.spring_params, &st.spring_initial, 1.0, &times).unwrap());
    assert_eq!(aria_for_id(&scene, "q").role, "searchbox");
}

// ============================================================================
// 5. Specialized Vector Icons: tel, url, email, file, reset, submit, image, button + unknown type="foo"
// ============================================================================

#[test]
fn w4_tel_url_email_file_buttons_and_unknown_input_type_fallback() {
    let html = r#"
    <form>
      <input id="t_foo" type="foo" value="DefaultToText">
      <input id="t_tel" type="tel" value="555-0100">
      <input id="t_url_ok" type="url" value="https://example.org/path">
      <input id="t_url_bad" type="url" value="not a url">
      <input id="t_em_ok" type="email" multiple value="a@b.com, c@d.org">
      <input id="t_em_bad" type="email" value="broken@@domain">
      <input id="t_file" type="file" data-vux-files="C:\Users\secret\report.vuxb">
      <input id="t_sub" type="submit" value="Publish">
      <input id="t_img" type="image" src="badge.png" alt="Go">
      <input id="t_rst" type="reset" value="Reset">
      <input id="t_btn" type="button" value="Ping">
    </form>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.03).unwrap();
    assert_scene_all_finite(&scene);

    // Unknown type="foo" defaults cleanly to InputType::Text
    assert_eq!(sem_for_id(&scene, "t_foo").kind, VuxElementKind::Input(InputType::Text));
    assert_eq!(aria_for_id(&scene, "t_foo").role, "textbox");

    // tel: CubicBezier handset curve
    assert!(prims_for_id(&scene, "t_tel").iter().any(|p| matches!(p.geom, PrimitiveGeom::CubicBezier(_))));

    // url: chain-link Capsules + validity checks
    assert!(prims_for_id(&scene, "t_url_ok").iter().filter(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. })).count() >= 3);
    assert!(!aria_for_id(&scene, "t_url_ok").states.invalid);
    assert!(aria_for_id(&scene, "t_url_bad").states.invalid);
    assert!(validate_url_value("https://vux.io"));
    assert!(!validate_url_value("ftp://"));

    // email: 6-line envelope polyline + multiple validation
    assert!(prims_for_id(&scene, "t_em_ok").iter().filter(|p| matches!(p.geom, PrimitiveGeom::Line(_))).count() >= 6);
    assert!(!aria_for_id(&scene, "t_em_ok").states.invalid);
    assert!(aria_for_id(&scene, "t_em_bad").states.invalid);
    assert!(validate_email_value("x@y.io, z@w.dev", true));
    assert!(!validate_email_value("x@y.io, bad", true));

    // file: dashed drop-zone lines + upload QuadBezier + basename-only sandbox sanitization
    let file_prims = prims_for_id(&scene, "t_file");
    assert!(file_prims.iter().filter(|p| matches!(p.geom, PrimitiveGeom::Line(_))).count() >= 8);
    assert!(file_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::QuadBezier(_))));
    let file_sem = sem_for_id(&scene, "t_file");
    assert_eq!(file_sem.text_content, "report.vuxb", "File path must strip raw OS directories!");
    assert!(!file_sem.text_content.contains("C:\\"));
    assert_eq!(aria_for_id(&scene, "t_file").role, "button");

    // image: vectorize_raster_rgba analytical badge polygons emitted (zero raw raster retained)
    let img_sem = sem_for_id(&scene, "t_img");
    let poly_cnt: usize = img_sem
        .attributes
        .get("data-vux-vectorized-polygons")
        .unwrap()
        .parse()
        .unwrap();
    assert!(poly_cnt >= 2, "Expected vectorized analytical polygons from vectorize_raster_rgba");
    assert!(prims_for_id(&scene, "t_img").len() > poly_cnt);

    // reset: outlined pill + QuadBezier reset arc + arrowhead lines
    let rst_prims = prims_for_id(&scene, "t_rst");
    assert!(rst_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::QuadBezier(_))));
    assert!(rst_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::Line(_))));

    // button: critically damped spring (zeta >= 1.0)
    let btn_id = scene.dom.get_by_html_id("t_btn").unwrap().id;
    assert!(scene.interactive_states[&btn_id.0].spring_params.zeta >= 1.0);
}

// ============================================================================
// 6. Temporal Controls: ISO-8601 Leap Years, 52/53-Week Years, Month 4x3, Radial Clock, Datetime-Local
// ============================================================================

#[test]
fn w4_temporal_pickers_iso8601_leap_years_53_week_rules_and_clock_dial() {
    let html = r#"
    <form>
      <input id="d_leap_2000" type="date" value="2000-02-29">
      <input id="d_leap_2020" type="date" value="2020-02-29">
      <input id="d_bad_2026" type="date" value="2026-02-29">
      <input id="d_bad_2100" type="date" value="2100-02-29">
      <input id="m_ok" type="month" value="2026-11">
      <input id="m_bad" type="month" value="2026-13">
      <input id="w_2020_53" type="week" value="2020-W53">
      <input id="w_2026_53" type="week" value="2026-W53">
      <input id="w_2025_53" type="week" value="2025-W53">
      <input id="w_2021_53" type="week" value="2021-W53">
      <input id="w_2026_54" type="week" value="2026-W54">
      <input id="tm_ok" type="time" value="09:45">
      <input id="tm_bad" type="time" value="25:99">
      <input id="dt_ok" type="datetime-local" value="2020-02-29T18:15">
      <input id="dt_bad" type="datetime-local" value="2026-02-29T12:00">
    </form>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    assert_scene_all_finite(&scene);

    // Date leap-year rules: 2000 & 2020 valid; 2026-02-29 & 2100-02-29 cleanly rejected!
    assert!(!aria_for_id(&scene, "d_leap_2000").states.invalid);
    assert!(!aria_for_id(&scene, "d_leap_2020").states.invalid);
    assert!(aria_for_id(&scene, "d_bad_2026").states.invalid);
    assert!(aria_for_id(&scene, "d_bad_2100").states.invalid);
    // Date calendar grid emitted (1 tray + 1 top panel + 29 leap-day cells = 31 primitives)
    assert!(prims_for_id(&scene, "d_leap_2000").len() >= 30);

    // Month 4x3 grid (1 tray + 1 top panel + 12 month tiles = 14 primitives) & validation
    assert!(!aria_for_id(&scene, "m_ok").states.invalid);
    assert!(aria_for_id(&scene, "m_bad").states.invalid);
    assert!(prims_for_id(&scene, "m_ok").len() >= 14);
    assert_eq!(validate_iso_month("2026-00"), None);
    assert_eq!(validate_iso_month("2026-12"), Some((2026, 12)));

    // ISO-8601 52/53-week validation via layout3d::iso_weeks_in_year:
    // 2020 (leap Wed) -> 53 weeks; 2026 (Jan 1 = Thu) -> 53 weeks;
    // 2025 (non-leap Wed) & 2021 (Fri) -> 52 weeks (W53 REJECTED!); W54 always rejected!
    assert_eq!(iso_weeks_in_year(2020), 53);
    assert_eq!(iso_weeks_in_year(2026), 53);
    assert_eq!(iso_weeks_in_year(2025), 52);
    assert_eq!(iso_weeks_in_year(2021), 52);
    assert!(!aria_for_id(&scene, "w_2020_53").states.invalid);
    assert!(!aria_for_id(&scene, "w_2026_53").states.invalid);
    assert!(aria_for_id(&scene, "w_2025_53").states.invalid);
    assert!(aria_for_id(&scene, "w_2021_53").states.invalid);
    assert!(aria_for_id(&scene, "w_2026_54").states.invalid);
    assert_eq!(
        sem_for_id(&scene, "w_2020_53").attributes.get("data-vux-iso-weeks-in-year").map(String::as_str),
        Some("53")
    );

    // Time radial clock dial (Torus + 12 tick capsules + hour/minute hands + pin sphere)
    assert!(!aria_for_id(&scene, "tm_ok").states.invalid);
    assert!(aria_for_id(&scene, "tm_bad").states.invalid);
    let tm_prims = prims_for_id(&scene, "tm_ok");
    assert!(tm_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::Torus { .. })));
    assert!(tm_prims.iter().filter(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. })).count() >= 14);
    assert!(tm_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::Sphere { .. })));
    assert_eq!(validate_iso_time("23:59:59"), Some((23, 59, 59)));
    assert_eq!(validate_iso_time("24:00"), None);

    // Datetime-local coupled calendar grid + clock dial
    assert!(!aria_for_id(&scene, "dt_ok").states.invalid);
    assert!(aria_for_id(&scene, "dt_bad").states.invalid);
    let dt_prims = prims_for_id(&scene, "dt_ok");
    assert!(dt_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::Torus { .. })));
    assert!(dt_prims.len() >= 45, "Expected coupled 29-day calendar + radial clock primitives");
    assert!(validate_iso_datetime_local("2020-02-29T18:15").is_some());
    assert!(validate_iso_datetime_local("2026-02-29T12:00").is_none());
}

// ============================================================================
// 7. Div-by-Zero & NaN Negative Guards: number (step=0, NaN, min>max), range (min==max)
// ============================================================================

#[test]
fn w4_number_and_range_degenerate_bounds_zero_div_by_zero_zero_nan() {
    let html = r#"
    <form>
      <input id="n_bad" type="number" min="10" max="5" step="0" value="NaN">
      <input id="n_step0" type="number" step="0" value="42">
      <input id="n_huge" type="number" min="-1e308" max="1e308" step="0.5" value="1e308">
      <input id="r_eq" type="range" min="5" max="5" value="5">
      <input id="r_inv" type="range" min="10" max="5" value="7">
      <input id="r_ok" type="range" min="0" max="200" value="150">
    </form>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.05).unwrap();
    assert_scene_all_finite(&scene);

    // number: NaN flags aria-invalid, emits up/down triangular ClosedContour2D steppers, zero NaN!
    assert!(aria_for_id(&scene, "n_bad").states.invalid);
    assert_eq!(aria_for_id(&scene, "n_bad").role, "spinbutton");
    let tri_count = prims_for_id(&scene, "n_step0")
        .iter()
        .filter(|p| matches!(p.geom, PrimitiveGeom::ClosedContour2D { seg_len: 3, .. }))
        .count();
    assert_eq!(tri_count, 2, "Expected up and down triangular stepper arrows");
    assert!(!aria_for_id(&scene, "n_step0").states.invalid);

    // range: min==max and min>max produce valid track + progress capsules + centered spherical thumb
    for id in ["r_eq", "r_inv", "r_ok"] {
        let r_prims = prims_for_id(&scene, id);
        assert_eq!(
            r_prims
                .iter()
                .filter(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. }))
                .count(),
            2,
            "Expected track + fill capsules on #{id}"
        );
        assert_eq!(
            r_prims
                .iter()
                .filter(|p| matches!(p.geom, PrimitiveGeom::Sphere { .. }))
                .count(),
            1,
            "Expected 3D spherical thumb on #{id}"
        );
        assert_eq!(aria_for_id(&scene, id).role, "slider");
    }
}

// ============================================================================
// 8. <input type="color"> OKLCH Hue Torus + Operator B ColorSlice2D + Class 0/1A Degrade + #ZZZ
// ============================================================================

#[test]
fn w4_color_oklch_torus_and_operator_b_slice_plus_class0_degrade_and_invalid_hex() {
    let html = r##"
    <form>
      <input id="c_red" type="color" value="#FF0000">
      <input id="c_green" type="color" value="#00FF00">
      <input id="c_blue" type="color" value="#0000FF">
      <input id="c_mid" type="color" value="#3388CC">
      <input id="c_white" type="color" value="#FFFFFF">
      <input id="c_bad" type="color" value="#ZZZ">
    </form>
    "##;

    // Class 3 GPU SDF: must emit Hue Torus + Operator B ColorSlice2D + swatch slab
    let s3 = compile_html_to_scene_for_class(html, default_vp(), 0.0, DisplayClass::Class3GpuSdf).unwrap();
    assert_scene_all_finite(&s3);

    let form_id = s3.dom.nodes.iter().find(|n| n.html_tag() == Some(HtmlTag::Form)).unwrap().id;
    let expected_rgb = [
        ("c_red", (255u8, 0u8, 0u8)),
        ("c_green", (0, 255, 0)),
        ("c_blue", (0, 0, 255)),
        ("c_mid", (0x33, 0x88, 0xCC)),
        ("c_white", (255, 255, 255)),
    ];
    for (id, (er, eg, eb)) in expected_rgb {
        let cp = prims_for_id(&s3, id);
        assert!(cp.iter().any(|p| matches!(p.geom, PrimitiveGeom::Torus { .. })), "#{id} missing OKLCH Hue Torus");
        assert!(cp.iter().any(|p| matches!(p.geom, PrimitiveGeom::ColorSlice2D { .. })), "#{id} missing Operator B ColorSlice2D");
        assert!(cp.iter().any(|p| matches!(p.geom, PrimitiveGeom::ExtrudedRoundedRect { .. })), "#{id} missing active swatch slab");
        assert!(!aria_for_id(&s3, id).states.invalid);

        // Operator B slice SDF evaluated and finite, and exact 24-bit sRGB round-trip!
        let sdf_val: f64 = sem_for_id(&s3, id)
            .attributes
            .get("data-vux-oklch-slice-sdf")
            .unwrap()
            .parse()
            .unwrap();
        assert!(sdf_val.is_finite());
        let nid = s3.dom.get_by_html_id(id).unwrap().id;
        match s3.forms[&form_id].controls.get(&nid) {
            Some(FormControlValue::Color(c)) => {
                let back = vux_math::linear_srgb_to_srgb8(
                    vux_math::oklch_to_linear_srgb_clamped(*c).unwrap(),
                );
                assert_eq!((back.r, back.g, back.b), (er, eg, eb), "#{id} failed full-sRGB round-trip");
            }
            other => panic!("Expected Color on #{id}, got {other:?}"),
        }
    }
    // Interior sRGB color (#3388CC) lies strictly inside the Operator B (L, C) slice (sdf < 0)
    let mid_sdf: f64 = sem_for_id(&s3, "c_mid")
        .attributes
        .get("data-vux-oklch-slice-sdf")
        .unwrap()
        .parse()
        .unwrap();
    assert!(mid_sdf < 0.0, "expected interior color #3388CC slice SDF < 0, got {mid_sdf}");

    // Invalid hex `#ZZZ` flags aria-invalid and falls back cleanly to #000000
    assert!(aria_for_id(&s3, "c_bad").states.invalid);
    assert_eq!(validate_html_color_hex("#ZZZ"), None);
    let bad_id = s3.dom.get_by_html_id("c_bad").unwrap().id;
    match s3.forms[&form_id].controls.get(&bad_id) {
        Some(FormControlValue::Color(c)) => assert!(c.l.abs() < 1e-12 && c.c.abs() < 1e-12),
        other => panic!("Expected fallback black color, got {other:?}"),
    }

    // Class 0 & Class 1A degrade cleanly to 3 analytical L/C/H slider capsules + thumbs (zero ColorSlice2D)
    for cls in [DisplayClass::Class0BrailleTty, DisplayClass::Class1AMono1Bit] {
        let sc = compile_html_to_scene_for_class(html, default_vp(), 0.0, cls).unwrap();
        assert_scene_all_finite(&sc);
        let cp = prims_for_id(&sc, "c_red");
        assert!(cp.iter().filter(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. })).count() == 3);
        assert!(cp.iter().filter(|p| matches!(p.geom, PrimitiveGeom::Sphere { .. })).count() == 3);
        assert!(!cp.iter().any(|p| matches!(p.geom, PrimitiveGeom::ColorSlice2D { .. })));
    }
}

// ============================================================================
// 9. Checkbox, Switch (`T-API-05`), and Radio Critically Damped Non-Negative Springs
// ============================================================================

#[test]
fn w4_checkbox_switch_and_radio_critically_damped_non_negative_kinematics() {
    let html = r#"
    <form>
      <input id="cb_on" type="checkbox" checked>
      <input id="cb_ind" type="checkbox" indeterminate>
      <input id="sw_on" type="checkbox" switch checked>
      <input id="sw_off" type="checkbox" switch>
      <input id="rad_on" type="radio" name="r" checked>
      <input id="rad_off" type="radio" name="r">
    </form>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.03).unwrap();
    assert_scene_all_finite(&scene);

    // Checkbox: beveled square tray + QuadBezier checkmark
    let cb_prims = prims_for_id(&scene, "cb_on");
    assert!(cb_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::ExtrudedRoundedRect { .. })));
    assert!(cb_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::QuadBezier(_))));
    assert_eq!(aria_for_id(&scene, "cb_on").role, "checkbox");
    assert_eq!(aria_for_id(&scene, "cb_on").states.checked, Some(true));

    // Indeterminate checkbox: dash Capsule
    assert!(prims_for_id(&scene, "cb_ind").iter().any(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. })));

    // Switch: pill Capsule track + Sphere sliding toggle + zeta >= 1.0 + ARIA role="switch"
    for (id, exp_chk) in [("sw_on", true), ("sw_off", false)] {
        let sw_prims = prims_for_id(&scene, id);
        assert!(sw_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. })));
        assert!(sw_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::Sphere { .. })));
        let nid = scene.dom.get_by_html_id(id).unwrap().id;
        assert!(scene.interactive_states[&nid.0].spring_params.zeta >= 1.0);
        assert_eq!(aria_for_id(&scene, id).role, "switch");
        assert_eq!(aria_for_id(&scene, id).states.checked, Some(exp_chk));
    }

    // Radio: outer Torus + inner non-negative Sphere when checked (only Torus when unchecked)
    let rad_on_p = prims_for_id(&scene, "rad_on");
    assert!(rad_on_p.iter().any(|p| matches!(p.geom, PrimitiveGeom::Torus { .. })));
    assert!(rad_on_p.iter().any(|p| matches!(p.geom, PrimitiveGeom::Sphere { radius, .. } if radius > 0.0)));
    let rad_off_p = prims_for_id(&scene, "rad_off");
    assert!(rad_off_p.iter().any(|p| matches!(p.geom, PrimitiveGeom::Torus { .. })));
    assert!(!rad_off_p.iter().any(|p| matches!(p.geom, PrimitiveGeom::Sphere { .. })));

    // Verify radio spring stays strictly non-negative across 200 samples in [0, 3s] (0->1 AND 1->0)
    let rad_id = scene.dom.get_by_html_id("rad_on").unwrap().id;
    let rp = scene.interactive_states[&rad_id.0].spring_params;
    assert!(rp.zeta >= 1.0, "Radio spring MUST be critically damped (zeta >= 1.0)");
    let times: Vec<f64> = (0..200).map(|i| (i as f64) * 0.015).collect();
    assert!(verify_non_negative_spring_envelope(&rp, &SpringState::new(Vec3::new(-1.0, 0.0, 0.0), Vec3::ZERO), 1.0, &times).unwrap());
    assert!(verify_non_negative_spring_envelope(&rp, &SpringState::new(Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO), 0.0, &times).unwrap());
}

// ============================================================================
// 10. <select> + <selectedcontent> Semantic Clone + Critically Damped Drawer + <optgroup> + <option>
// ============================================================================

#[test]
fn w4_select_selectedcontent_semantic_clone_and_critically_damped_dropdown() {
    let html = r#"
    <select id="sel" open>
      <button><selectedcontent id="sc"></selectedcontent></button>
      <optgroup id="og_dis" label="Disabled Group" disabled>
        <option id="opt_dis" value="d">Blocked Option</option>
      </optgroup>
      <optgroup id="og_ok" label="Active Group">
        <option id="opt_a" value="a">First</option>
        <option id="opt_b" value="b" selected><span class="badge">*</span> Second Choice</option>
      </optgroup>
    </select>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.06).unwrap();
    assert_scene_all_finite(&scene);

    // Critically damped drawer spring (zeta >= 1.0) & Top-Layer DynamicSlab emitted
    let sel_id = scene.dom.get_by_html_id("sel").unwrap().id;
    let sel_st = scene.interactive_states[&sel_id.0];
    assert!(sel_st.spring_params.zeta >= 1.0);
    assert!(sel_st.expanded);
    assert!(scene.dynamic_slabs.iter().any(|d| d.is_top_layer));
    assert!(!scene.top_layer_primitives.is_empty());
    // Drawer height must be strictly > 0 across all t >= 0
    let times: Vec<f64> = (0..100).map(|i| (i as f64) * 0.02).collect();
    assert!(verify_non_negative_spring_envelope(&sel_st.spring_params, &SpringState::new(Vec3::new(-1.0, 0.0, 0.0), Vec3::ZERO), 1.0, &times).unwrap());

    // <selectedcontent> performed true semantic clone of active <option> text & sub-elements!
    let sc_sem = sem_for_id(&scene, "sc");
    let opt_b_id = scene.dom.get_by_html_id("opt_b").unwrap().id;
    assert_eq!(sc_sem.text_content, "* Second Choice");
    assert_eq!(
        sc_sem.attributes.get("data-vux-cloned-option-id").map(String::as_str),
        Some(format!("{}", opt_b_id.0).as_str())
    );
    assert_eq!(
        sc_sem.attributes.get("data-vux-cloned-subtags").map(String::as_str),
        Some("span")
    );
    assert!(sc_sem.glyph_run_range.1 >= 1, "Cloned text must emit vux-font glyph run inside trigger");
    assert!(sc_sem.primitive_range.1 >= 1, "Cloned sub-element badge must emit local vector primitive");

    // <optgroup disabled> propagates disabled state to descendant <option>
    let opt_dis_id = scene.dom.get_by_html_id("opt_dis").unwrap().id;
    assert!(is_control_effectively_disabled(&scene.dom, opt_dis_id));
    assert!(scene.interactive_states[&opt_dis_id.0].disabled);
    assert!(!is_control_effectively_disabled(&scene.dom, opt_b_id));
}

// ============================================================================
// 11. <progress> Indeterminate PeriodicOscillator + <meter> Semantic OKLCH Bands
// ============================================================================

#[test]
fn w4_progress_indeterminate_periodic_oscillator_and_meter_semantic_oklch_bands() {
    let html = r#"
    <div>
      <progress id="p_ind"></progress>
      <progress id="p_zero_max" max="0" value="5"></progress>
      <progress id="p_det" value="30" max="100"></progress>
      <meter id="m_opt" min="0" max="100" low="30" high="70" optimum="90" value="85"></meter>
      <meter id="m_sub" min="0" max="100" low="30" high="70" optimum="90" value="50"></meter>
      <meter id="m_crit" min="0" max="100" low="30" high="70" optimum="90" value="15"></meter>
      <meter id="m_inv" min="10" max="5" value="7"></meter>
    </div>
    "#;

    let s_t0 = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    let s_t1 = compile_html_to_scene(html, default_vp(), 0.5).unwrap();
    let s_t_far = compile_html_to_scene(html, default_vp(), 10_000.0).unwrap();
    assert_scene_all_finite(&s_t0);
    assert_scene_all_finite(&s_t1);
    assert_scene_all_finite(&s_t_far);

    // Indeterminate progress: strictly finite spring settle time (NEVER zeta==0 infinite spring!)
    // and gliding oscillator capsule moves smoothly while staying inside track X bounds!
    let p_ind_id = s_t0.dom.get_by_html_id("p_ind").unwrap().id;
    let p_st = s_t0.interactive_states[&p_ind_id.0];
    assert!(p_st.spring_params.zeta >= 1.0);
    assert!(p_st.settle_time_sec.is_finite());

    let extract_cap_x = |scene: &SceneIr| -> (f64, f64) {
        prims_for_id(scene, "p_ind")
            .into_iter()
            .find_map(|p| match p.geom {
                PrimitiveGeom::Capsule { a, b, .. } => Some((a.x, b.x)),
                _ => None,
            })
            .expect("indeterminate oscillator capsule")
    };
    let (a0, b0) = extract_cap_x(&s_t0);
    let (a1, b1) = extract_cap_x(&s_t1);
    assert!((a0 - a1).abs() > 1.0, "PeriodicOscillator must advance capsule across time");
    let pbox = s_t0.layout_boxes[p_ind_id.as_usize()];
    assert!(a0 >= pbox.x && b0 <= pbox.right());
    assert!(a1 >= pbox.x && b1 <= pbox.right());

    // Meter semantic OKLCH bands: optimal (green) vs suboptimal (amber) vs critical (red)
    assert_eq!(classify_meter_band(85.0, 0.0, 100.0, 30.0, 70.0, 90.0), MeterBand::Optimal);
    assert_eq!(classify_meter_band(50.0, 0.0, 100.0, 30.0, 70.0, 90.0), MeterBand::Suboptimal);
    assert_eq!(classify_meter_band(15.0, 0.0, 100.0, 30.0, 70.0, 90.0), MeterBand::Critical);

    assert_eq!(sem_for_id(&s_t0, "m_opt").attributes["data-vux-meter-band"], "optimal");
    assert_eq!(sem_for_id(&s_t0, "m_sub").attributes["data-vux-meter-band"], "suboptimal");
    assert_eq!(sem_for_id(&s_t0, "m_crit").attributes["data-vux-meter-band"], "critical");

    // Verify emitted fill colors actually differ across the 3 OKLCH bands!
    let fill_color = |id: &str| -> vux_math::OklchColor {
        let prims = prims_for_id(&s_t0, id);
        match prims[1].material.fill {
            PaintStyle::Solid(c) => c,
            _ => panic!("expected solid fill on #{id}"),
        }
    };
    let c_opt = fill_color("m_opt");
    let c_sub = fill_color("m_sub");
    let c_crit = fill_color("m_crit");
    assert_ne!(c_opt.h, c_sub.h);
    assert_ne!(c_sub.h, c_crit.h);
    assert_ne!(c_opt.h, c_crit.h);
}

// ============================================================================
// 12. <textarea> Multi-Line Wrap + Resize Grip & <fieldset disabled> First-<legend> Exemption
// ============================================================================

#[test]
fn w4_textarea_multiline_wrap_resize_grip_and_fieldset_disabled_first_legend_exemption() {
    let html = r#"
    <form>
      <textarea id="ta" style="width: 140px; height: 96px;">Alpha line
Beta line
Gamma line</textarea>
      <fieldset id="fs_dis" disabled>
        <legend id="leg_first"><input id="in_first_leg" type="text" value="Editable"></legend>
        <input id="in_body" type="text" value="Disabled">
        <legend id="leg_second"><input id="in_second_leg" type="text" value="AlsoDisabled"></legend>
      </fieldset>
    </form>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    assert_scene_all_finite(&scene);

    // Textarea: >= 3 wrapped glyph runs stepping DOWNWARD in +Y UP (y0 > y1 > y2) + 3 resize grip capsules + caret
    let ta_id = scene.dom.get_by_html_id("ta").unwrap().id;
    let ta_runs: Vec<_> = scene.glyph_runs.iter().filter(|r| r.dom_node_id == ta_id.0).collect();
    assert_eq!(ta_runs.len(), 3, "Expected 3 wrapped lines in textarea");
    let y0 = ta_runs[0].transform.m[1][3];
    let y1 = ta_runs[1].transform.m[1][3];
    let y2 = ta_runs[2].transform.m[1][3];
    assert!(y0 > y1 && y1 > y2, "+Y UP multiline stepping violated: {y0}, {y1}, {y2}");
    let ta_caps = prims_for_id(&scene, "ta")
        .iter()
        .filter(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. }))
        .count();
    assert!(ta_caps >= 4, "Expected caret + 3 corner resize grip capsules, got {ta_caps}");

    // Fieldset notched border frame emitted (panel + perimeter border capsules)
    let fs_caps = prims_for_id(&scene, "fs_dis")
        .iter()
        .filter(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. }))
        .count();
    assert!(fs_caps >= 4, "Expected notched fieldset border capsules, got {fs_caps}");

    // WHATWG §4.10.16 exact disabled exemption:
    // - Control inside FIRST <legend> remains ENABLED
    // - Sibling control in <fieldset disabled> body is DISABLED
    // - Control inside SECOND <legend> is DISABLED
    let id_first = scene.dom.get_by_html_id("in_first_leg").unwrap().id;
    let id_body = scene.dom.get_by_html_id("in_body").unwrap().id;
    let id_second = scene.dom.get_by_html_id("in_second_leg").unwrap().id;

    assert!(!is_control_effectively_disabled(&scene.dom, id_first));
    assert!(!scene.interactive_states[&id_first.0].disabled);
    assert!(scene.focus_order.contains(&id_first));

    assert!(is_control_effectively_disabled(&scene.dom, id_body));
    assert!(scene.interactive_states[&id_body.0].disabled);
    assert_eq!(sem_for_id(&scene, "in_body").attributes.get("data-vux-disabled").map(String::as_str), Some("true"));

    assert!(is_control_effectively_disabled(&scene.dom, id_second));
    assert!(scene.interactive_states[&id_second.0].disabled);
}

// ============================================================================
// 13. Bit-Exact Determinism, All 5 Display Classes, & Degenerate Viewports
// ============================================================================

#[test]
fn w4_bit_exact_determinism_all_5_display_classes_and_degenerate_viewports() {
    let html = r##"
    <form>
      <fieldset>
        <legend>Determinism</legend>
        <input type="search" value="orbit">
        <input type="color" value="#22cc88">
        <input type="range" min="0" max="10" value="7">
        <input type="checkbox" switch checked>
        <input type="radio" checked>
        <input type="date" value="2026-11-27">
        <progress></progress>
        <meter value="0.6" low="0.2" high="0.8" optimum="0.9"></meter>
      </fieldset>
    </form>
    "##;

    // Bit-exact determinism across repeated compilations
    let s1 = compile_html_to_scene(html, default_vp(), 0.125).unwrap();
    let s2 = compile_html_to_scene(html, default_vp(), 0.125).unwrap();
    assert_eq!(s1.primitives, s2.primitives);
    assert_eq!(s1.top_layer_primitives, s2.top_layer_primitives);
    assert_eq!(s1.positioned_glyphs, s2.positioned_glyphs);
    assert_eq!(s1.glyph_runs, s2.glyph_runs);
    assert_eq!(s1.semantic_nodes, s2.semantic_nodes);
    assert_eq!(s1.forms, s2.forms);
    assert_eq!(s1.aria_tree.to_json(), s2.aria_tree.to_json());

    // All 5 DisplayClass tiers compile cleanly with finite outputs
    for cls in [
        DisplayClass::Class0BrailleTty,
        DisplayClass::Class1AMono1Bit,
        DisplayClass::Class1BRgbRaster,
        DisplayClass::Class2Vector,
        DisplayClass::Class3GpuSdf,
    ] {
        let sc = compile_html_to_scene_for_class(html, default_vp(), 0.125, cls).unwrap();
        assert_scene_all_finite(&sc);
    }

    // Degenerate & extreme-aspect viewports never panic or emit NaN
    for (w, h) in [(0, 0), (1, 1), (10_000, 1), (1, 10_000), (10_000, 2), (2, 10_000)] {
        let sc = compile_html_to_scene(html, Viewport::new(w, h, 1.0, 8), 0.1).unwrap();
        assert_scene_all_finite(&sc);
    }
}

// ============================================================================
// 14. Adversarial Constraint Validation, External Form Binding, Datalist & Classic Select
// ============================================================================

#[test]
fn w4_constraint_validation_external_form_binding_datalist_and_classic_select() {
    let html = r#"
    <form id="ext_form"></form>
    <div>
      <input id="remote_txt" form="ext_form" type="text" value="Line1
Line2">
      <input id="req_txt" type="text" required value="">
      <input id="req_cb" type="checkbox" required>
      <input id="req_file" type="file" required>
      <input id="date_lo" type="date" min="2026-06-01" max="2026-06-30" value="2026-05-31">
      <input id="date_hi" type="date" min="2026-06-01" max="2026-06-30" value="2026-07-01">
      <datalist id="dl_closed">
        <option value="Cube"></option>
        <option value="Prism"></option>
      </datalist>
      <datalist id="dl_open" open>
        <option value="Sphere"></option>
        <option value="Torus"></option>
      </datalist>
      <select id="sel_classic">
        <option value="d" disabled>DisabledFirst</option>
        <option value="e">EnabledSecond</option>
        <option value="f">Third</option>
      </select>
      <button id="btn_rich"><span id="btn_span">Rich</span></button>
      <output id="out_rich"><span id="out_span">99</span></output>
    </div>
    "#;

    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    assert_scene_all_finite(&scene);

    // External form="..." binds directly to #ext_form with newlines stripped
    let ext_id = scene.dom.get_by_html_id("ext_form").unwrap().id;
    let rem_id = scene.dom.get_by_html_id("remote_txt").unwrap().id;
    assert_eq!(
        scene.forms[&ext_id].controls.get(&rem_id),
        Some(&FormControlValue::Text(String::from("Line1Line2")))
    );

    // Constraint validation errors propagated to ARIA aria-invalid
    for id in ["req_txt", "req_cb", "req_file", "date_lo", "date_hi"] {
        assert!(aria_for_id(&scene, id).states.invalid, "Expected aria-invalid on #{id}");
    }

    // Datalist closed (0 primitives, metadata populated) vs open (Top-Layer popover emitted)
    assert!(prims_for_id(&scene, "dl_closed").is_empty());
    assert_eq!(
        sem_for_id(&scene, "dl_closed").attributes.get("data-vux-options").map(String::as_str),
        Some("Cube|Prism")
    );
    assert!(!prims_for_id(&scene, "dl_open").is_empty());

    // Classic <select> skips disabled first option and defaults to first enabled option ("EnabledSecond")
    assert_eq!(sem_for_id(&scene, "sel_classic").text_content, "EnabledSecond");

    // Rich <button> and <output> descend into child <span> cleanly
    assert!(scene.semantic_nodes.iter().any(|s| s.node_id == scene.dom.get_by_html_id("btn_span").unwrap().id));
    assert!(scene.semantic_nodes.iter().any(|s| s.node_id == scene.dom.get_by_html_id("out_span").unwrap().id));
}

// ============================================================================
// 15. Adversarial Extreme Element Box Dimensions (0x0, 1x1, 10000x2) Across All 15+22+1
// ============================================================================

#[test]
fn w4_extreme_element_box_dimensions_all_15_form_tags_and_22_inputs_zero_panic() {
    for style in [
        "width: 0px; height: 0px;",
        "width: 1px; height: 1px;",
        "width: 10px; height: 6px;",
        "width: 10000px; height: 2px;",
    ] {
        let mut html = format!(r#"<form style="{style}"><fieldset style="{style}"><legend style="{style}">L</legend>"#);
        for ty in InputType::ALL {
            let t = ty.attr_name();
            html.push_str(&format!(r#"<input type="{t}" value="2026-01-01" style="{style}">"#));
        }
        html.push_str(&format!(
            r#"<input type="checkbox" switch checked style="{style}">
               <label style="{style}">Lab</label>
               <button style="{style}">Btn</button>
               <select open style="{style}"><button><selectedcontent></selectedcontent></button><optgroup label="G"><option selected>Opt</option></optgroup></select>
               <datalist open style="{style}"><option value="A">A</option></datalist>
               <textarea style="{style}">Hi</textarea>
               <output style="{style}">1</output>
               <progress style="{style}"></progress>
               <meter value="0.5" style="{style}"></meter>
               </fieldset></form>"#
        ));

        let scene = compile_html_to_scene(&html, default_vp(), 0.25).unwrap();
        assert_scene_all_finite(&scene);
    }
}
