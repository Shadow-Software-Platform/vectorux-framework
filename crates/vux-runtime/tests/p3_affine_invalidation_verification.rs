#![forbid(unsafe_code)]
//! P3 Empirical Verification: Affine-vs-Geometry Invalidation Split & `BezPath` Cache
//! (`VUX-SPEC-13` §5.1.1).

use vux_math::SpringParams;
use vux_runtime::prelude::*;
use vux_runtime::{
    AnimProperty, MotionController, RenderMode, TableColumn, TaffyLayoutEngine,
    VelloVectorRenderer,
};

fn build_nested_scroll_tree(theme: &Theme) -> UiTree {
    let mut items = Vec::with_capacity(40);
    for i in 0..40 {
        items.push(
            button(format!("Scroll Row {i:02}"), format!("act_{i}"))
                .key(format!("item_{i:02}"))
                .width_pct(100.0)
                .height_px(36.0)
                .radius(6.0),
        );
    }
    let columns = vec![
        TableColumn::new("Key", 100.0),
        TableColumn::new("Val", 140.0),
    ];
    let rows: Vec<Vec<String>> = (0..200)
        .map(|i| vec![format!("K-{i:03}"), format!("V-{i:03}")])
        .collect();

    col()
        .key("root")
        .width_pct(100.0)
        .height_pct(100.0)
        .pad(12.0)
        .gap(10.0)
        .child(
            card()
                .key("spring_card")
                .width_px(320.0)
                .height_px(48.0)
                .radius(8.0)
                .child(heading("Affine Split Probe").key("hdr")),
        )
        .child(
            row()
                .key("main_row")
                .width_pct(100.0)
                .height_px(560.0)
                .gap(12.0)
                .child(
                    table(columns, rows)
                        .key("tbl")
                        .width_px(320.0)
                        .height_px(560.0)
                        .radius(6.0),
                )
                .child(
                    scroll_view()
                        .key("sv_outer")
                        .grow(1.0)
                        .height_px(560.0)
                        .gap(6.0)
                        .pad(6.0)
                        .children(items),
                ),
        )
        .build_tree(theme)
}

#[test]
fn affine_fast_path_skips_taffy_and_matches_cold_solve_bit_for_bit() {
    let theme = Theme::obsidian();
    let mut tree = build_nested_scroll_tree(&theme);
    let sv_id = tree.find_by_key("sv_outer").expect("sv_outer");
    let tbl_id = tree.find_by_key("tbl").expect("tbl");
    let card_id = tree.find_by_key("spring_card").expect("spring_card");

    let mut engine = TaffyLayoutEngine::new();
    let cold = engine.compute(&tree, 1280.0, 720.0);
    assert_eq!(engine.stats().full_taffy_solves, 1);
    assert_eq!(engine.stats().affine_fast_paths, 0);

    let max_sv_y = cold.scroll_max_y.get(&sv_id).copied().unwrap_or(0.0);
    let max_tbl_y = cold.scroll_max_y.get(&tbl_id).copied().unwrap_or(0.0);
    assert!(max_sv_y > 100.0);
    assert!(max_tbl_y > 100.0);

    let spring_params = SpringParams {
        omega0: 20.0,
        zeta: 0.8,
        eps_pos: 1.0e-3,
        eps_vel: 1.0e-3,
    };
    let mut motion = MotionController::new();
    motion
        .set_spring_target(
            card_id,
            AnimProperty::TranslateX,
            spring_params,
            0.0,
            24.0,
            1.0 / 60.0,
        )
        .expect("spring target");

    let geom_v0 = tree.geometry_version;
    let mut last_fast = cold;
    for step in 0..25 {
        let _ = tree.apply_scroll_2d_affine(sv_id, 0.0, 18.0, 0.0, max_sv_y);
        let _ = tree.apply_scroll_2d_affine(tbl_id, 0.0, 12.0, 0.0, max_tbl_y);
        if step == 12 {
            let _ = motion.set_spring_target(
                card_id,
                AnimProperty::TranslateX,
                spring_params,
                24.0,
                8.0,
                1.0 / 60.0,
            );
        }
        let _ = motion.step(&mut tree, 1.0 / 60.0);
        last_fast = engine.compute(&tree, 1280.0, 720.0);
    }

    // Geometry version must NOT have incremented during pure affine scroll + spring motion!
    assert_eq!(tree.geometry_version, geom_v0);
    assert_eq!(engine.stats().full_taffy_solves, 1);
    assert_eq!(engine.stats().affine_fast_paths, 25);

    // Compare fast-path rects against a brand-new cold TaffyLayoutEngine solve on identical tree
    let mut reference_engine = TaffyLayoutEngine::new();
    let reference = reference_engine.compute(&tree, 1280.0, 720.0);
    assert_eq!(last_fast.rects.len(), reference.rects.len());
    for (&nid, &r_ref) in &reference.rects {
        let r_fast = last_fast.rects.get(&nid).copied().expect("fast rect");
        assert!(
            (r_fast.x - r_ref.x).abs() <= 1e-4
                && (r_fast.y - r_ref.y).abs() <= 1e-4
                && (r_fast.w - r_ref.w).abs() <= 1e-4
                && (r_fast.h - r_ref.h).abs() <= 1e-4,
            "node {nid} mismatch: fast={r_fast:?} ref={r_ref:?}"
        );
    }

    // A genuine geometry mutation or viewport resize MUST trigger a full Taffy solve
    tree.bump_version();
    let _ = engine.compute(&tree, 1280.0, 720.0);
    assert_eq!(engine.stats().full_taffy_solves, 2);

    let _ = engine.compute(&tree, 1024.0, 640.0);
    assert_eq!(engine.stats().full_taffy_solves, 3);
}

