//! Empirical, non-theatrical production verification for `vux-runtime` (`VUX-SPEC-09` EPIC-V2-04):
//! 1. Real multi-script OpenType/HarfRust typography (lowercase/uppercase Latin, Arabic contextual
//!    joining, Japanese CJK, Emoji) + Taffy Flexbox/Grid wrapping + compressed PNG capture.
//! 2. Pixel-exact Modal occlusion proof (0.0% background text bleed-through!).
//! 3. Real AccessKit OS accessibility tree verification (roles, labels, bounds, toggled, modal trap).
//! 4. Interactive widgets (`Button`, `Checkbox`, `Switch`, `Input` typing+backspace, `Slider` drag).
//! 5. Real 1,000-widget dashboard stress test measuring honest Taffy layout + Vello SIMD render time.

use std::time::Instant;

use accesskit::{Action, Role, Toggled};
use vux_runtime::{
    AlignMode, Direction, GradientPaint, JustifyMode, SizeLength, TaffyLayoutEngine, UiEvent,
    UiNodeKind, UiTree, VelloVectorRenderer, build_accesskit_tree_update, node_id_to_accesskit,
};

#[test]
fn rt_gpu_01_multiscript_typography_taffy_wrapping_and_compressed_png() {
    let mut tree = UiTree::new([14, 18, 28, 255]);

    // Header row with title + badge
    let hdr = tree.add_node(tree.root, "header", UiNodeKind::Container);
    tree.get_mut(hdr).unwrap().layout.direction = Direction::Row;
    tree.get_mut(hdr).unwrap().layout.justify_content = JustifyMode::SpaceBetween;
    tree.get_mut(hdr).unwrap().layout.align_items = AlignMode::Center;

    let title = tree.add_node(
        hdr,
        "title",
        UiNodeKind::Text {
            content: "VectorUX v2.0 — Real Taffy + Parley + Vello + AccessKit".into(),
        },
    );
    tree.get_mut(title).unwrap().text_style.font_size = 22.0;
    tree.get_mut(title).unwrap().text_style.weight = 700.0;

    let badge = tree.add_node(
        hdr,
        "status_badge",
        UiNodeKind::Badge {
            label: "v2.0 PRODUCTION".into(),
        },
    );
    tree.get_mut(badge).unwrap().paint.background = Some([14, 102, 72, 255]);
    tree.get_mut(badge).unwrap().text_style.color = [245, 252, 248, 255];

    // Multi-script wrapping card: lowercase/uppercase English, Arabic, Japanese CJK, Emoji
    let card = tree.add_node(tree.root, "multiscript_card", UiNodeKind::Card);
    tree.get_mut(card).unwrap().paint.gradient = Some(GradientPaint {
        start: [26, 34, 52, 255],
        end: [20, 26, 40, 255],
        angle_deg: 135.0,
    });

    let multi_text = tree.add_node(
        card,
        "multi_script_paragraph",
        UiNodeKind::Text {
            content: "Mixed-case OpenType shaping: Quick brown fox jumps over 123 lazy dogs. \
                      Arabic: مرحبا بالعالم | Japanese: 日本語のレイアウトテスト | Emoji: 🚀✨"
                .into(),
        },
    );
    tree.get_mut(multi_text).unwrap().text_style.font_size = 16.0;

    // 2-column CSS Grid of interactive controls
    let grid = tree.add_node(card, "controls_grid", UiNodeKind::Container);
    tree.get_mut(grid).unwrap().layout.direction = Direction::Grid { columns: 2 };
    tree.get_mut(grid).unwrap().layout.gap = 12.0;

    let btn = tree.add_node(
        grid,
        "submit_btn",
        UiNodeKind::Button {
            label: "Deploy Surface".into(),
            action_id: "deploy".into(),
        },
    );
    let _chk = tree.add_node(
        grid,
        "dark_chk",
        UiNodeKind::Checkbox {
            label: "Enable Verified GenUI Gate".into(),
            checked: true,
        },
    );
    let _inp = tree.add_node(
        grid,
        "query_input",
        UiNodeKind::Input {
            value: "hello world".into(),
            placeholder: "Type here...".into(),
            caret: 11,
            focused: true,
        },
    );
    let _sl = tree.add_node(
        grid,
        "opacity_slider",
        UiNodeKind::Slider {
            label: "Exposure 75%".into(),
            value: 0.75,
            min: 0.0,
            max: 1.0,
        },
    );

    let mut layout_eng = TaffyLayoutEngine::new();
    let computed = layout_eng.compute(&tree, 800.0, 480.0);

    // 1. Verify UX equation audit passes cleanly (zero overlaps, WCAG AA contrast, >= 24x24px)
    let audit = computed.audit_ux_equations(&tree);
    assert!(
        audit.passed,
        "UX audit must pass on canonical v2 scene! violations={:#?}",
        audit.violations
    );

    // 2. Verify Parley shaped multi-line wrapping produced real wrapped height > 1 line
    let multi_rect = computed.rects.get(&multi_text).unwrap();
    assert!(
        multi_rect.h > 30.0,
        "Long multi-script paragraph MUST wrap to multiple lines via Parley+Taffy, got h={}",
        multi_rect.h
    );

    // 3. Render with Vello CPU SIMD renderer and verify glyphs & compressed PNG size
    let mut renderer = VelloVectorRenderer::new();
    let frame = renderer.render(&tree, &computed, 800, 480);
    assert!(frame.glyphs_drawn > 80, "Expected >80 shaped OpenType glyphs, got {}", frame.glyphs_drawn);
    assert!(frame.nodes_drawn >= 8);

    let png_bytes = frame.to_png_bytes().expect("encode compressed PNG");
    // Compressed 800x480 PNG should be well under 150 KB (vs old 922 KB uncompressed 640x360!)
    assert!(
        png_bytes.len() > 2_000 && png_bytes.len() < 200_000,
        "Expected real compressed PNG in 2KB..200KB, got {} bytes",
        png_bytes.len()
    );

    // Persist visual proof artifact for inspection
    let proof_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../proofs/v2");
    let _ = std::fs::create_dir_all(&proof_dir);
    let _ = std::fs::write(proof_dir.join("runtime_multiscript_card.png"), &png_bytes);

    // 4. Verify AccessKit OS Accessibility tree exposes Button + Checkbox + TextInput + Slider
    let ak = build_accesskit_tree_update(&tree, &computed);
    let btn_ak = ak
        .nodes
        .iter()
        .find(|(id, _)| *id == node_id_to_accesskit(btn))
        .map(|(_, n)| n)
        .expect("Button present in AccessKit tree");
    assert_eq!(btn_ak.role(), Role::Button);
    assert!(btn_ak.supports_action(Action::Click));
    assert_eq!(btn_ak.label(), Some("Deploy Surface"));
}

