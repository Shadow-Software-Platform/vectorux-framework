//! Gate 2 Adversarial & Boundary Probes for `vux-genui` (`INV-SPLAT-01..04`).

use serde_json::json;
use vux_genui::{A2uiSurfaceRegistry, GenUiVerificationGate, VerificationGateResult};

fn build_surface_with_peak(
    peak_luma: f64,
    scrim: Option<[u8; 4]>,
    text_color: Option<[u8; 4]>,
    slice_plane: Option<[f64; 4]>,
    wireframe_budget: u32,
) -> A2uiSurfaceRegistry {
    let mut vp = json!({
        "id": "vp",
        "component": "SplatView",
        "sourceUri": "vuxs://probe.vuxs",
        "mode": "data_field_additive",
        "wireframe": true,
        "wireframeBudget": wireframe_budget,
        "maxSplats": 10000,
        "a11ySummary": "Peak luma contrast probe",
        "overlayChildren": ["lbl"],
        "peakLumaEstimate": peak_luma
    });
    if let Some(s) = scrim {
        vp["overlayScrimColor"] = json!(s);
    }
    if let Some(sp) = slice_plane {
        vp["slicePlane"] = json!(sp);
    }
    let mut lbl = json!({
        "id": "lbl",
        "component": "Text",
        "variant": "body",
        "text": "Probe overlay"
    });
    if let Some(tc) = text_color {
        lbl["color"] = json!(tc);
    }

    let env = json!({
        "version": "1.0",
        "messages": [
            { "type": "createSurface", "surfaceId": "s", "catalogId": "vectorux.standard.v1", "rootId": "root" },
            {
                "type": "updateComponents",
                "surfaceId": "s",
                "components": [
                    { "id": "root", "component": "Column", "children": ["vp"] },
                    vp,
                    lbl
                ]
            }
        ]
    });
    let mut reg = A2uiSurfaceRegistry::new();
    reg.apply_json(&env.to_string()).unwrap();
    reg
}

#[test]
fn inv_splat_03_rejects_unscrimmed_and_weakly_scrimmed_peak_luma_1_0() {
    let mut gate = GenUiVerificationGate::new();

    // 1. Un-scrimmed bright peak (peak_luma = 1.0) with light text -> MUST fail INV-SPLAT-03
    let reg_unscrimmed = build_surface_with_peak(1.0, None, None, None, 1024);
    match gate.verify_surface(reg_unscrimmed.surfaces.get("s").unwrap(), 800.0, 600.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind == "INV-SPLAT-03" && d.component_id == "lbl"),
                "expected INV-SPLAT-03 for peak_luma=1.0 without scrim, got {:?}",
                feedback.directives
            );
        }
        _ => panic!("un-scrimmed peak_luma=1.0 MUST be rejected"),
    }

    // 2. Weak semi-transparent scrim ([10, 10, 10, 100]) over peak_luma = 1.0 still fails WCAG 4.5:1
    let reg_weak = build_surface_with_peak(1.0, Some([10, 10, 10, 100]), None, None, 1024);
    match gate.verify_surface(reg_weak.surfaces.get("s").unwrap(), 800.0, 600.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind == "INV-SPLAT-03"),
                "expected INV-SPLAT-03 for weak scrim over peak_luma=1.0"
            );
        }
        _ => panic!("weak scrim over peak_luma=1.0 MUST be rejected"),
    }

    // 3. Out-of-range peak_luma = 1.25 rejected
    let reg_oob = build_surface_with_peak(1.25, Some([8, 12, 20, 235]), None, None, 1024);
    assert!(matches!(
        gate.verify_surface(reg_oob.surfaces.get("s").unwrap(), 800.0, 600.0),
        VerificationGateResult::Rejected { .. }
    ));

    // 4. Degenerate zero-normal slicePlane + excessive wireframeBudget rejected
    let reg_bad_plane = build_surface_with_peak(
        1.0,
        Some([8, 12, 20, 235]),
        None,
        Some([0.0, 0.0, 0.0, 1.0]),
        300_000,
    );
    match gate.verify_surface(reg_bad_plane.surfaces.get("s").unwrap(), 800.0, 600.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(feedback.directives.iter().any(|d| d.violation_kind == "INV-SPLAT-01"));
            assert!(feedback.directives.iter().any(|d| d.violation_kind == "INV-SPLAT-02"));
        }
        _ => panic!("expected INV-SPLAT-01 + INV-SPLAT-02 rejections"),
    }

    // 5. Repaired dark scrim ([8, 12, 20, 235]) over peak_luma = 1.0 passes cleanly
    let reg_ok = build_surface_with_peak(1.0, Some([8, 12, 20, 235]), None, None, 1024);
    assert!(matches!(
        gate.verify_surface(reg_ok.surfaces.get("s").unwrap(), 800.0, 600.0),
        VerificationGateResult::Approved { .. }
    ));
}
