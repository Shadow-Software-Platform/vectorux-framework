use serde_json::json;
use vux_genui::{
    A2uiSurfaceRegistry, AguiStreamSession, GenUiVerificationGate, VerificationGateResult,
    export_a2ui_json_schema,
};
use vux_runtime::{SplatSourceRef, UiNodeKind};

fn build_registry_from_envelope(env: serde_json::Value) -> A2uiSurfaceRegistry {
    let mut reg = A2uiSurfaceRegistry::new();
    reg.apply_json(&env.to_string())
        .expect("valid A2UI envelope");
    reg
}

fn valid_splat_envelope(scrim: Option<[u8; 4]>, summary: &str, max_splats: u32) -> serde_json::Value {
    let mut splat_comp = json!({
        "id": "splat_vp",
        "component": "SplatView",
        "sourceUri": "vuxs://telemetry.vuxs",
        "inlineSplats3d": [
            {
                "center": [0.0, 0.2, 0.0],
                "scale": [0.25, 0.15, 0.20],
                "rotQuat": [1.0, 0.0, 0.0, 0.0],
                "opacity": 0.9,
                "color": [0.72, 0.14, 240.0, 1.0]
            }
        ],
        "mode": "radiance_3d",
        "wireframe": true,
        "wireframeBudget": 64,
        "maxSplats": max_splats,
        "camera": {
            "eye": [0.0, 1.0, 4.0],
            "target": [0.0, 0.0, 0.0],
            "up": [0.0, 1.0, 0.0],
            "fovYRad": core::f64::consts::FRAC_PI_4,
            "zNear": 0.1,
            "zFar": 100.0,
            "orthographic": false
        },
        "a11ySummary": summary,
        "overlayChildren": ["hud_label"],
        "peakLumaEstimate": 0.95
    });
    if let Some(s) = scrim {
        splat_comp["overlayScrimColor"] = json!(s);
    }

    json!({
        "version": "1.0",
        "messages": [
            {
                "type": "createSurface",
                "surfaceId": "splat-surf",
                "catalogId": "vectorux.standard.v1",
                "rootId": "root"
            },
            {
                "type": "updateComponents",
                "surfaceId": "splat-surf",
                "components": [
                    {
                        "id": "root",
                        "component": "Column",
                        "gap": 12.0,
                        "children": ["splat_vp"]
                    },
                    splat_comp,
                    {
                        "id": "hud_label",
                        "component": "Text",
                        "variant": "body",
                        "text": "Cluster A: 99.4% density"
                    }
                ]
            }
        ]
    })
}

#[test]
fn positive_splat_view_passes_gate_and_lowers_overlay_children() {
    let env = valid_splat_envelope(
        Some([8, 12, 20, 230]),
        "3D Gaussian splat of turbine thermal plume with 1 primary cluster",
        50_000,
    );
    let reg = build_registry_from_envelope(env);
    let surf = reg.surfaces.get("splat-surf").unwrap();
    let mut gate = GenUiVerificationGate::new();

    match gate.verify_surface(surf, 1280.0, 720.0) {
        VerificationGateResult::Approved {
            tree,
            receipt,
            audit,
            ..
        } => {
            assert!(audit.passed);
            assert!(receipt.a11y_node_count >= 2);
            let vp_node = tree
                .nodes
                .values()
                .find(|n| n.key == "splat_vp")
                .expect("splat_vp UiNode");
            assert!(matches!(vp_node.kind, UiNodeKind::SplatViewport { .. }));
            assert_eq!(vp_node.children.len(), 1);
            let child = tree.get(vp_node.children[0]).expect("overlay child");
            assert_eq!(child.key, "hud_label");
        }
        VerificationGateResult::Rejected { feedback, .. } => {
            panic!("expected approval, got rejection: {}", feedback.repair_prompt);
        }
        VerificationGateResult::InvalidSurface(e) => {
            panic!("invalid surface: {e:?}");
        }
    }
}