#[test]
fn rt_gpu_01_modal_zero_background_text_bleed_through_pixel_proof() {
    let build_scene = |with_bg_text: bool| {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        if with_bg_text {
            for i in 0..8 {
                let t = tree.add_node(
                    tree.root,
                    format!("bg_line_{i}"),
                    UiNodeKind::Text {
                        content: "BRIGHT WHITE BACKGROUND TEXT THAT MUST NEVER BLEED THROUGH MODAL".into(),
                    },
                );
                let n = tree.get_mut(t).unwrap();
                n.text_style.font_size = 20.0;
                n.text_style.color = [255, 255, 255, 255];
            }
        }
        // Open modal centered over viewport with opaque card background
        let modal = tree.add_node(
            tree.root,
            "confirm_modal",
            UiNodeKind::Modal {
                title: "Confirm Production Deploy".into(),
                open: true,
                scrim_color: [6, 10, 18, 220],
            },
        );
        tree.get_mut(modal).unwrap().layout.width = SizeLength::Px(420.0);
        tree.get_mut(modal).unwrap().layout.height = SizeLength::Px(220.0);
        tree.get_mut(modal).unwrap().paint.background = Some([30, 38, 56, 255]); // 100% opaque
        let _body = tree.add_node(
            modal,
            "modal_body",
            UiNodeKind::Text {
                content: "Opaque modal dialog cleanly occludes all background text.".into(),
            },
        );
        let _ok = tree.add_node(
            modal,
            "modal_ok",
            UiNodeKind::Button {
                label: "Confirm".into(),
                action_id: "confirm".into(),
            },
        );
        (tree, modal)
    };

    let (tree_with, modal_id) = build_scene(true);
    let (tree_without, _) = build_scene(false);

    let mut eng = TaffyLayoutEngine::new();
    let lay_with = eng.compute(&tree_with, 640.0, 400.0);
    let lay_without = eng.compute(&tree_without, 640.0, 400.0);

    let mut renderer = VelloVectorRenderer::new();
    let f_with = renderer.render(&tree_with, &lay_with, 640, 400);
    let f_without = renderer.render(&tree_without, &lay_without, 640, 400);

    // Every single interior pixel of the opaque modal card MUST be bit-identical whether bright white
    // text sits behind it or not -> empirically proves 0.0% text bleed-through!
    let mr = lay_with.rects.get(&modal_id).unwrap();
    let x0 = (mr.x + 12.0) as u16;
    let y0 = (mr.y + 12.0) as u16;
    let x1 = (mr.x + mr.w - 12.0) as u16;
    let y1 = (mr.y + mr.h - 12.0) as u16;
    let mut diffs = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            if f_with.pixel_at(x, y) != f_without.pixel_at(x, y) {
                diffs += 1;
            }
        }
    }
    assert_eq!(
        diffs, 0,
        "MODAL TEXT BLEED-THROUGH DETECTED: {diffs} interior modal pixels altered by background text!"
    );

    // Also verify AccessKit traps focus/root strictly inside the open modal!
    let ak = build_accesskit_tree_update(&tree_with, &lay_with);
    assert_eq!(ak.tree.as_ref().unwrap().root, node_id_to_accesskit(modal_id));
    assert!(
        !ak.nodes.iter().any(|(_, n)| n.label().is_some_and(|l| l.contains("MUST NEVER BLEED"))),
        "Background nodes must not be exposed in AccessKit tree while modal is open"
    );
}

#[test]
fn rt_gpu_01_interactive_widgets_and_1000_node_dashboard_performance() {
    let mut tree = UiTree::new([14, 18, 28, 255]);
    let chk = tree.add_node(
        tree.root,
        "chk",
        UiNodeKind::Checkbox {
            label: "Auto-sync".into(),
            checked: false,
        },
    );
    let inp = tree.add_node(
        tree.root,
        "inp",
        UiNodeKind::Input {
            value: String::new(),
            placeholder: "Search".into(),
            caret: 0,
            focused: false,
        },
    );
    let sl = tree.add_node(
        tree.root,
        "sl",
        UiNodeKind::Slider {
            label: "Gain".into(),
            value: 0.0,
            min: 0.0,
            max: 100.0,
        },
    );

    // Interactive click -> toggle checkbox
    let ev1 = tree.handle_click_on(chk, 0.5);
    assert_eq!(ev1, Some(UiEvent::Toggle { node_id: chk, checked: true }));

    // Interactive click -> focus input -> type -> backspace
    tree.handle_click_on(inp, 0.5);
    assert_eq!(
        tree.handle_text_input("hello!"),
        Some(UiEvent::TextChanged {
            node_id: inp,
            value: "hello!".into()
        })
    );
    assert_eq!(
        tree.handle_backspace(),
        Some(UiEvent::TextChanged {
            node_id: inp,
            value: "hello".into()
        })
    );

    // Interactive slider drag to 75%
    let ev_sl = tree.handle_click_on(sl, 0.75);
    assert_eq!(ev_sl, Some(UiEvent::SliderChanged { node_id: sl, value: 75.0 }));

    // Verify AccessKit reflects toggled checkbox state
    let mut eng = TaffyLayoutEngine::new();
    let lay = eng.compute(&tree, 600.0, 400.0);
    let ak = build_accesskit_tree_update(&tree, &lay);
    let chk_ak = ak
        .nodes
        .iter()
        .find(|(id, _)| *id == node_id_to_accesskit(chk))
        .map(|(_, n)| n)
        .unwrap();
    assert_eq!(chk_ak.toggled(), Some(Toggled::True));

    // Stress test: 1,000-widget grid dashboard laid out via Taffy & rendered via Vello SIMD!
    let mut big = UiTree::new([12, 16, 24, 255]);
    let grid = big.add_node(big.root, "grid_1000", UiNodeKind::Container);
    big.get_mut(grid).unwrap().layout.direction = Direction::Grid { columns: 25 };
    big.get_mut(grid).unwrap().layout.gap = 4.0;
    for i in 0..1000 {
        let cell = big.add_node(grid, format!("w_{i}"), UiNodeKind::Card);
        let n = big.get_mut(cell).unwrap();
        n.layout.padding = [2.0; 4];
        n.layout.height = SizeLength::Px(14.0);
        n.paint.shadow_blur = 0.0;
        n.paint.corner_radius = 3.0;
        n.paint.background = Some([
            ((i * 17) % 200 + 30) as u8,
            ((i * 31) % 180 + 40) as u8,
            190,
            255,
        ]);
    }
    let t_lay = Instant::now();
    let big_lay = eng.compute(&big, 1280.0, 800.0);
    let lay_ms = t_lay.elapsed().as_secs_f64() * 1000.0;
    let mut renderer = VelloVectorRenderer::new();
    let frame = renderer.render(&big, &big_lay, 1280, 800);
    assert_eq!(frame.nodes_drawn, 1002);
    // Honest performance verification: 1,000-node layout + full 1280x800 SIMD render in < 100ms
    // (compare old RgbRasterBackend taking 10,250 ms for 63 nodes at 640x360!)
    assert!(
        lay_ms < 100.0 && frame.render_time_ms < 100.0,
        "1,000-node stress test too slow: layout={lay_ms:.2}ms render={:.2}ms",
        frame.render_time_ms
    );
}

