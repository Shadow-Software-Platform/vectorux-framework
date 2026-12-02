//! Comprehensive verification & adversarial suite for `vux_render::nre`
//! (`VUX-SPEC-06` §4.1–§4.3, Epic E11 Stories E11.1–E11.3).

#![cfg(all(feature = "f64", feature = "alloc"))]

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

#[test]
fn adversarial_regression_bug_adv_05_06_07_neg_zero_z_nan_fields_depth_bomb_and_alpha0_parity() {
    use vux_math::OklchColor;
    use vux_render::MAX_NRE_DEPTH;

    let cfg = PerceptualSceneConfig::default();

    // BUG-ADV-05: `-0.0` vs `+0.0` z_eff must normalize cleanly without L-4001 crash!
    let mut neg_zero_root = NreNode::container("rz", NreNodeKind::Scene);
    neg_zero_root.z = -0.0;
    let mut c1 = NreNode::panel("c1");
    c1.z = -0.0;
    let mut c2 = NreNode::panel("c2");
    c2.z = 0.0;
    neg_zero_root.children = vec![c1, c2];
    let nz_snap = NreEngine::evaluate_document(
        &NreDocument {
            root: neg_zero_root,
            font_style: FontStyle::default(),
        },
        &cfg,
        0.0,
        0.0,
    )
    .expect("-0.0 vs +0.0 z_eff must never trigger false L-4001");
    let order: Vec<&str> = nz_snap.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(order, vec!["rz", "c1", "c2"]);

    // BUG-ADV-06a: NaN explicit_height / WidthSpec::Fixed / local_offset rejected with L-4006 (never silently 0.0).
    let mut bad_vs = NreNode::container("vs", NreNodeKind::VStack);
    let mut bad_c = NreNode::panel("nan-h");
    bad_c.explicit_height = Some(f64::NAN);
    bad_vs.children = vec![bad_c];
    assert_eq!(
        NreEngine::evaluate_document(
            &NreDocument {
                root: bad_vs,
                font_style: FontStyle::default(),
            },
            &cfg,
            0.0,
            0.0
        )
        .unwrap_err()
        .code,
        LayoutDiagCode::QuantizationFailure
    );

    let mut bad_hs = NreNode::container("hs", NreNodeKind::HStack);
    let mut neg_frac = NreNode::panel("neg-frac");
    neg_frac.width_spec = WidthSpec::Fraction(-1.0);
    bad_hs.children = vec![neg_frac];
    assert_eq!(
        NreEngine::evaluate_document(
            &NreDocument {
                root: bad_hs,
                font_style: FontStyle::default(),
            },
            &cfg,
            0.0,
            0.0
        )
        .unwrap_err()
        .code,
        LayoutDiagCode::QuantizationFailure
    );

    // BUG-ADV-06b: Deep tree bomb (> MAX_NRE_DEPTH) rejected cleanly without stack overflow.
    let mut cur = NreNode::panel("leaf");
    for i in 0..(MAX_NRE_DEPTH + 5) {
        let mut parent = NreNode::panel(&format!("n{i}"));
        parent.children = vec![cur];
        cur = parent;
    }
    assert_eq!(
        NreEngine::evaluate_document(
            &NreDocument {
                root: cur,
                font_style: FontStyle::default(),
            },
            &cfg,
            0.0,
            0.0
        )
        .unwrap_err()
        .code,
        LayoutDiagCode::QuantizationFailure
    );

    // BUG-ADV-07: Transparent panel (`fill.a == 0.0`) at `z != focus_z` maintains 100% NRE==Renderer SHA-256 parity!
    let mut alpha0_root = NreNode::container("a0-root", NreNodeKind::Scene);
    let mut alpha0_panel = NreNode::panel("a0-far");
    alpha0_panel.z = 80.0;
    alpha0_panel.fill = OklchColor::new(0.5, 0.0, 0.0, 0.0);
    alpha0_root.children = vec![alpha0_panel];
    let a0_doc = NreDocument {
        root: alpha0_root,
        font_style: FontStyle::default(),
    };
    let a0_nre = NreEngine::evaluate_document(&a0_doc, &cfg, 50.0, -25.0).unwrap();
    let a0_peer = render_nre_document_with_svg_peer(&a0_doc, &cfg, 50.0, -25.0).unwrap();
    assert_eq!(
        a0_nre.sha256, a0_peer.renderer_snapshot.sha256,
        "Transparent fill.a == 0.0 panel broke NRE==Renderer parity!"
    );
}