#[test]
fn inv_splat_01_rejects_bad_geometry_and_passes_when_repaired() {
    let mut gate = GenUiVerificationGate::new();

    // 1. Non-unit quaternion
    let mut env = valid_splat_envelope(Some([8, 12, 20, 230]), "Valid summary", 1000);
    env["messages"][1]["components"][1]["inlineSplats3d"][0]["rotQuat"] = json!([2.0, 0.0, 0.0, 0.0]);
    let reg = build_registry_from_envelope(env.clone());
    match gate.verify_surface(reg.surfaces.get("splat-surf").unwrap(), 1280.0, 720.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind == "INV-SPLAT-01" && d.component_id == "splat_vp"),
                "expected INV-SPLAT-01 for bad quat, got {:?}",
                feedback.directives
            );
        }
        other => panic!("expected rejection, got {:?}", matches!(other, VerificationGateResult::Approved { .. })),
    }

    // 2. Non-positive scale
    let mut env_scale = valid_splat_envelope(Some([8, 12, 20, 230]), "Valid summary", 1000);
    env_scale["messages"][1]["components"][1]["inlineSplats3d"][0]["scale"] = json!([0.0, 0.2, 0.2]);
    let reg_s = build_registry_from_envelope(env_scale);
    match gate.verify_surface(reg_s.surfaces.get("splat-surf").unwrap(), 1280.0, 720.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback.directives.iter().any(|d| d.violation_kind == "INV-SPLAT-01")
            );
        }
        _ => panic!("expected INV-SPLAT-01 rejection for zero scale"),
    }

    // 3. Invalid 2D SPD covariance (det <= 0)
    let env_2d = json!({
        "version": "1.0",
        "messages": [
            { "type": "createSurface", "surfaceId": "s2d", "catalogId": "vectorux.standard.v1", "rootId": "r" },
            {
                "type": "updateComponents",
                "surfaceId": "s2d",
                "components": [{
                    "id": "r",
                    "component": "SplatView",
                    "inlineSplats2d": [{
                        "center": [0.5, 0.5],
                        "cov2d": [1.0, 2.0, 1.0],
                        "opacity": 0.8
                    }],
                    "a11ySummary": "2D Gaussian panel"
                }]
            }
        ]
    });
    let reg_2d = build_registry_from_envelope(env_2d);
    match gate.verify_surface(reg_2d.surfaces.get("s2d").unwrap(), 1280.0, 720.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback.directives.iter().any(|d| d.violation_kind == "INV-SPLAT-01")
            );
        }
        _ => panic!("expected INV-SPLAT-01 rejection for non-SPD 2D cov"),
    }

    // 4. Degenerate slicePlane [0, 0, 0, 1] -> INV-SPLAT-01 rejection
    let mut env_sp = valid_splat_envelope(Some([8, 12, 20, 230]), "Valid summary", 1000);
    env_sp["messages"][1]["components"][1]["slicePlane"] = json!([0.0, 0.0, 0.0, 1.0]);
    let reg_sp = build_registry_from_envelope(env_sp);
    match gate.verify_surface(reg_sp.surfaces.get("splat-surf").unwrap(), 1280.0, 720.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind == "INV-SPLAT-01" && d.detail.contains("slicePlane")),
                "expected INV-SPLAT-01 for degenerate slicePlane, got {:?}",
                feedback.directives
            );
        }
        _ => panic!("expected INV-SPLAT-01 rejection for degenerate slicePlane"),
    }

    // 5. Repair quaternion + valid slicePlane -> approved
    env["messages"][1]["components"][1]["inlineSplats3d"][0]["rotQuat"] = json!([1.0, 0.0, 0.0, 0.0]);
    env["messages"][1]["components"][1]["slicePlane"] = json!([0.0, 1.0, 0.0, 0.0]);
    let reg_ok = build_registry_from_envelope(env);
    assert!(matches!(
        gate.verify_surface(reg_ok.surfaces.get("splat-surf").unwrap(), 1280.0, 720.0),
        VerificationGateResult::Approved { .. }
    ));
}

#[test]
fn inv_splat_02_enforces_class3_and_inline_a2ui_caps() {
    let mut gate = GenUiVerificationGate::new();

    // 1. Class 3 count > 2_000_000 / > 256 MiB
    let env_big = valid_splat_envelope(Some([8, 12, 20, 230]), "Dense scene", 2_500_000);
    let reg_big = build_registry_from_envelope(env_big);
    match gate.verify_surface(reg_big.surfaces.get("splat-surf").unwrap(), 1280.0, 720.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind == "INV-SPLAT-02"),
                "expected INV-SPLAT-02, got {:?}",
                feedback.directives
            );
        }
        _ => panic!("expected INV-SPLAT-02 rejection"),
    }

    // 2. Inline splat count > 4_096
    let mut inline_many = Vec::with_capacity(4_097);
    for i in 0..4_097 {
        inline_many.push(json!({
            "center": [(i % 64) as f64 * 0.01, 0.0, 0.0],
            "scale": [0.05, 0.05, 0.05],
            "rotQuat": [1.0, 0.0, 0.0, 0.0],
            "opacity": 0.5,
            "color": [0.6, 0.1, 200.0, 1.0]
        }));
    }
    let mut env_inline = valid_splat_envelope(Some([8, 12, 20, 230]), "Too many inline", 5_000);
    env_inline["messages"][1]["components"][1]["inlineSplats3d"] = json!(inline_many);
    let reg_inline = build_registry_from_envelope(env_inline);
    match gate.verify_surface(reg_inline.surfaces.get("splat-surf").unwrap(), 1280.0, 720.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind == "INV-SPLAT-02" && d.detail.contains("4096"))
            );
        }
        _ => panic!("expected inline INV-SPLAT-02 rejection"),
    }
}