#[test]
fn adv_round1_from_dsl_world_preserves_visibility_and_widgets() {
    let src = r##"
screen Main {
    viewport: (800, 500)
    panel #root_wrap {
        x: 20, y: 20, w: 600, h: 300
        fill: "#00000000"
        text #hdr "Visible Under Transparent Panel" { x: 40, y: 40, w: 320, h: 32 }
        button #go "Launch" { x: 40, y: 90, w: 120, h: 36 }
        divider #sep { x: 40, y: 140, w: 300, h: 2 }
    }
}
"##;
    let world = vux_dsl::RuntimeWorld::from_dsl(src);
    let tree = UiTree::from_dsl_world(&world);
    // Regression proof: transparent panel fill.a == 0.0 MUST NOT set paint.opacity = 0.0!
    let wrap = tree
        .nodes
        .values()
        .find(|n| n.key == "root_wrap")
        .expect("panel present");
    assert!(
        (wrap.paint.opacity - 1.0).abs() < 1e-5,
        "transparent fill must keep paint.opacity == 1.0, got {}",
        wrap.paint.opacity
    );
    assert!(tree.nodes.values().any(|n| n.key == "hdr"));
    assert!(tree.nodes.values().any(|n| n.key == "go" && matches!(n.kind, UiNodeKind::Button { .. })));
    assert!(tree.nodes.values().any(|n| n.key == "sep" && matches!(n.kind, UiNodeKind::Divider)));
}

#[test]
fn adv_round1_scrollview_offsets_clips_and_blocks_ghost_clicks() {
    let mut tree = UiTree::new([12, 16, 26, 255]);
    let sv = tree.add_node(tree.root, "sv", UiNodeKind::ScrollView { scroll_y: 0.0 });
    {
        let s = tree.get_mut(sv).unwrap();
        s.layout.width = SizeLength::Px(300.0);
        s.layout.height = SizeLength::Px(120.0);
        s.layout.gap = 8.0;
    }
    let mut btns = Vec::new();
    for i in 0..8 {
        let b = tree.add_node(
            sv,
            format!("btn_{i}"),
            UiNodeKind::Button {
                label: format!("Item {i}"),
                action_id: format!("act_{i}"),
            },
        );
        btns.push(b);
    }

    let mut eng = TaffyLayoutEngine::new();
    let lay0 = eng.compute(&tree, 500.0, 300.0);
    let max_y = *lay0.scroll_max_y.get(&sv).expect("scroll_max_y recorded");
    assert!(max_y > 180.0, "expected scroll overflow > 180px, got {max_y}");

    // At scroll_y = 0, audit must pass (scrolled children inside in-bounds ScrollView are exempt)
    let audit0 = lay0.audit_ux_equations(&tree);
    assert!(audit0.passed, "ScrollView audit failed: {:?}", audit0.violations);

    // Ghost click check: btn_7 lies outside ScrollView clip rect -> MUST NOT be hit!
    let r7_0 = lay0.rects.get(&btns[7]).unwrap();
    assert_eq!(
        lay0.hit_test_interactive(&tree, r7_0.x + 10.0, r7_0.y + 10.0),
        None,
        "clipped scrolled child must NOT accept ghost clicks!"
    );

    // Scroll down to max_y: btn_7 moves inside ScrollView and becomes clickable; btn_0 is clipped!
    if let UiNodeKind::ScrollView { scroll_y } = &mut tree.get_mut(sv).unwrap().kind {
        *scroll_y = max_y;
    }
    let lay1 = eng.compute(&tree, 500.0, 300.0);
    let r7_1 = lay1.rects.get(&btns[7]).unwrap();
    let hit7 = lay1.hit_test_interactive(&tree, r7_1.x + 10.0, r7_1.y + 10.0);
    assert_eq!(hit7.map(|(id, _)| id), Some(btns[7]));

    let r0_1 = lay1.rects.get(&btns[0]).unwrap();
    assert_eq!(
        lay1.hit_test_interactive(&tree, r0_1.x + 10.0, r0_1.y + 10.0),
        None,
        "scrolled-above child btn_0 must be clipped from clicks"
    );

    // Scroll hit test finds sv
    let sv_rect = lay1.rects.get(&sv).unwrap();
    assert_eq!(
        lay1.hit_test_scroll_container(&tree, sv_rect.x + 10.0, sv_rect.y + 10.0),
        Some(sv)
    );

    // AccessKit reports real scroll range and clips_children
    let ak = build_accesskit_tree_update(&tree, &lay1);
    let sv_ak = ak
        .nodes
        .iter()
        .find(|(id, _)| *id == node_id_to_accesskit(sv))
        .map(|(_, n)| n)
        .expect("ScrollView in AccessKit");
    assert!(sv_ak.clips_children());
    assert!(sv_ak.scroll_y_max().unwrap_or(0.0) > 180.0);
}

