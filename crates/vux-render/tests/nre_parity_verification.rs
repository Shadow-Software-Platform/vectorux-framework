//! Comprehensive verification & adversarial suite for `vux_render::nre`
//! (`VUX-SPEC-06` §4.1–§4.3, Epic E11 Stories E11.1–E11.3).

use vux_font::{FontStyle, OverflowPolicy};
use vux_math::{ConformanceTier, DiffuminationParams, EffectiveDisplay, MotionProfile, ParallaxParams};
use vux_render::{
    LayoutDiagCode, NreDocument, NreEngine, NreNode, NreNodeKind, PaddingRect,
    PerceptualSceneConfig, WidthSpec, render_nre_document_with_svg_peer,
};

#[test]
fn e11_1_hpanels_non_overlap_theorem_and_full_diagnostic_registry() {
    let cfg = PerceptualSceneConfig::default();

    // 1. Non-overlapping HPanels (Theorem A.4.5): x_{i+1} == x_i + w_i + g, plus L-1009 override warn.
    let mut root = NreNode::container("root", NreNodeKind::HPanels);
    root.padding = PaddingRect::uniform(20.0);
    root.gap = 12.0;
    root.hpanel_weights = vec![WidthSpec::Fraction(1.0), WidthSpec::Fraction(2.0), WidthSpec::Fraction(1.0)];

    let mut p1 = NreNode::panel("left");
    p1.text = Some(String::from("DELTA header very long title that must truncate deterministically"));
    p1.width_spec = WidthSpec::Fixed(999.0); // triggers L-1009 warn and is ignored by hpanels
    p1.role = String::from("region");
    p1.name = String::from("Left Panel");

    let mut p2 = NreNode::panel("center");
    p2.z = 50.0; // deeper than p1 (z=0), sorted AFTER p1 in <_paint? wait: higher z -> painted later!
    p2.text = Some(String::from("Center Workspace Content"));
    p2.role = String::from("main");
    p2.name = String::from("Center");

    let mut p3 = NreNode::panel("right");
    p3.z = -10.0; // lower z -> sorted BEFORE root/p1/p2 in <_paint (R-06)!
    p3.text = Some(String::from("Inspector"));
    p3.role = String::from("complementary");

    root.children = vec![p1, p2, p3];
    let doc = NreDocument {
        root,
        font_style: FontStyle::default(),
    };

    let snap = NreEngine::evaluate_document(&doc, &cfg, 100.0, -50.0).unwrap();
    assert!(!snap.has_errors());
    assert!(snap.diagnostics.iter().any(|d| d.code == LayoutDiagCode::PanelWidthOverridden && d.node_id == "left"));

    // Verify painter stable-sort order (<_paint, R-06): z=-10 ("right"), then z=0 ("root","left"), then z=50 ("center").
    let order: Vec<&str> = snap.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(order, vec!["right", "root", "left", "center"]);

    // Verify Theorem A.4.5 exact adjacency & disjoint open X-intervals across left/center/right!
    let b_left = snap.nodes.iter().find(|n| n.id == "left").unwrap().bbox;
    let b_center = snap.nodes.iter().find(|n| n.id == "center").unwrap().bbox;
    let b_right = snap.nodes.iter().find(|n| n.id == "right").unwrap().bbox;
    assert!((b_center.x - (b_left.right() + 12.0)).abs() < 1.0e-9);
    assert!((b_right.x - (b_center.right() + 12.0)).abs() < 1.0e-9);
    assert!(b_left.non_overlapping_x(&b_center, 1.0e-9));
    assert!(b_center.non_overlapping_x(&b_right, 1.0e-9));

    // 2. L-0001 duplicate element id error.
    let mut dup_root = NreNode::container("dup", NreNodeKind::VStack);
    dup_root.children = vec![NreNode::panel("dup")];
    let err = NreEngine::evaluate_document(&NreDocument { root: dup_root, font_style: FontStyle::default() }, &cfg, 0.0, 0.0).unwrap_err();
    assert_eq!(err.code, LayoutDiagCode::DuplicateId);

    // 3. L-1003 child of hpanels is not a panel.
    let mut bad_hp = NreNode::container("hp", NreNodeKind::HPanels);
    bad_hp.children = vec![NreNode::container("not-a-panel", NreNodeKind::VStack)];
    let err = NreEngine::evaluate_document(&NreDocument { root: bad_hp, font_style: FontStyle::default() }, &cfg, 0.0, 0.0).unwrap_err();
    assert_eq!(err.code, LayoutDiagCode::HPanelsChildNotPanel);

    // 4. L-1004 container too narrow (A.4.3: W_avail < 0).
    let mut narrow_hp = NreNode::container("narrow", NreNodeKind::HPanels);
    narrow_hp.gap = 800.0;
    narrow_hp.children = vec![NreNode::panel("a"), NreNode::panel("b"), NreNode::panel("c")];
    let err = NreEngine::evaluate_document(&NreDocument { root: narrow_hp, font_style: FontStyle::default() }, &cfg, 0.0, 0.0).unwrap_err();
    assert_eq!(err.code, LayoutDiagCode::ContainerTooNarrow);

    // 5. L-1005 content-fill cycle detection (A -> B -> A).
    let mut cyc = NreNode::container("scene", NreNodeKind::Scene);
    let mut a = NreNode::panel("node-a");
    a.size_depends_on = vec![String::from("node-b")];
    let mut b = NreNode::panel("node-b");
    b.size_depends_on = vec![String::from("node-a")];
    cyc.children = vec![a, b];
    let err = NreEngine::evaluate_document(&NreDocument { root: cyc, font_style: FontStyle::default() }, &cfg, 0.0, 0.0).unwrap_err();
    assert_eq!(err.code, LayoutDiagCode::ContentFillCycle);

    // 6. L-1006 hstack over-committed.
    let mut hs = NreNode::container("hs", NreNodeKind::HStack);
    hs.gap = 20.0;
    let mut c1 = NreNode::panel("c1");
    c1.width_spec = WidthSpec::Fixed(700.0);
    let mut c2 = NreNode::panel("c2");
    c2.width_spec = WidthSpec::Fixed(700.0);
    hs.children = vec![c1, c2];
    let err = NreEngine::evaluate_document(&NreDocument { root: hs, font_style: FontStyle::default() }, &cfg, 0.0, 0.0).unwrap_err();
    assert_eq!(err.code, LayoutDiagCode::HStackOverCommitted);

    // 7. L-1002 overflow:error text does not fit.
    let mut err_p = NreNode::panel("tight");
    err_p.padding = PaddingRect::uniform(630.0); // leaves only 20 ED-units width on 1280 screen
    err_p.overflow = OverflowPolicy::Error;
    err_p.text = Some(String::from("This text definitely overflows 20 ED units"));
    let err = NreEngine::evaluate_document(&NreDocument { root: err_p, font_style: FontStyle::default() }, &cfg, 0.0, 0.0).unwrap_err();
    assert_eq!(err.code, LayoutDiagCode::TextDoesNotFit);

    // 8. L-4001 non-finite z breaks painter total order.
    let mut nan_p = NreNode::panel("nan-z");
    nan_p.z = f64::NAN;
    let err = NreEngine::evaluate_document(&NreDocument { root: nan_p, font_style: FontStyle::default() }, &cfg, 0.0, 0.0).unwrap_err();
    assert_eq!(err.code, LayoutDiagCode::PaintOrderNotTotal);
}