#[test]
fn inv_splat_03_and_04_enforce_overlay_wcag_and_a11y_summary() {
    let mut gate = GenUiVerificationGate::new();

    // Missing scrim over bright splat peak_luma=0.95 -> INV-SPLAT-03 rejection
    let env_low_contrast = valid_splat_envelope(None, "Bright plume scene", 10_000);
    let reg_lc = build_registry_from_envelope(env_low_contrast);
    match gate.verify_surface(reg_lc.surfaces.get("splat-surf").unwrap(), 1280.0, 720.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind == "INV-SPLAT-03" && d.component_id == "hud_label"),
                "expected INV-SPLAT-03 on hud_label, got {:?}",
                feedback.directives
            );
        }
        _ => panic!("expected INV-SPLAT-03 rejection when scrim omitted over peak_luma=0.95"),
    }

    // Empty a11ySummary -> INV-SPLAT-04 rejection
    let env_no_a11y = valid_splat_envelope(Some([8, 12, 20, 230]), "   ", 10_000);
    let reg_na = build_registry_from_envelope(env_no_a11y);
    match gate.verify_surface(reg_na.surfaces.get("splat-surf").unwrap(), 1280.0, 720.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind == "INV-SPLAT-04" && d.component_id == "splat_vp")
            );
        }
        _ => panic!("expected INV-SPLAT-04 rejection"),
    }
}

#[test]
fn mcp_schema_includes_strict_splat_view_and_agui_state_delta_patches_splats() {
    let schema = export_a2ui_json_schema();
    let comp_enum = schema["$defs"]["component"]["properties"]["component"]["enum"]
        .as_array()
        .expect("component enum");
    assert!(
        comp_enum.iter().any(|v| v == "SplatView"),
        "schema enum missing SplatView"
    );
    let variants = schema["$defs"]["component"]["oneOf"]
        .as_array()
        .expect("oneOf variants");
    let splat_schema = variants
        .iter()
        .find(|v| v["properties"]["component"]["const"] == "SplatView")
        .expect("SplatView schema variant");
    assert_eq!(splat_schema["additionalProperties"], json!(false));

    // Stream AG-UI create + STATE_DELTA JSON-Patch on `/splats/...` camera & filter pointers
    let mut sess = AguiStreamSession::new();
    let create_msg = valid_splat_envelope(Some([8, 12, 20, 230]), "Telemetry cloud", 10_000);
    let env: vux_genui::A2uiEnvelope = serde_json::from_value(create_msg).expect("envelope");
    for msg in env.messages {
        sess.apply_a2ui_message(msg).expect("apply initial message");
    }

    let sse = concat!(
        "data: {\"type\":\"STATE_SNAPSHOT\",\"surfaceId\":\"splat-surf\",\"snapshot\":{\"splats\":{\"splat_vp\":{\"camera\":{\"eye\":[0.0,1.0,4.0],\"target\":[0.0,0.0,0.0],\"up\":[0.0,1.0,0.0],\"fovYRad\":0.785398,\"zNear\":0.1,\"zFar\":100.0,\"orthographic\":false},\"filter\":{\"slicePlane\":[0.0,1.0,0.0,0.0]},\"maxSplats\":10000}}}}\n\n",
        "data: {\"type\":\"STATE_DELTA\",\"surfaceId\":\"splat-surf\",\"delta\":[{\"op\":\"replace\",\"path\":\"/splats/splat_vp/camera/eye\",\"value\":[3.5,2.0,6.0]},{\"op\":\"replace\",\"path\":\"/splats/splat_vp/filter/slicePlane\",\"value\":[1.0,0.0,0.0,-0.5]},{\"op\":\"replace\",\"path\":\"/splats/splat_vp/maxSplats\",\"value\":25000}]}\n\n"
    );
    let events = sess.push_chunk(sse).expect("stream SSE chunks");
    assert_eq!(events, 2);

    let surf = sess.registry().surfaces.get("splat-surf").unwrap();
    let tree = surf.to_ui_tree().expect("lower after STATE_DELTA");
    let vp = tree.nodes.values().find(|n| n.key == "splat_vp").unwrap();
    match &vp.kind {
        UiNodeKind::SplatViewport {
            camera,
            max_splats,
            slice_plane,
            source,
            ..
        } => {
            assert_eq!(camera.eye, [3.5, 2.0, 6.0]);
            assert_eq!(*max_splats, 25_000);
            assert_eq!(*slice_plane, Some([1.0, 0.0, 0.0, -0.5]));
            assert!(matches!(source, SplatSourceRef::Procedural(_)));
        }
        other => panic!("expected SplatViewport, got {other:?}"),
    }
}