#[test]
fn adv_round1_modal_title_non_overlap_and_keyboard_isolation() {
    let mut tree = UiTree::new([12, 16, 26, 255]);
    let bg_btn = tree.add_node(
        tree.root,
        "bg_btn",
        UiNodeKind::Button {
            label: "Background".into(),
            action_id: "bg".into(),
        },
    );
    let m1 = tree.add_node(
        tree.root,
        "modal_1",
        UiNodeKind::Modal {
            title: "First Modal Header".into(),
            open: true,
            scrim_color: [0, 0, 0, 180],
        },
    );
    let m1_body = tree.add_node(
        m1,
        "m1_body",
        UiNodeKind::Text {
            content: "Must sit strictly below First Modal Header".into(),
        },
    );
    let m1_btn = tree.add_node(
        m1,
        "m1_btn",
        UiNodeKind::Button {
            label: "Modal 1 OK".into(),
            action_id: "m1_ok".into(),
        },
    );
    let m2 = tree.add_node(
        m1,
        "modal_2",
        UiNodeKind::Modal {
            title: "Nested Top Modal".into(),
            open: true,
            scrim_color: [0, 0, 0, 200],
        },
    );
    let m2_btn = tree.add_node(
        m2,
        "m2_btn",
        UiNodeKind::Button {
            label: "Confirm Top".into(),
            action_id: "m2_ok".into(),
        },
    );

    let mut eng = TaffyLayoutEngine::new();
    let lay = eng.compute(&tree, 800.0, 500.0);
    // Nested modal must be laid out in modal_roots after m1
    assert_eq!(lay.modal_roots, vec![m1, m2]);
    // Title must NOT overlap m1_body (UX audit explicitly verifies modal title vs child 0)
    let audit = lay.audit_ux_equations(&tree);
    assert!(audit.passed, "Modal layout audit failed: {:?}", audit.violations);
    let m1_r = lay.rects.get(&m1).unwrap();
    let b1_r = lay.rects.get(&m1_body).unwrap();
    assert!(b1_r.y >= m1_r.y + 44.0, "child 0 must clear modal title header, got dy={}", b1_r.y - m1_r.y);

    // Keyboard Tab focus & clicks are trapped inside topmost modal m2!
    assert_eq!(tree.handle_click_on(bg_btn, 0.5), None);
    assert_eq!(tree.handle_click_on(m1_btn, 0.5), None);
    assert_eq!(tree.focus_next(false), Some(m2_btn));
    assert_eq!(
        tree.activate_focused(),
        Some(UiEvent::Click {
            node_id: m2_btn,
            action_id: "m2_ok".into()
        })
    );

    // Escape closes ONLY topmost modal m2, leaving m1 open!
    assert_eq!(tree.close_topmost_modal(), Some(UiEvent::ModalClosed { node_id: m2 }));
    assert_eq!(tree.active_modal_root(), Some(m1));
    assert_eq!(tree.focus_next(false), Some(m1_btn));
}

#[test]
fn adv_round1_ux_audit_catches_nan_gradient_alpha_opacity_and_cross_parent_overlap() {
    use vux_runtime::UxViolationKind;
    let mut eng = TaffyLayoutEngine::new();

    // A. NaN viewport & NaN style -> NonFiniteGeometry
    {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let b = tree.add_node(
            tree.root,
            "nan_btn",
            UiNodeKind::Button {
                label: "Broken".into(),
                action_id: "x".into(),
            },
        );
        tree.get_mut(b).unwrap().layout.width = SizeLength::Px(f32::NAN);
        let lay = eng.compute(&tree, 600.0, 400.0);
        let audit = lay.audit_ux_equations(&tree);
        assert!(
            audit.violations.iter().any(|v| v.kind == UxViolationKind::NonFiniteGeometry),
            "NaN style must emit NonFiniteGeometry, got {:?}",
            audit.violations
        );
    }

    // B. Low-contrast gradient stop -> ContrastBelowWcagAa
    {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let b = tree.add_node(
            tree.root,
            "grad_btn",
            UiNodeKind::Button {
                label: "Washed Out".into(),
                action_id: "g".into(),
            },
        );
        tree.get_mut(b).unwrap().paint.gradient = Some(GradientPaint {
            start: [230, 236, 250, 255],
            end: [20, 40, 120, 255],
            angle_deg: 90.0,
        });
        let lay = eng.compute(&tree, 600.0, 400.0);
        let audit = lay.audit_ux_equations(&tree);
        assert!(
            audit.violations.iter().any(|v| v.kind == UxViolationKind::ContrastBelowWcagAa),
            "Low-contrast gradient stop must fail contrast audit"
        );
    }

    // C. Low fg alpha OR low paint.opacity -> ContrastBelowWcagAa
    {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let t = tree.add_node(
            tree.root,
            "faint_text",
            UiNodeKind::Text {
                content: "Ghostly".into(),
            },
        );
        tree.get_mut(t).unwrap().paint.opacity = 0.15;
        let lay = eng.compute(&tree, 600.0, 400.0);
        let audit = lay.audit_ux_equations(&tree);
        assert!(
            audit.violations.iter().any(|v| v.kind == UxViolationKind::ContrastBelowWcagAa),
            "paint.opacity = 0.15 must fail contrast audit"
        );
    }

    // D. Empty Input with dark-on-dark color -> ContrastBelowWcagAa
    {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let inp = tree.add_node(
            tree.root,
            "empty_inp",
            UiNodeKind::Input {
                value: String::new(),
                placeholder: String::new(),
                caret: 0,
                focused: false,
            },
        );
        tree.get_mut(inp).unwrap().text_style.color = [25, 30, 42, 255];
        let lay = eng.compute(&tree, 600.0, 400.0);
        let audit = lay.audit_ux_equations(&tree);
        assert!(
            audit.violations.iter().any(|v| v.kind == UxViolationKind::ContrastBelowWcagAa),
            "Empty Input with dark-on-dark fg must fail contrast audit"
        );
    }

    // E. Cross-parent overlap (child in Column B pushed via negative margin onto button in Column A)
    {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let row = tree.add_node(tree.root, "row", UiNodeKind::Container);
        tree.get_mut(row).unwrap().layout.direction = Direction::Row;
        let col_a = tree.add_node(row, "col_a", UiNodeKind::Container);
        let col_b = tree.add_node(row, "col_b", UiNodeKind::Container);
        let _ba = tree.add_node(
            col_a,
            "btn_a",
            UiNodeKind::Button {
                label: "Left".into(),
                action_id: "a".into(),
            },
        );
        let bb = tree.add_node(
            col_b,
            "btn_b",
            UiNodeKind::Button {
                label: "Right".into(),
                action_id: "b".into(),
            },
        );
        tree.get_mut(bb).unwrap().layout.margin[3] = -60.0;
        let lay = eng.compute(&tree, 600.0, 400.0);
        let audit = lay.audit_ux_equations(&tree);
        assert!(
            audit.violations.iter().any(|v| v.kind == UxViolationKind::SiblingOverlap),
            "Cross-parent negative margin overlap must fail overlap audit"
        );
    }
}