#[test]
fn adversarial_regression_pass2_bug_adv2_04_05_hpanels_l1009_mincontent_and_nan_viewer() {
    let cfg = PerceptualSceneConfig::default();

    // BUG-ADV2-04: Inside HPanels, child Fixed(999.0) MUST be ignored (L-1009) even when
    // hpanel_weights[i] == WidthSpec::MinContent!
    let mut hp = NreNode::container("hp-mc", NreNodeKind::HPanels);
    hp.hpanel_weights = vec![WidthSpec::MinContent, WidthSpec::Fraction(1.0)];
    let mut p_left = NreNode::panel("p-left");
    p_left.width_spec = WidthSpec::Fixed(999.0); // MUST be ignored per L-1009
    p_left.text = Some("OK".into());
    let p_right = NreNode::panel("p-right");
    hp.children = vec![p_left, p_right];
    let snap = NreEngine::evaluate_document(
        &NreDocument {
            root: hp,
            font_style: FontStyle::default(),
        },
        &cfg,
        0.0,
        0.0,
    )
    .expect("HPanels MinContent should ignore child Fixed(999) per L-1009");
    assert!(snap.diagnostics.iter().any(|d| d.code == LayoutDiagCode::PanelWidthOverridden));
    let left_box = snap.nodes.iter().find(|n| n.id == "p-left").unwrap().bbox;
    assert!(
        left_box.w < 100.0,
        "Expected true text min-content width (<100 ED), got {} (Fixed(999) leaked!)",
        left_box.w
    );

    // BUG-ADV2-05: Non-finite viewer_u / viewer_v returns L-4006 (never mislabeled L-3004).
    let simple = NreDocument {
        root: NreNode::panel("solo"),
        font_style: FontStyle::default(),
    };
    assert_eq!(
        NreEngine::evaluate_document(&simple, &cfg, f64::NAN, 0.0)
            .unwrap_err()
            .code,
        LayoutDiagCode::QuantizationFailure
    );
    assert_eq!(
        NreEngine::evaluate_document(&simple, &cfg, 0.0, f64::INFINITY)
            .unwrap_err()
            .code,
        LayoutDiagCode::QuantizationFailure
    );
}

#[test]
fn adversarial_regression_pass3_bug_adv3_03_nan_fill_font_size_and_hpanel_weights_l1009() {
    let cfg = PerceptualSceneConfig::default();

    // Non-finite OKLCH fill color MUST fail validation with L-4006 (never crash peer renderer).
    let mut bad_fill = NreNode::panel("bad-fill");
    bad_fill.fill = vux_math::OklchColor::new(f64::NAN, 0.1, 1.0, 1.0);
    assert_eq!(
        NreEngine::evaluate_document(
            &NreDocument {
                root: bad_fill,
                font_style: FontStyle::default(),
            },
            &cfg,
            0.0,
            0.0,
        )
        .unwrap_err()
        .code,
        LayoutDiagCode::QuantizationFailure
    );

    // Invalid font_size_ed <= 0 or NaN MUST fail even when text is None.
    let mut bad_fs = NreNode::panel("bad-fs");
    bad_fs.font_size_ed = 0.0;
    assert_eq!(
        NreEngine::evaluate_document(
            &NreDocument {
                root: bad_fs,
                font_style: FontStyle::default(),
            },
            &cfg,
            0.0,
            0.0,
        )
        .unwrap_err()
        .code,
        LayoutDiagCode::QuantizationFailure
    );

    // HPanels with hpanel_weights containing Fixed(NaN) MUST fail with L-4006.
    let mut bad_hp = NreNode::container("bad-hp", NreNodeKind::HPanels);
    bad_hp.hpanel_weights = vec![WidthSpec::Fixed(f64::NAN)];
    bad_hp.children = vec![NreNode::panel("c0")];
    assert_eq!(
        NreEngine::evaluate_document(
            &NreDocument {
                root: bad_hp,
                font_style: FontStyle::default(),
            },
            &cfg,
            0.0,
            0.0,
        )
        .unwrap_err()
        .code,
        LayoutDiagCode::QuantizationFailure
    );

    // HPanels with valid hpanel_weights = [Fixed(500.0)] MUST emit L-1009 override warning.
    let mut fixed_wt_hp = NreNode::container("fixed-wt-hp", NreNodeKind::HPanels);
    fixed_wt_hp.hpanel_weights = vec![WidthSpec::Fixed(500.0), WidthSpec::Fraction(1.0)];
    fixed_wt_hp.children = vec![NreNode::panel("c0"), NreNode::panel("c1")];
    let snap = NreEngine::evaluate_document(
        &NreDocument {
            root: fixed_wt_hp,
            font_style: FontStyle::default(),
        },
        &cfg,
        0.0,
        0.0,
    )
    .unwrap();
    assert!(snap.diagnostics.iter().any(|d| d.code == LayoutDiagCode::PanelWidthOverridden));
}