#[test]
fn e11_1_r09_overflow_clip_intersects_child_bbox_and_emits_l1008() {
    let cfg = PerceptualSceneConfig::default();

    let mut parent = NreNode::panel("clip-host");
    parent.overflow = OverflowPolicy::Clip;
    parent.padding = PaddingRect::uniform(40.0); // content rect: x=40..1240, y=40..760

    let mut child = NreNode::panel("oversized-child");
    child.local_offset = (1000.0, 0.0);
    child.width_spec = WidthSpec::Fixed(500.0); // extends to x=1540 > 1240!
    child.explicit_height = Some(200.0);
    parent.children = vec![child];

    let doc = NreDocument {
        root: parent,
        font_style: FontStyle::default(),
    };
    let snap = NreEngine::evaluate_document(&doc, &cfg, 0.0, 0.0).unwrap();

    // L-1008 emitted AND INV-CONTAIN holds strictly on rendered bbox!
    assert!(snap.diagnostics.iter().any(|d| d.code == LayoutDiagCode::ClippedOverflow && d.node_id == "oversized-child"));
    let host_content = snap.nodes.iter().find(|n| n.id == "clip-host").unwrap().bbox.inset(PaddingRect::uniform(40.0));
    let child_snap = snap.nodes.iter().find(|n| n.id == "oversized-child").unwrap();
    assert!(child_snap.pre_clip_bbox.right() > host_content.right());
    assert!(child_snap.bbox.contained_in(&host_content, 1.0e-9));
    assert!((child_snap.bbox.w - 200.0).abs() < 1.0e-9);
}

