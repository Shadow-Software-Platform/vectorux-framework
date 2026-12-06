#![cfg(all(feature = "f64", feature = "alloc"))]
#![forbid(unsafe_code)]
//! Deterministic verification suite for the 14-Spec Cross-Platform UI Library &
//! 13-Profile Multi-Hardware Simulator (`VUX-SPEC-07` Epic E15).

use vux_render::{
    HardwareProfileId, SimInputEvent, SimInputState, all_artifacts, all_atomics,
    all_hardware_profiles, all_templates, all_themes, all_ui_specs, apply_theme_to_graph,
    build_artifact_nodes, build_atomic_node, build_template_graph, decode_and_verify_png,
    export_flipper_c_source, find_spec, find_theme, simulate_hardware,
};

#[test]
fn library_inventory_counts_and_referential_integrity() {
    let specs = all_ui_specs();
    let themes = all_themes();
    let atomics = all_atomics();
    let artifacts = all_artifacts();
    let templates = all_templates();
    let profiles = all_hardware_profiles();

    assert_eq!(specs.len(), 14, "expected 14 normative UI specs");
    assert_eq!(themes.len(), 18, "expected 18 OKLCH themes");
    assert_eq!(atomics.len(), 64, "expected 64 atomic UI elements");
    assert_eq!(artifacts.len(), 48, "expected 48 composed UI artifacts");
    assert_eq!(templates.len(), 24, "expected 24 full templates");
    assert_eq!(profiles.len(), 13, "expected 13 hardware profiles");

    // Every theme must meet >= 4.5:1 WCAG AA contrast ratio and reference a valid spec.
    for th in themes {
        assert!(find_spec(th.spec_id).is_some(), "theme {} invalid spec", th.id);
        let ratio = th.min_wcag_ratio();
        assert!(
            ratio >= 4.5,
            "theme {} WCAG contrast {:.2} < 4.5:1",
            th.id,
            ratio
        );
    }

    // Every atomic and artifact references a valid spec and constructs finite nodes.
    let base_theme = &themes[0];
    for (idx, a) in atomics.iter().enumerate() {
        assert!(find_spec(a.spec_id).is_some(), "atomic {} invalid spec", a.id);
        let node = build_atomic_node(a, base_theme, (idx + 1) as u32, 0.0, 0.0, 0.0);
        assert_eq!(node.id, (idx + 1) as u32);
    }
    for (idx, art) in artifacts.iter().enumerate() {
        assert!(find_spec(art.spec_id).is_some(), "artifact {} invalid spec", art.id);
        let nodes = build_artifact_nodes(art, base_theme, (idx * 10 + 1) as u32, 0.0, 0.0, 0.0);
        assert!(nodes.len() >= 2, "artifact {} must emit >= 2 nodes", art.id);
    }
}

#[test]
fn all_24_templates_validate_roundtrip_and_are_deterministic() {
    for tpl in all_templates() {
        assert!(find_spec(tpl.spec_id).is_some());
        assert!(find_theme(tpl.theme_id).is_some());

        let g1 = build_template_graph(tpl.id).expect("template 1st build");
        let g2 = build_template_graph(tpl.id).expect("template 2nd build");
        let sha1 = g1.sha256().expect("sha1");
        let sha2 = g2.sha256().expect("sha2");
        assert_eq!(sha1, sha2, "template {} non-deterministic SHA-256", tpl.id);

        let canonical = g1.to_canonical_json().expect("canonical json");
        let reparsed = vux_render::VuxScreenGraph::from_canonical_json(&canonical)
            .expect("round-trip canonical parse");
        assert_eq!(reparsed.sha256().expect("reparse sha"), sha1);

        // Apply alternate theme and confirm valid graph mutation
        let mut themed = g1.clone();
        apply_theme_to_graph(&mut themed, find_theme("lcars-red-alert").unwrap());
        themed.validate().expect("themed graph must stay valid");
    }
}

#[test]
fn multi_hardware_simulator_runs_all_13_profiles_with_zero_zbuffer() {
    let lcars = build_template_graph("lcars-bridge-ops").unwrap();
    let flipper_tpl = build_template_graph("flipper-zero-launcher").unwrap();

    for &hw in &HardwareProfileId::ALL {
        let src = if hw == HardwareProfileId::FlipperZero {
            &flipper_tpl
        } else {
            &lcars
        };
        let res1 = simulate_hardware(src, hw, SimInputState::default())
            .unwrap_or_else(|e| panic!("sim {:?} failed: {:?}", hw, e));
        let res2 = simulate_hardware(src, hw, SimInputState::default()).unwrap();

        assert_eq!(res1.z_buffer_bytes, 0, "DIR-01 violated on {:?}", hw);
        assert_eq!(res1.preview_sha256, res2.preview_sha256, "non-deterministic PNG on {:?}", hw);
        assert_eq!(res1.native_payload_sha256, res2.native_payload_sha256);

        let (pw, ph, rgba) =
            decode_and_verify_png(&res1.preview_png_bytes).expect("valid RFC 2083 PNG");
        assert_eq!(pw, res1.profile.preview_w);
        assert_eq!(ph, res1.profile.preview_h);
        assert_eq!(rgba.len(), (pw * ph * 4) as usize);

        if hw == HardwareProfileId::FlipperZero {
            // Exact PBM P4 header + 1024 B VRAM = 1034 B
            assert_eq!(res1.native_payload_ext, "pbm");
            assert_eq!(res1.native_payload_bytes.len(), 1034);
            assert!(res1.flash_estimate_bytes <= 32_768);
        }
        if hw == HardwareProfileId::BrailleTty {
            assert_eq!(res1.native_payload_ext, "txt");
            assert!(res1.native_payload_bytes.len() <= 8_192);
        }
        if hw == HardwareProfileId::HpglPlotter {
            let hpgl = core::str::from_utf8(&res1.native_payload_bytes).unwrap();
            assert!(hpgl.starts_with("IN;"));
        }
    }
}