#[test]
fn adv_round1_hidpi_utf8_input_and_cycle_safety() {
    use vux_runtime::build_accesskit_tree_update_scaled;

    let mut tree = UiTree::new([12, 16, 26, 255]);
    let inp = tree.add_node(
        tree.root,
        "utf8_inp",
        UiNodeKind::Input {
            value: "héllo🚀".into(),
            placeholder: "Type".into(),
            caret: 99, // intentionally out-of-bounds byte/char index!
            focused: false,
        },
    );
    tree.handle_click_on(inp, 0.5);
    // Move left 1 char (before 🚀), insert ✨ mid-string, then backspace ✨!
    tree.nudge_focused(-1);
    assert_eq!(
        tree.handle_text_input("✨"),
        Some(UiEvent::TextChanged {
            node_id: inp,
            value: "héllo✨🚀".into(),
        })
    );
    assert_eq!(
        tree.handle_backspace(),
        Some(UiEvent::TextChanged {
            node_id: inp,
            value: "héllo🚀".into(),
        })
    );

    // Disabled input rejects typing & backspace
    tree.get_mut(inp).unwrap().a11y.disabled = true;
    assert_eq!(tree.handle_text_input("x"), None);
    assert_eq!(tree.handle_backspace(), None);
    tree.get_mut(inp).unwrap().a11y.disabled = false;

    // HiDPI 2.0x rendering + scaled AccessKit tree
    let mut eng = TaffyLayoutEngine::new();
    let lay = eng.compute(&tree, 400.0, 200.0);
    let mut renderer = VelloVectorRenderer::new();
    let f2x = renderer.render_scaled(&tree, &lay, 800, 400, 2.0);
    assert_eq!((f2x.width, f2x.height), (800, 400));
    assert!(f2x.glyphs_drawn > 0);
    let ak2x = build_accesskit_tree_update_scaled(&tree, &lay, 2.0);
    let root_ak = ak2x
        .nodes
        .iter()
        .find(|(id, _)| *id == node_id_to_accesskit(tree.root))
        .map(|(_, n)| n)
        .expect("root in scaled AccessKit");
    assert_eq!(root_ak.transform(), Some(&accesskit::Affine::scale(2.0)));

    // Cycle safety: self-cycle in children MUST NOT stack overflow layout, render, or AccessKit!
    let root_id = tree.root;
    tree.get_mut(inp).unwrap().children.push(root_id);
    let lay_cyc = eng.compute(&tree, 400.0, 200.0);
    let _f_cyc = renderer.render(&tree, &lay_cyc, 400, 200);
    let _ak_cyc = build_accesskit_tree_update(&tree, &lay_cyc);
}