#[test]
fn adversarial_regression_pass4_bug_adv4_01_frac_overflow_and_oklch_bounds() {
    let cfg = PerceptualSceneConfig::default();

    // HPanels fractional weight sum overflowing to +Inf MUST fail with L-4006 (never collapse to w=0).
    let mut hp_ovf = NreNode::container("hp-ovf", NreNodeKind::HPanels);
    hp_ovf.hpanel_weights = vec![WidthSpec::Fraction(1.0e308), WidthSpec::Fraction(1.0e308)];
    hp_ovf.children = vec![NreNode::panel("c0"), NreNode::panel("c1")];
    assert_eq!(
        NreEngine::evaluate_document(
            &NreDocument {
                root: hp_ovf,
                font_style: FontStyle::default(),
            },
            &cfg,
            0.0,
            0.0,
        )
        .unwrap_err()
        .code,
        LayoutDiagCode::QuantizationFailure
    );

    // HStack fractional weight sum overflowing to +Inf MUST fail with L-4006.
    let mut hs_ovf = NreNode::container("hs-ovf", NreNodeKind::HStack);
    let mut a = NreNode::panel("a");
    a.width_spec = WidthSpec::Fraction(1.0e308);
    let mut b = NreNode::panel("b");
    b.width_spec = WidthSpec::Fraction(1.0e308);
    hs_ovf.children = vec![a, b];
    assert_eq!(
        NreEngine::evaluate_document(
            &NreDocument {
                root: hs_ovf,
                font_style: FontStyle::default(),
            },
            &cfg,
            0.0,
            0.0,
        )
        .unwrap_err()
        .code,
        LayoutDiagCode::QuantizationFailure
    );

    // Out-of-range OKLCH fill (negative chroma or alpha > 1) MUST fail with L-4006.
    let mut bad_alpha = NreNode::panel("bad-a");
    bad_alpha.fill = vux_math::OklchColor::new(0.5, 0.1, 1.0, -0.1);
    assert_eq!(
        NreEngine::evaluate_document(
            &NreDocument {
                root: bad_alpha,
                font_style: FontStyle::default(),
            },
            &cfg,
            0.0,
            0.0,
        )
        .unwrap_err()
        .code,
        LayoutDiagCode::QuantizationFailure
    );
}

#[test]
fn adversarial_regression_pass5_bug_adv5_02_disjoint_clip_and_overpadded_inset_containment() {
    use vux_render::BBox2D;

    // Disjoint right/bottom clip intersection MUST still satisfy INV-CONTAIN inside clip.
    let clip = BBox2D::new(10.0, 20.0, 100.0, 80.0);
    let far_right = BBox2D::new(500.0, 400.0, 50.0, 50.0);
    let far_left = BBox2D::new(-200.0, -100.0, 40.0, 40.0);
    for cand in [far_right, far_left] {
        let inter = cand.intersect(&clip);
        assert_eq!(inter.w, 0.0);
        assert_eq!(inter.h, 0.0);
        assert!(
            inter.contained_in(&clip, 1.0e-12),
            "disjoint intersection {inter:?} violated INV-CONTAIN against {clip:?}"
        );
    }

    // Over-padded inset (pad.left > w, pad.top > h) MUST stay strictly contained in parent.
    let pad = PaddingRect {
        top: 250.0,
        right: 0.0,
        bottom: 0.0,
        left: 300.0,
    };
    let inner = clip.inset(pad);
    assert_eq!(inner.w, 0.0);
    assert_eq!(inner.h, 0.0);
    assert!(inner.contained_in(&clip, 1.0e-12));

    // Full NRE document with completely off-right clipped child + subnormal fill alpha still
    // achieves 100% NRE==SvgPathBackend parity and INV-CONTAIN!
    let cfg = PerceptualSceneConfig {
        conformance_tier: ConformanceTier::Certified,
        ed: EffectiveDisplay::desktop(MotionProfile::Full),
        diffumination: DiffuminationParams::default(),
        parallax: ParallaxParams::default(),
        ua_prefers_reduced: false,
        motion_override: None,
    };
    let mut root = NreNode::panel("clip-host");
    root.overflow = OverflowPolicy::Clip;
    root.padding = PaddingRect::uniform(20.0);
    let mut off_child = NreNode::panel("completely-off-right");
    off_child.local_offset = (5000.0, 5000.0);
    off_child.width_spec = WidthSpec::Fixed(100.0);
    off_child.explicit_height = Some(100.0);
    off_child.z = 50.0;
    off_child.fill = vux_math::OklchColor::new(0.5, 1.0e-320, 1.0, 1.0e-320);
    root.children = vec![off_child];
    let doc = NreDocument {
        root,
        font_style: FontStyle::default(),
    };
    let nre = NreEngine::evaluate_document(&doc, &cfg, 50.0, -25.0).unwrap();
    let host_content = nre
        .nodes
        .iter()
        .find(|n| n.id == "clip-host")
        .unwrap()
        .bbox
        .inset(PaddingRect::uniform(20.0));
    let child_bbox = nre
        .nodes
        .iter()
        .find(|n| n.id == "completely-off-right")
        .unwrap()
        .bbox;
    assert!(child_bbox.contained_in(&host_content, 1.0e-9));
    assert!(nre
        .diagnostics
        .iter()
        .any(|d| d.code == LayoutDiagCode::ClippedOverflow));
    let peer = render_nre_document_with_svg_peer(&doc, &cfg, 50.0, -25.0).unwrap();
    assert_eq!(nre.sha256, peer.renderer_snapshot.sha256);
}