#[test]
fn flipper_interactive_dpad_and_c_export_work_deterministically() {
    let g = build_template_graph("flipper-zero-launcher").unwrap();
    let mut st = SimInputState::default();
    let r0 = simulate_hardware(&g, HardwareProfileId::FlipperZero, st).unwrap();

    st.apply_event(SimInputEvent::Down, r0.focus_order.len(), g.state_machine.states.len());
    let r1 = simulate_hardware(&g, HardwareProfileId::FlipperZero, st).unwrap();
    assert_ne!(r0.preview_sha256, r1.preview_sha256, "D-Pad Down must update Flipper focus frame");

    st.apply_event(SimInputEvent::Ok, r0.focus_order.len(), g.state_machine.states.len());
    assert_eq!(st.state_id, 1, "OK must transition state machine");

    st.apply_event(SimInputEvent::ToggleWireframe, r0.focus_order.len(), g.state_machine.states.len());
    let rw = simulate_hardware(&g, HardwareProfileId::FlipperZero, st).unwrap();
    assert!(rw.wireframe);
    assert_ne!(rw.preview_sha256, r1.preview_sha256);

    let c_src = export_flipper_c_source(&g, "vux_launcher").expect("export flipper c");
    assert!(c_src.contains("#include <furi.h>"));
    assert!(c_src.contains("VUX_FRAMES[VUX_STATE_COUNT][1024]"));
    assert!(c_src.contains("int32_t vux_launcher_app(void* p)"));
}

#[test]
fn adversarial_negative_controls_sanitization_and_bounds() {
    // 1. Unknown IDs fail cleanly without panic
    assert!(build_template_graph("nonexistent-template-xyz").is_err());
    assert!(find_spec("nonexistent-spec-xyz").is_none());
    assert!(find_theme("nonexistent-theme-xyz").is_none());
    assert!(HardwareProfileId::parse("toaster-9000").is_none());

    let mut g = build_template_graph("flipper-zero-launcher").unwrap();

    // 2. Non-finite simulation time_s (NaN / Inf) is strictly rejected (BUG-ADV-UE-02)
    let bad_nan = SimInputState { time_s: f64::NAN, ..SimInputState::default() };
    let bad_inf = SimInputState { time_s: f64::INFINITY, ..SimInputState::default() };
    assert!(simulate_hardware(&g, HardwareProfileId::FlipperZero, bad_nan).is_err());
    assert!(simulate_hardware(&g, HardwareProfileId::FlipperZero, bad_inf).is_err());

    // 3. Out-of-range state_id & focus_index wrap/clamp safely without panic
    let extreme_in = SimInputState {
        state_id: 255,
        focus_index: 999_999,
        time_s: 0.0,
        wireframe: false,
    };
    let ok_res = simulate_hardware(&g, HardwareProfileId::FlipperZero, extreme_in)
        .expect("extreme state/focus must clamp safely");
    assert_eq!(ok_res.state_id, 0);
    assert_eq!(ok_res.z_buffer_bytes, 0);

    // 4. C identifier leading digit & block-comment breakout sanitization (BUG-ADV-UE-01)
    g.title = "Evil */ int pwn(); /* Title\nInjected".to_string();
    let c_digit = export_flipper_c_source(&g, "42-bad;name()").expect("sanitized export");
    assert!(c_digit.contains("int32_t vux_42_bad_name___app(void* p)"));
    assert!(!c_digit.contains("Evil */ int pwn()"));

    // 5. All 13 hardware profiles stay strictly within Flash budget and 0 B Z-buffer
    for &hw in &HardwareProfileId::ALL {
        let res = simulate_hardware(&g, hw, SimInputState::default()).unwrap();
        assert_eq!(res.z_buffer_bytes, 0);
        assert!(
            res.flash_estimate_bytes <= res.profile.flash_budget_bytes,
            "{:?} flash {} > budget {}",
            hw,
            res.flash_estimate_bytes,
            res.profile.flash_budget_bytes
        );
    }
}