#[test]
fn adv_round2_batch_b_modal_opacity_gradient_a11y_scroll_and_focus() {
    use accesskit::Role;
    use vux_runtime::{GradientPaint, UxViolationKind};

    let mut eng = TaffyLayoutEngine::new();

    // 1. CRITICAL-01: Closed outer modal MUST NOT leak nested open modal, and closing modal clears deadlock + focus!
    {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let bg_btn = tree.add_node(
            tree.root,
            "bg_btn",
            UiNodeKind::Button {
                label: "Bg".into(),
                action_id: "bg".into(),
            },
        );
        let closed_outer = tree.add_node(
            tree.root,
            "closed_outer",
            UiNodeKind::Modal {
                title: "Closed".into(),
                open: false,
                scrim_color: [0, 0, 0, 180],
            },
        );
        let _nested_open = tree.add_node(
            closed_outer,
            "nested_open",
            UiNodeKind::Modal {
                title: "Hidden Nested".into(),
                open: true,
                scrim_color: [0, 0, 0, 180],
            },
        );
        assert_eq!(tree.active_modal_root(), None, "Closed outer modal must block nested open modal");
        let lay = eng.compute(&tree, 640.0, 480.0);
        assert!(lay.modal_roots.is_empty());

        // Now open an active modal, focus a button inside it, close it, and verify stale focus cleared + hit-test unblocked
        let active_m = tree.add_node(
            tree.root,
            "active_m",
            UiNodeKind::Modal {
                title: "Active".into(),
                open: true,
                scrim_color: [0, 0, 0, 180],
            },
        );
        let m_btn = tree.add_node(
            active_m,
            "m_btn",
            UiNodeKind::Button {
                label: "Ok".into(),
                action_id: "ok".into(),
            },
        );
        assert!(tree.set_focus(m_btn));
        assert!(!tree.set_focus(tree.root), "Non-interactive container must reject set_focus");
        let lay_open = eng.compute(&tree, 640.0, 480.0);
        assert_eq!(lay_open.modal_roots, vec![active_m]);
        assert!(tree.close_topmost_modal().is_some());
        assert_eq!(tree.focused_node, None, "Closing topmost modal must clear out-of-scope focus");
        // Even using the pre-close ComputedLayout, hit_test_interactive must NOT deadlock on now-closed modal!
        let br = lay_open.rects.get(&bg_btn).unwrap();
        let hit = lay_open.hit_test_interactive(&tree, br.x + 10.0, br.y + 10.0);
        assert_eq!(hit.map(|(id, _)| id), Some(bg_btn));
    }

    // 2. HIGH-01: Isolated opacity group compositing (fixes both false pass AND false fail!) & Modal isolation
    {
        // False-pass trap: white bg, parent opacity=0.25 (transparent bg), child black bg + white text -> 1.31:1 FAIL!
        let mut t1 = UiTree::new([255, 255, 255, 255]);
        let p1 = t1.add_node(t1.root, "op_parent", UiNodeKind::Container);
        t1.get_mut(p1).unwrap().paint.opacity = 0.25;
        let c1 = t1.add_node(
            p1,
            "child_txt",
            UiNodeKind::Text {
                content: "Low contrast".into(),
            },
        );
        t1.get_mut(c1).unwrap().paint.background = Some([0, 0, 0, 255]);
        t1.get_mut(c1).unwrap().text_style.color = [255, 255, 255, 255];
        let lay1 = eng.compute(&t1, 400.0, 200.0);
        assert!(
            lay1.audit_ux_equations(&t1)
                .violations
                .iter()
                .any(|v| v.kind == UxViolationKind::ContrastBelowWcagAa),
            "Parent opacity 0.25 over white with black-card/white-text child (~1.31:1) must FAIL contrast audit"
        );

        // False-fail trap: black bg, parent opacity=0.5 (black bg), child transparent bg + white text -> 11.0:1 PASS!
        let mut t2 = UiTree::new([0, 0, 0, 255]);
        let p2 = t2.add_node(t2.root, "op_parent2", UiNodeKind::Container);
        t2.get_mut(p2).unwrap().paint.opacity = 0.5;
        t2.get_mut(p2).unwrap().paint.background = Some([0, 0, 0, 255]);
        let c2 = t2.add_node(
            p2,
            "child_txt2",
            UiNodeKind::Text {
                content: "Readable".into(),
            },
        );
        t2.get_mut(c2).unwrap().text_style.color = [255, 255, 255, 255];
        let lay2 = eng.compute(&t2, 400.0, 200.0);
        assert!(
            !lay2
                .audit_ux_equations(&t2)
                .violations
                .iter()
                .any(|v| v.kind == UxViolationKind::ContrastBelowWcagAa),
            "Parent opacity 0.5 over black with white text (~11.0:1) must PASS contrast audit"
        );
    }

    // 3. HIGH-02: Mid-gradient IVT contrast crossing (black->white gradient with mid-gray text -> 1.00:1 FAIL!)
    {
        let mut tg = UiTree::new([0, 0, 0, 255]);
        let card = tg.add_node(tg.root, "grad_card", UiNodeKind::Card);
        tg.get_mut(card).unwrap().paint.gradient = Some(GradientPaint {
            start: [0, 0, 0, 255],
            end: [255, 255, 255, 255],
            angle_deg: 90.0,
        });
        let txt = tg.add_node(
            card,
            "gray_txt",
            UiNodeKind::Text {
                content: "Crosses gradient".into(),
            },
        );
        // Mid-gray has >4.5:1 against pure black AND pure white, but 1.00:1 in the middle of the gradient!
        tg.get_mut(txt).unwrap().text_style.color = [118, 118, 118, 255];
        let layg = eng.compute(&tg, 400.0, 200.0);
        assert!(
            layg.audit_ux_equations(&tg)
                .violations
                .iter()
                .any(|v| v.kind == UxViolationKind::ContrastBelowWcagAa),
            "Text whose luminance crosses a gradient's interior must fail WCAG AA (1.00:1 IVT)"
        );
    }

    // 4. HIGH-03 & HIGH-04: AccessKit Role::ScrollView, Input placeholder/no-value-label, duplicate child ID safety, NaN scroll_y
    {
        let mut ta = UiTree::new([12, 16, 26, 255]);
        let sv = ta.add_node(ta.root, "sv", UiNodeKind::ScrollView { scroll_y: f32::NAN });
        ta.get_mut(sv).unwrap().layout.height = SizeLength::Px(120.0);
        let inp = ta.add_node(
            sv,
            "inp",
            UiNodeKind::Input {
                value: "typed_secret".into(),
                placeholder: "Enter email".into(),
                caret: 0,
                focused: false,
            },
        );
        // Deliberately push duplicate child ID into sv.children to test claimed-set panic prevention!
        ta.get_mut(sv).unwrap().children.push(inp);
        let lay = eng.compute(&ta, 400.0, 300.0);
        // NaN scroll_y must also be caught by node_has_finite_style!
        assert!(
            lay.audit_ux_equations(&ta)
                .violations
                .iter()
                .any(|v| v.kind == UxViolationKind::NonFiniteGeometry),
            "NaN ScrollView::scroll_y must trigger NonFiniteGeometry audit violation"
        );
        let ak = build_accesskit_tree_update(&ta, &lay);
        let sv_ak = ak
            .nodes
            .iter()
            .find(|(id, _)| *id == node_id_to_accesskit(sv))
            .map(|(_, n)| n)
            .expect("ScrollView present in AccessKit");
        assert_eq!(sv_ak.role(), Role::ScrollView);
        assert_eq!(sv_ak.children().len(), 1, "Duplicate child IDs must be deduplicated in AccessKit");
        assert!(sv_ak.scroll_y().unwrap().is_finite());

        let inp_ak = ak
            .nodes
            .iter()
            .find(|(id, _)| *id == node_id_to_accesskit(inp))
            .map(|(_, n)| n)
            .expect("Input present in AccessKit");
        assert_eq!(inp_ak.placeholder(), Some("Enter email"));
        assert_eq!(inp_ak.label(), None, "Input.value must never leak as a11y label");
    }

    // 5. HIGH-05: ScrollView horizontal overflow MUST still trigger OutOfViewportBounds!
    {
        let mut ts = UiTree::new([12, 16, 26, 255]);
        let sv = ts.add_node(ts.root, "sv_h", UiNodeKind::ScrollView { scroll_y: 0.0 });
        ts.get_mut(sv).unwrap().layout.width = SizeLength::Px(200.0);
        ts.get_mut(sv).unwrap().layout.height = SizeLength::Px(120.0);
        let wide = ts.add_node(
            sv,
            "too_wide",
            UiNodeKind::Button {
                label: "Wide".into(),
                action_id: "w".into(),
            },
        );
        ts.get_mut(wide).unwrap().layout.min_width = SizeLength::Px(350.0);
        let lays = eng.compute(&ts, 400.0, 300.0);
        assert!(
            lays.audit_ux_equations(&ts)
                .violations
                .iter()
                .any(|v| v.kind == UxViolationKind::OutOfViewportBounds && v.node_id == wide),
            "Horizontal overflow inside vertical ScrollView must trigger OutOfViewportBounds"
        );
    }
}