#[test]
fn e11_3_nre_and_svg_renderer_peer_produce_byte_identical_sha256_and_preserve_r14() {
    let cfg = PerceptualSceneConfig {
        conformance_tier: ConformanceTier::Certified,
        ed: EffectiveDisplay::desktop(MotionProfile::Full),
        diffumination: DiffuminationParams {
            focus_z: 0.0,
            depth_extent: 100.0,
            slider_t: 0.56,
        },
        parallax: ParallaxParams::default(),
        ua_prefers_reduced: false,
        motion_override: None,
    };

    let mut root = NreNode::container("root-grid", NreNodeKind::Grid);
    root.grid_cols = 2;
    root.gap = 16.0;
    root.padding = PaddingRect::uniform(24.0);

    let mut far_node = NreNode::panel("far-accessible");
    far_node.z = 120.0; // beyond D=100 => alpha_air ~= 0.15 (< 0.5!), triggers L-3002
    far_node.role = String::from("button");
    far_node.name = String::from("Deep Action");
    far_node.aria_hidden = false; // R-14: MUST stay false despite alpha_air = 0.150!
    far_node.text = Some(String::from("Deep Accessible Button Label Exceeding Narrow Cell Width Quickly"));

    let mut hidden_decor = NreNode::panel("explicit-decor");
    hidden_decor.z = 0.0;
    hidden_decor.role = String::from("presentation");
    hidden_decor.aria_hidden = true; // explicit author intent preserved

    root.children = vec![far_node, hidden_decor];
    let doc = NreDocument {
        root,
        font_style: FontStyle::default(),
    };

    let nre1 = NreEngine::evaluate_document(&doc, &cfg, 200.0, -100.0).unwrap();
    let nre2 = NreEngine::evaluate_document(&doc, &cfg, 200.0, -100.0).unwrap();
    let peer = render_nre_document_with_svg_peer(&doc, &cfg, 200.0, -100.0).unwrap();

    // P1 Determinism + P6 Numerical NRE/Renderer bit-parity!
    assert_eq!(nre1.sha256, nre2.sha256);
    assert_eq!(nre1.canonical_json, peer.renderer_snapshot.canonical_json);
    assert_eq!(nre1.sha256, peer.renderer_snapshot.sha256);

    // DIR-01 & CONTRA-04 / HH-3003 verified on emitted SVG bytes.
    assert!(peer.zero_text_tags);
    assert!(peer.zero_fegaussianblur_tags);
    assert!(peer.svg_bytes.len() > 200);

    // R-14 Accessibility Invariant verified in snapshot & serialized JSON.
    let far_snap = nre1.nodes.iter().find(|n| n.id == "far-accessible").unwrap();
    assert!(far_snap.effective_opacity < 0.20);
    assert!(!far_snap.aria_hidden, "R-14 VIOLATION: depth/opacity hid node from AT!");
    assert!(nre1.diagnostics.iter().any(|d| d.code == LayoutDiagCode::OutOfSceneDepth));
    assert!(nre1.canonical_json.contains("\"conformanceTier\":\"certified\""));
    assert!(nre1.canonical_json.contains("\"schema\":\"vux-parity-snapshot/1.0\""));

    // DIR-07 Compat mode stamps "compat" and emits CERT-0001 (changes snapshot hash vs Certified).
    let compat_cfg = PerceptualSceneConfig {
        conformance_tier: ConformanceTier::Compat,
        ..cfg
    };
    let compat_snap = NreEngine::evaluate_document(&doc, &compat_cfg, 200.0, -100.0).unwrap();
    assert!(compat_snap.diagnostics.iter().any(|d| d.code == LayoutDiagCode::CompatAdapterActive));
    assert!(compat_snap.canonical_json.contains("\"conformanceTier\":\"compat\""));
    assert_ne!(compat_snap.sha256, nre1.sha256);
}