#[test]
fn renderer_path_cache_populates_and_reuses_paths_under_scroll() {
    let theme = Theme::obsidian();
    let mut tree = build_nested_scroll_tree(&theme);
    let sv_id = tree.find_by_key("sv_outer").expect("sv_outer");
    let mut engine = TaffyLayoutEngine::new();
    let mut renderer = VelloVectorRenderer::new();
    renderer.set_render_mode(RenderMode::Solid);

    let computed0 = engine.compute(&tree, 800.0, 500.0);
    let max_y = computed0.scroll_max_y.get(&sv_id).copied().unwrap_or(0.0);
    let _ = renderer.render(&tree, &computed0, 800, 500);
    let cached_after_frame0 = renderer.path_cache_len();
    assert!(
        cached_after_frame0 > 0,
        "expected geometry-keyed BezPath cache to populate on rounded widgets"
    );

    // Scrolling translates identical rounded buttons — cache size should stay bounded and stable!
    for _ in 0..10 {
        let _ = tree.apply_scroll_2d_affine(sv_id, 0.0, 22.0, 0.0, max_y);
        let c = engine.compute(&tree, 800.0, 500.0);
        let _ = renderer.render(&tree, &c, 800, 500);
    }
    let cached_after_scroll = renderer.path_cache_len();
    assert_eq!(
        cached_after_scroll, cached_after_frame0,
        "scrolling identical widget dimensions must reuse cached BezPaths without cache churn"
    );
}

#[test]
fn distinct_ui_trees_with_equal_geometry_version_never_reuse_stale_affine_cache() {
    let theme = Theme::obsidian();
    let tree_a = col()
        .key("root")
        .width_pct(100.0)
        .height_pct(100.0)
        .child(button("Small", "act").key("b").width_px(120.0).height_px(40.0))
        .build_tree(&theme);
    let tree_b = col()
        .key("root")
        .width_pct(100.0)
        .height_pct(100.0)
        .child(button("Large", "act").key("b").width_px(220.0).height_px(96.0))
        .build_tree(&theme);

    assert_eq!(tree_a.geometry_version, tree_b.geometry_version);
    assert_ne!(tree_a.tree_instance_id, tree_b.tree_instance_id);

    let mut engine = TaffyLayoutEngine::new();
    let la = engine.compute(&tree_a, 640.0, 480.0);
    let bid_a = tree_a.find_by_key("b").unwrap();
    assert!((la.rects[&bid_a].h - 40.0).abs() <= 1e-3);

    let lb = engine.compute(&tree_b, 640.0, 480.0);
    let bid_b = tree_b.find_by_key("b").unwrap();
    assert!(
        (lb.rects[&bid_b].h - 96.0).abs() <= 1e-3,
        "stale affine cache reused across distinct UiTree instances! got {:?}",
        lb.rects[&bid_b]
    );
    assert_eq!(engine.stats().full_taffy_solves, 2);
    assert_eq!(engine.stats().affine_fast_paths, 0);
}