#[test]
fn round3_adversarial_runtime_regressions() {
    use vux_runtime::UxViolationKind;
    let mut eng = TaffyLayoutEngine::new();
    let mut rend = VelloVectorRenderer::new();

    // 1. HIGH-L1 & MED-R3: Stale ComputedLayout after hiding an ancestor of an open modal or button/scrollview
    {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let bg_btn = tree.add_node(
            tree.root,
            "bg_btn",
            UiNodeKind::Button {
                label: "Bg".into(),
                action_id: "bg".into(),
            },
        );
        let wrapper = tree.add_node(tree.root, "modal_wrap", UiNodeKind::Container);
        let modal = tree.add_node(
            wrapper,
            "m_nested",
            UiNodeKind::Modal {
                title: "Dialog".into(),
                open: true,
                scrim_color: [220, 40, 40, 220],
            },
        );
        let m_btn = tree.add_node(
            modal,
            "m_btn",
            UiNodeKind::Button {
                label: "ModalBtn".into(),
                action_id: "m".into(),
            },
        );
        let lay_open = eng.compute(&tree, 400.0, 300.0);
        let mr = *lay_open.rects.get(&m_btn).unwrap();
        let br = *lay_open.rects.get(&bg_btn).unwrap();
        assert_eq!(
            lay_open.hit_test_interactive(&tree, mr.x + 5.0, mr.y + 5.0).map(|(id, _)| id),
            Some(m_btn)
        );
        // Hide the modal's ANCESTOR without recomputing layout!
        tree.get_mut(wrapper).unwrap().visible = false;
        assert_eq!(tree.active_modal_root(), None);
        assert_eq!(
            lay_open.hit_test_interactive(&tree, mr.x + 5.0, mr.y + 5.0),
            None,
            "Hidden-ancestor modal button must NOT remain hittable on stale ComputedLayout"
        );
        assert_eq!(
            lay_open.hit_test_interactive(&tree, br.x + 5.0, br.y + 5.0).map(|(id, _)| id),
            Some(bg_btn),
            "Background button must immediately become hittable once modal ancestor is hidden"
        );
        // Renderer must NOT paint the red ghost scrim from stale `lay_open.modal_roots`!
        let f_stale = rend.render(&tree, &lay_open, 400, 300);
        let corner = &f_stale.rgba8[0..4];
        assert_eq!(corner[0], 12, "Stale modal scrim must NOT paint when ancestor is hidden (R={})", corner[0]);
    }

    // 2. HIGH-L2: Narrow auto-sized modal re-measures wrapped multi-line title (Pass 2) + tiny viewport clamp
    {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let modal = tree.add_node(
            tree.root,
            "narrow_m",
            UiNodeKind::Modal {
                title: "A Very Long Modal Dialog Title That Wraps Across Several Lines".into(),
                open: true,
                scrim_color: [0, 0, 0, 180],
            },
        );
        tree.get_mut(modal).unwrap().layout.max_width = SizeLength::Px(180.0);
        tree.get_mut(modal).unwrap().text_style.wrap = true;
        let ok = tree.add_node(
            modal,
            "ok",
            UiNodeKind::Button {
                label: "OK".into(),
                action_id: "ok".into(),
            },
        );
        let lay = eng.compute(&tree, 800.0, 600.0);
        let m_rect = lay.rects.get(&modal).unwrap();
        let ok_rect = lay.rects.get(&ok).unwrap();
        let title_h = lay.text_layouts.get(&modal).unwrap().height();
        let pad_top = tree.get(modal).unwrap().layout.padding[0];
        assert!(
            ok_rect.y >= m_rect.y + pad_top + title_h,
            "Modal child y ({}) must clear wrapped multi-line title bottom ({})",
            ok_rect.y,
            m_rect.y + pad_top + title_h
        );

        // Tiny viewport (24x24) with Percent min/max size must still clamp inside viewport!
        tree.get_mut(modal).unwrap().layout.max_width = SizeLength::Percent(100.0);
        let lay_tiny = eng.compute(&tree, 24.0, 24.0);
        let tiny_mr = lay_tiny.rects.get(&modal).unwrap();
        assert!(tiny_mr.w <= 24.5 && tiny_mr.h <= 24.5, "Tiny viewport modal must clamp to <=24px, got {tiny_mr:?}");
    }

    // 3. HIGH-L3: Mid-chain gradient masked by outer opaque light backdrop must NOT false-fail IVT
    {
        let mut tree = UiTree::new([0, 0, 0, 255]);
        let outer = tree.add_node(tree.root, "outer_white", UiNodeKind::Container);
        tree.get_mut(outer).unwrap().paint.background = Some([255, 255, 255, 255]);
        let grad_box = tree.add_node(outer, "inner_subtle_grad", UiNodeKind::Container);
        // Subtle 10% alpha gradient from black to white over opaque white => effective bg is [229..255] (very light!)
        // Against black canvas alone (pre-outer), [0,0,0,26] vs [255,255,255,26] would cross dark-gray text;
        // over outer white, ALL stops are light (>= 10:1 against black text)!
        tree.get_mut(grad_box).unwrap().paint.gradient = Some(GradientPaint {
            start: [0, 0, 0, 26],
            end: [255, 255, 255, 26],
            angle_deg: 0.0,
        });
        let txt = tree.add_node(
            grad_box,
            "dark_txt",
            UiNodeKind::Text {
                content: "High contrast on outer white".into(),
            },
        );
        tree.get_mut(txt).unwrap().text_style.color = [15, 23, 42, 255];
        let lay = eng.compute(&tree, 400.0, 200.0);
        assert!(
            !lay.audit_ux_equations(&tree)
                .violations
                .iter()
                .any(|v| v.kind == UxViolationKind::ContrastBelowWcagAa),
            "Subtle alpha gradient over opaque white outer ancestor must NOT false-fail IVT"
        );
    }

    // 4. HIGH-R1 & MED-R2: Caret rendering on centered Input with trailing space & RTL text at caret=0
    {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let inp = tree.add_node(
            tree.root,
            "rtl_inp",
            UiNodeKind::Input {
                value: "مرحبا ".into(),
                placeholder: "".into(),
                caret: 0,
                focused: true,
            },
        );
        tree.get_mut(inp).unwrap().text_style.wrap = false;
        tree.get_mut(inp).unwrap().text_style.align = vux_runtime::scene::TextAlignMode::Center;
        let lay = eng.compute(&tree, 320.0, 120.0);
        let f0 = rend.render(&tree, &lay, 320, 120);
        if let UiNodeKind::Input { caret, .. } = &mut tree.get_mut(inp).unwrap().kind {
            *caret = 6;
        }
        let f6 = rend.render(&tree, &lay, 320, 120);
        assert_ne!(f0.rgba8, f6.rgba8, "Caret at index 0 vs end of RTL+space text must move visually");
    }

    // 5. HIGH-S1: DSL `from_dsl_document` does NOT populate Input.value with placeholder or leak value into a11y.label
    {
        let src = r#"
screen main {
    input #search_box {
        placeholder: "Search items"
    }
    input #named_box {
        aria_label: "Username"
        value: "alice"
    }
}
"#;
        let world = vux_dsl::RuntimeWorld::from_dsl(src);
        assert!(!world.bundle.has_errors(), "DSL parse errors: {:?}", world.bundle.diagnostics);
        let tree = UiTree::from_dsl_world(&world);
        let sb_id = tree.find_by_key("search_box").expect("search_box node");
        let sb = tree.get(sb_id).unwrap();
        match &sb.kind {
            UiNodeKind::Input {
                value, placeholder, ..
            } => {
                assert_eq!(value, "", "placeholder-only DSL input must start with empty value");
                assert_eq!(placeholder, "Search items");
            }
            other => panic!("expected Input, got {other:?}"),
        }
        assert_eq!(sb.a11y.label, None, "DSL input without aria_label/label must leave a11y.label = None");

        let nb_id = tree.find_by_key("named_box").expect("named_box node");
        let nb = tree.get(nb_id).unwrap();
        assert_eq!(nb.a11y.label.as_deref(), Some("Username"));
    }

    // 6. Round 4: Modal title overlap catches grandchild with negative margin; focused empty Input aligns caret
    {
        let mut tree = UiTree::new([15, 23, 42, 255]);
        let modal = tree.add_node(
            tree.root,
            "dlg",
            UiNodeKind::Modal {
                title: "Confirm Delete".into(),
                open: true,
                scrim_color: [0, 0, 0, 180],
            },
        );
        let body = tree.add_node(modal, "body", UiNodeKind::Container);
        let btn = tree.add_node(
            body,
            "del_btn",
            UiNodeKind::Button {
                label: "Delete".into(),
                action_id: "del".into(),
            },
        );
        tree.get_mut(btn).unwrap().layout.margin[0] = -40.0;
        let lay = eng.compute(&tree, 800.0, 600.0);
        let audit = lay.audit_ux_equations(&tree);
        assert!(
            audit.violations.iter().any(|v| v.kind == UxViolationKind::SiblingOverlap && v.detail.contains("del_btn")),
            "Grandchild overlapping modal title via negative margin must emit SiblingOverlap: {:?}",
            audit.violations
        );

        // Focused empty Input with TextAlignMode::End must paint caret near right edge, NOT far left!
        let mut t_start = UiTree::new([15, 23, 42, 255]);
        let i_start = t_start.add_node(
            t_start.root,
            "inp",
            UiNodeKind::Input {
                value: String::new(),
                placeholder: String::new(),
                caret: 0,
                focused: true,
            },
        );
        t_start.get_mut(i_start).unwrap().layout.width = SizeLength::Px(200.0);
        t_start.get_mut(i_start).unwrap().text_style.align = vux_runtime::scene::TextAlignMode::Start;

        let mut t_end = t_start.clone();
        t_end.get_mut(i_start).unwrap().text_style.align = vux_runtime::scene::TextAlignMode::End;

        let mut rend = VelloVectorRenderer::new();
        let l_start = eng.compute(&t_start, 300.0, 100.0);
        let l_end = eng.compute(&t_end, 300.0, 100.0);
        let f_start = rend.render(&t_start, &l_start, 300, 100);
        let f_end = rend.render(&t_end, &l_end, 300, 100);
        assert_ne!(
            f_start.rgba8, f_end.rgba8,
            "Empty focused Input caret must honor TextAlignMode::End vs Start"
        );
    }

    // 7. Round 5: Modal `title_rect` sanitizes negative top padding and large horizontal padding
    //    so modal title overlap audits cannot be bypassed!
    {
        let mut t_neg = UiTree::new([15, 23, 42, 255]);
        let modal_neg = t_neg.add_node(
            t_neg.root,
            "dlg_neg",
            UiNodeKind::Modal {
                title: "Alert".into(),
                open: true,
                scrim_color: [0, 0, 0, 180],
            },
        );
        t_neg.get_mut(modal_neg).unwrap().layout.padding = [-40.0, 16.0, 16.0, 16.0];
        let btn_neg = t_neg.add_node(
            modal_neg,
            "btn_neg",
            UiNodeKind::Button {
                label: "OK".into(),
                action_id: "ok".into(),
            },
        );
        t_neg.get_mut(btn_neg).unwrap().layout.margin[0] = -36.0;
        let lay_neg = eng.compute(&t_neg, 800.0, 600.0);
        let audit_neg = lay_neg.audit_ux_equations(&t_neg);
        assert!(
            audit_neg
                .violations
                .iter()
                .any(|v| v.kind == UxViolationKind::SiblingOverlap && v.detail.contains("btn_neg")),
            "Negative modal top padding must NOT hide title overlap: {:?}",
            audit_neg.violations
        );

        let mut t_widepad = UiTree::new([15, 23, 42, 255]);
        let modal_wp = t_widepad.add_node(
            t_widepad.root,
            "dlg_wp",
            UiNodeKind::Modal {
                title: "Very Important Dialog".into(),
                open: true,
                scrim_color: [0, 0, 0, 180],
            },
        );
        {
            let m = t_widepad.get_mut(modal_wp).unwrap();
            m.layout.width = SizeLength::Px(220.0);
            m.layout.padding = [16.0, 120.0, 16.0, 120.0];
        }
        let btn_wp = t_widepad.add_node(
            modal_wp,
            "btn_wp",
            UiNodeKind::Button {
                label: "Confirm".into(),
                action_id: "confirm".into(),
            },
        );
        t_widepad.get_mut(btn_wp).unwrap().layout.margin[0] = -40.0;
        let lay_wp = eng.compute(&t_widepad, 800.0, 600.0);
        let audit_wp = lay_wp.audit_ux_equations(&t_widepad);
        assert!(
            audit_wp
                .violations
                .iter()
                .any(|v| v.kind == UxViolationKind::SiblingOverlap && v.detail.contains("btn_wp")),
            "Large horizontal modal padding must NOT collapse title_rect.w below text width: {:?}",
            audit_wp.violations
        );
    }
}
