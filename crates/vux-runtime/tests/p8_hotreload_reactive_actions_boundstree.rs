#![forbid(unsafe_code)]
//! Phase P8 (`VUX-SPEC-14` §5) Comprehensive Verification & Deterministic Receipt Generator:
//! 1. Tier-0 `#![no_std]` MCU RGB565 scanline streaming (`640 B` line SRAM, `240x` reduction) &
//!    `DirtyRectTracker::<16>` bit-exact partial flush (`< 15%` viewport).
//! 2. Live zero-recompile VUX-DSL hot-reload (`< 16 ms`, retained scroll/focus preservation,
//!    syntax-error rollback keeping last-known-good `UiTree` untouched, plus disk `--watch` polling).
//! 3. Fine-grained reactive `Memo<T>` / `Store<K, V>` (`0` recomputes on 50 unrelated signal writes)
//!    & incremental Taffy subtree relayout (empirically verified via `LayoutStats` skip & measure counters).
//! 4. Typed hierarchical focus-bubbling `Action` dispatch (`Propagation::Stop` vs `Continue`) &
//!    `BoundsTree` R-tree 2D draw-call batcher verified against brute-force pairwise overlap oracle.
//! 5. Emits `proofs/v2/p8_mcu_scanline_hotreload_reactive_actions.json`.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;
use vux_math::{
    MaterialStyleQ16, PrimitiveGeomQ16, Q16, Q16_ZERO, RenderPrimitiveQ16, Transform3DQ30, Vec3Q16,
    sha256,
};
use vux_render::{DirtyRectTracker, Rgb565ScanlineRenderer, ScanlineFlushSink, rgb8_to_rgb565};
use vux_runtime::prelude::*;
use vux_runtime::{
    ActionBinding, ActionRegistry, BoundsTree, DrawBatchKind, DrawCallItem, HotReloadOutcome,
    LayoutRect, TaffyLayoutEngine, VelloVectorRenderer, VersionedDep, batch_draw_calls,
    verify_against_overlap_oracle,
};

const VALID_DSL_V1: &str = r##"
tokens design {
    surface: oklch(0.21, 0.025, 255, 1.0)
    primary: oklch(0.62, 0.19, 250, 1.0)
}
screen mission_main title: "Mission Control" viewport: 800x600 target: app_ui {
    scroll #main_scroll x: 0 y: 0 w: 800 h: 600 fill: $surface {
        text #headline "Mission Control v1" x: 24 y: 20 w: 400 h: 32
        input #cmd_input "initial-cmd" x: 24 y: 68 w: 320 h: 36
        button #btn_boost "Boost" x: 24 y: 120 w: 160 h: 40 fill: $primary radius: 6
    }
}
"##;

const VALID_DSL_V2: &str = r##"
tokens design {
    surface: oklch(0.21, 0.025, 255, 1.0)
    primary: oklch(0.62, 0.19, 250, 1.0)
}
screen mission_main title: "Mission Control" viewport: 800x600 target: app_ui {
    scroll #main_scroll x: 0 y: 0 w: 800 h: 600 fill: $surface {
        text #headline "Mission Control v2 Live Reloaded" x: 24 y: 20 w: 460 h: 32
        input #cmd_input "initial-cmd" x: 24 y: 68 w: 320 h: 36
        button #btn_boost "Boost v2" x: 24 y: 120 w: 160 h: 40 fill: $primary radius: 6
        badge #sub_badge "Hot Reload Active" x: 24 y: 176 w: 180 h: 28
    }
}
"##;

const BROKEN_DSL_V3: &str = r##"
screen mission_main title: "Broken" viewport: 800x600 target: app_ui {
    button #broken x: ??? y:
}
"##;

#[derive(Default)]
struct EditorSaveAction;
impl UiAction for EditorSaveAction {
    fn action_id(&self) -> &'static str {
        "editor.save"
    }
}

#[derive(Default)]
struct PaneSaveAction;
impl UiAction for PaneSaveAction {
    fn action_id(&self) -> &'static str {
        "pane.save"
    }
}

#[derive(Default)]
struct WorkspaceCloseAllAction;
impl UiAction for WorkspaceCloseAllAction {
    fn action_id(&self) -> &'static str {
        "workspace.close_all"
    }
}

struct SpiFrameSink {
    w: u16,
    pixels: Vec<u16>,
}

impl ScanlineFlushSink for SpiFrameSink {
    fn flush_scanline(
        &mut self,
        y: u16,
        x_start: u16,
        rgb565_pixels: &[u16],
    ) -> Result<(), vux_math::VuxError> {
        let off = (y as usize) * (self.w as usize) + (x_start as usize);
        self.pixels[off..off + rgb565_pixels.len()].copy_from_slice(rgb565_pixels);
        Ok(())
    }
}

fn sha256_hex_str(bytes: &[u8]) -> String {
    let d = sha256(bytes);
    let mut s = String::with_capacity(64);
    for b in d {
        use core::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn make_q16_box(id: u16, cx: i32, cy: i32, hx: i32, hy: i32, luma: u16) -> RenderPrimitiveQ16 {
    RenderPrimitiveQ16 {
        id,
        dom_node_id: id,
        geom: PrimitiveGeomQ16::RoundedBox {
            center: Vec3Q16::new(Q16::from_int(cx), Q16::from_int(cy), Q16_ZERO),
            half_extents: Vec3Q16::new(Q16::from_int(hx), Q16::from_int(hy), Q16::from_int(1)),
            radius: Q16::from_int(4),
        },
        transform: Transform3DQ30::identity(),
        material: MaterialStyleQ16 {
            fill_luma_u16: luma,
            stroke_luma_u16: 65_535,
            stroke_width_q16: Q16::from_int(1),
            flags: MaterialStyleQ16::FLAG_OPAQUE,
        },
    }
}

#[test]
fn p8_full_verification_and_emit_proof_receipt() {
    // =========================================================================
    // 1. Tier-0 MCU RGB565 Scanline Streaming & Dirty-Rect Partial Flush
    // =========================================================================
    const MCU_W: u16 = 320;
    const MCU_H: u16 = 240;
    let bg565 = rgb8_to_rgb565(12, 16, 24);
    let scan_renderer = Rgb565ScanlineRenderer::new(bg565);
    let mut tracker = DirtyRectTracker::<16>::new();
    let mut line_buf = [0u16; MCU_W as usize];
    let full_fb_bytes = (MCU_W as usize) * (MCU_H as usize) * 2;
    let line_buf_bytes = core::mem::size_of_val(&line_buf);
    assert_eq!(line_buf_bytes, 640);
    assert_eq!(full_fb_bytes, 153_600);

    let f1 = [
        make_q16_box(1, 56, 48, 24, 16, 52_000),
        make_q16_box(2, 220, 160, 32, 20, 61_000),
    ];
    let mut f2 = f1;
    f2[0] = make_q16_box(1, 74, 54, 24, 16, 52_000);

    let mut inc_sink = SpiFrameSink {
        w: MCU_W,
        pixels: vec![bg565; (MCU_W as usize) * (MCU_H as usize)],
    };
    let d1 = tracker.diff_primitives(&f1, MCU_W, MCU_H);
    let _ = scan_renderer
        .render_dirty_regions(&f1, MCU_W, MCU_H, &d1, &mut line_buf, &mut inc_sink)
        .expect("f1 render");
    let d2 = tracker.diff_primitives(&f2, MCU_W, MCU_H);
    assert!(d2.is_pairwise_disjoint());
    let st2 = scan_renderer
        .render_dirty_regions(&f2, MCU_W, MCU_H, &d2, &mut line_buf, &mut inc_sink)
        .expect("f2 dirty render");
    assert_eq!(st2.peak_line_buffer_bytes, 640);
    assert_eq!(st2.z_buffer_bytes, 0);
    let flushed_pct = (st2.pixels_flushed as f64) * 100.0 / ((MCU_W as f64) * (MCU_H as f64));
    assert!(flushed_pct < 15.0, "flushed_pct={flushed_pct}");

    let mut full_sink = SpiFrameSink {
        w: MCU_W,
        pixels: vec![bg565; (MCU_W as usize) * (MCU_H as usize)],
    };
    let _ = scan_renderer
        .render_full(&f2, MCU_W, MCU_H, &mut line_buf, &mut full_sink)
        .expect("oracle render");
    assert_eq!(inc_sink.pixels, full_sink.pixels);

    // =========================================================================
    // 2. Live Zero-Recompile VUX-DSL Hot-Reload (< 16 ms + State + Rollback)
    // =========================================================================
    let mut session = DslHotReloadSession::new(VALID_DSL_V1).expect("valid v1 DSL");
    let scroll_id = session
        .tree
        .find_by_key("main_scroll")
        .expect("main_scroll node");
    let input_id = session
        .tree
        .find_by_key("cmd_input")
        .expect("cmd_input node");
    assert!(session.tree.set_focus(input_id));
    if let Some(node) = session.tree.get_mut(scroll_id)
        && let UiNodeKind::ScrollView { ref mut scroll_y } = node.kind
    {
        *scroll_y = 120.0;
    }

    // Apply valid v2 source live -> must complete < 16 ms and preserve scroll_y=120.0 + focus!
    let outcome_v2 = session.reload_source(VALID_DSL_V2);
    let reload_ms = match outcome_v2 {
        HotReloadOutcome::Reloaded {
            revision,
            elapsed_ms,
            node_count,
            ..
        } => {
            assert_eq!(revision, 2);
            assert!(node_count >= 5);
            assert!(
                elapsed_ms < 16.0,
                "hot-reload exceeded 16 ms budget: {elapsed_ms:.3} ms"
            );
            elapsed_ms
        }
        other => panic!("expected Reloaded, got {other:?}"),
    };
    let scroll_id_v2 = session
        .tree
        .find_by_key("main_scroll")
        .expect("main_scroll v2");
    let input_id_v2 = session
        .tree
        .find_by_key("cmd_input")
        .expect("cmd_input v2");
    assert_eq!(session.tree.focused_node, Some(input_id_v2));
    let preserved_scroll_y = match session.tree.get(scroll_id_v2).unwrap().kind {
        UiNodeKind::ScrollView { scroll_y } => scroll_y,
        _ => panic!("expected ScrollView"),
    };
    assert!((preserved_scroll_y - 120.0).abs() < 1e-4);
    assert!(session.tree.find_by_key("sub_badge").is_some());

    // Negative control: syntax-error v3 holds last-known-good v2 tree untouched!
    let outcome_v3 = session.reload_source(BROKEN_DSL_V3);
    let held_diag_count = match outcome_v3 {
        HotReloadOutcome::DiagnosticsHeld { diagnostics, .. } => {
            assert!(!diagnostics.is_empty(), "expected syntax error diagnostics");
            diagnostics.len()
        }
        other => panic!("expected DiagnosticsHeld on broken DSL, got {other:?}"),
    };
    assert_eq!(session.revision, 2);
    assert!(session.tree.find_by_key("sub_badge").is_some());
    assert_eq!(session.tree.focused_node, Some(input_id_v2));

    // Disk file watch polling check (`vux run --watch` backend)
    let tmp_path = std::env::temp_dir().join("vux_p8_hot_reload_watch_test.vuxdsl");
    std::fs::write(&tmp_path, VALID_DSL_V1).expect("write temp vuxdsl");
    let mut file_sess = DslHotReloadSession::from_file(&tmp_path).expect("from_file");
    assert_eq!(file_sess.poll_file().expect("poll unchanged"), HotReloadOutcome::Unchanged);
    std::fs::write(&tmp_path, VALID_DSL_V2).expect("update temp vuxdsl");
    assert!(matches!(
        file_sess.poll_file().expect("poll reloaded"),
        HotReloadOutcome::Reloaded { revision: 2, .. }
    ));
    let _ = std::fs::remove_file(&tmp_path);

    // =========================================================================
    // 3. Fine-Grained Memo<T> / Store<K, V> & Incremental Subtree Relayout
    // =========================================================================
    let graph = ReactiveGraph::new();
    let sig_a = graph.signal(10i64);
    let sig_b = graph.signal(0i64);
    let memo_a = Memo::from_signal(&sig_a, |v| v * 3 + 7);
    assert_eq!(memo_a.get(), 37);
    assert_eq!(memo_a.recompute_count(), 1);

    // Mutate unrelated Signal B 50 times -> Memo A recompute_count delta MUST be 0!
    for i in 1..=50 {
        sig_b.set(i);
        assert_eq!(memo_a.get(), 37);
    }
    let memo_recomputes_after_50_unrelated = memo_a.recompute_count();
    assert_eq!(memo_recomputes_after_50_unrelated, 1);

    // Mutate Signal A once -> recompute_count increments by exactly 1!
    sig_a.set(20);
    assert_eq!(memo_a.get(), 67);
    assert_eq!(memo_a.recompute_count(), 2);

    // Store keyed field isolation + SubtreeMemoCache
    let store: Store<String, i32> = Store::new();
    let f_cpu = store.field_or_insert("cpu".to_string(), 42);
    let f_mem = store.field_or_insert("mem".to_string(), 64);
    let dep_cpu: Vec<Arc<dyn VersionedDep>> = vec![Arc::new(f_cpu.clone())];
    let dep_mem: Vec<Arc<dyn VersionedDep>> = vec![Arc::new(f_mem.clone())];
    let mut subtree_cache = SubtreeMemoCache::new();
    assert!(!subtree_cache.check_or_update(101, ReactiveGraph::version_hash(&dep_cpu)));
    assert!(!subtree_cache.check_or_update(102, ReactiveGraph::version_hash(&dep_mem)));
    assert!(store.set("cpu".to_string(), 88));
    // CPU subtree misses (dirty), MEM subtree hits (clean skip)!
    assert!(!subtree_cache.check_or_update(101, ReactiveGraph::version_hash(&dep_cpu)));
    assert!(subtree_cache.check_or_update(102, ReactiveGraph::version_hash(&dep_mem)));

    // Build 10 fixed-size sibling cards x 16 leaves (171 nodes total) & verify incremental relayout!
    let theme = Theme::obsidian();
    let mut root_el = col().gap(8.0).pad(12.0);
    for card_idx in 0..10 {
        let mut c = card()
            .key(format!("card_{card_idx}"))
            .width_px(360.0)
            .height_px(180.0)
            .gap(4.0);
        for row_idx in 0..16 {
            c = c.child(
                text(format!("Card {card_idx} Metric {row_idx}: 100.0"))
                    .key(format!("metric_{card_idx}_{row_idx}")),
            );
        }
        root_el = root_el.child(c);
    }
    let mut tree = root_el.build_tree(&theme);
    let mut engine = TaffyLayoutEngine::new();
    let _layout0 = engine.compute(&tree, 1280.0, 2200.0);
    let stats_cold = engine.stats();
    let cold_measures = stats_cold.last_frame_measure_calls;
    assert!(cold_measures >= 160, "expected >=160 cold measures, got {cold_measures}");

    // Single-node text edit inside card_0 only!
    let target_leaf = tree.find_by_key("metric_0_3").expect("target leaf");
    assert!(tree.set_text_incremental(target_leaf, "Card 0 Metric 3: 999.9 UPDATED"));
    let layout_inc = engine.compute(&tree, 1280.0, 2200.0);
    let stats_inc = engine.stats();
    assert_eq!(stats_inc.last_frame_nodes_dirty, 1);
    assert!(
        stats_inc.last_frame_subtree_skips >= 9,
        "expected >=9 untouched card subtree skips, got {}",
        stats_inc.last_frame_subtree_skips
    );
    assert!(
        stats_inc.last_frame_nodes_reused >= 150,
        "expected >=150 reused nodes, got {}",
        stats_inc.last_frame_nodes_reused
    );
    assert!(
        stats_inc.last_frame_measure_calls < cold_measures / 4,
        "expected incremental measure calls ({}) << cold measures ({cold_measures})",
        stats_inc.last_frame_measure_calls
    );

    // Verify incremental layout geometry matches brand-new cold TaffyLayoutEngine 1-to-1!
    let mut cold_oracle = TaffyLayoutEngine::new();
    let layout_oracle = cold_oracle.compute(&tree, 1280.0, 2200.0);
    assert_eq!(layout_inc.rects.len(), layout_oracle.rects.len());
    for (&nid, inc_r) in &layout_inc.rects {
        let ora_r = layout_oracle.rects[&nid];
        assert!(
            (inc_r.x - ora_r.x).abs() < 1e-3
                && (inc_r.y - ora_r.y).abs() < 1e-3
                && (inc_r.w - ora_r.w).abs() < 1e-3
                && (inc_r.h - ora_r.h).abs() < 1e-3,
            "layout mismatch on node {nid}: inc={inc_r:?} oracle={ora_r:?}"
        );
    }

    // =========================================================================
    // 4. Typed Hierarchical Focus-Bubbling Action Dispatch
    // =========================================================================
    let mut reg = ActionRegistry::new();
    reg.register_action::<EditorSaveAction>()
        .register_action::<PaneSaveAction>()
        .register_action::<WorkspaceCloseAllAction>()
        .bind("TextEditor", KeyChord::primary('s'), "editor.save")
        .bind("EditorPane", KeyChord::primary('s'), "pane.save")
        .bind("Workspace", KeyChord::primary('w'), "workspace.close_all");
    assert!(reg.contains_action("editor.save"));

    let action_tree = col()
        .action_context("Workspace")
        .child(
            card()
                .key("pane")
                .action_context("EditorPane")
                .child(
                    input("code", "edit")
                        .key("editor_leaf")
                        .action_context("TextEditor"),
                ),
        )
        .build_tree(&theme);
    let leaf_id = action_tree.find_by_key("editor_leaf").unwrap();
    let pane_id = action_tree.find_by_key("pane").unwrap();

    // Innermost Stop
    let res_stop = action_tree
        .resolve_action_bubble(leaf_id, KeyChord::primary('s'), reg.bindings())
        .expect("resolved editor.save");
    assert_eq!(res_stop.action_id, "editor.save");
    assert_eq!(res_stop.matched_context, "TextEditor");
    assert_eq!(res_stop.handler_node, leaf_id);
    assert_eq!(res_stop.bubble_path.len(), 1);
    assert!(res_stop.stopped);

    // Continue at leaf -> Stop at pane
    let res_bubble = action_tree
        .dispatch_action_bubble(
            leaf_id,
            KeyChord::primary('s'),
            reg.bindings(),
            |_nid, ctx, _aid| {
                if ctx == "TextEditor" {
                    Propagation::Continue
                } else {
                    Propagation::Stop
                }
            },
        )
        .expect("bubbled to pane.save");
    assert_eq!(res_bubble.action_id, "pane.save");
    assert_eq!(res_bubble.handler_node, pane_id);
    assert_eq!(res_bubble.bubble_path.len(), 2);

    // Unhandled at leaf & pane -> bubbles to Workspace root
    let res_root = action_tree
        .resolve_action_bubble(leaf_id, KeyChord::primary('w'), reg.bindings())
        .expect("bubbled to workspace.close_all");
    assert_eq!(res_root.action_id, "workspace.close_all");
    assert_eq!(res_root.handler_node, action_tree.root);
    assert_eq!(res_root.bubble_path.len(), 3);

    // Legacy flat KeyMap backwards-compatibility check
    let mut flat_km = KeyMap::new();
    flat_km.bind(KeyChord::primary('k'), "palette.open");
    assert_eq!(
        flat_km.resolve(KeyChord::primary('k'), None),
        Some("palette.open")
    );

    // =========================================================================
    // 5. BoundsTree R-Tree 2D Draw-Call Batching + Pairwise Overlap Oracle
    // =========================================================================
    let mut raw_draws = Vec::new();
    let mut idx = 0usize;
    // 64 non-overlapping tiled cards (each emits FillRect + BorderStroke + TextRun)
    for r in 0..8 {
        for c in 0..8 {
            let b = LayoutRect {
                x: (c as f32) * 140.0 + 12.0,
                y: (r as f32) * 80.0 + 12.0,
                w: 124.0,
                h: 64.0,
            };
            raw_draws.push(DrawCallItem {
                draw_index: idx,
                node_id: (r * 8 + c + 10) as u64,
                kind: DrawBatchKind::FillRect,
                style_key: 0xAA01,
                bounds: b,
            });
            idx += 1;
            raw_draws.push(DrawCallItem {
                draw_index: idx,
                node_id: (r * 8 + c + 10) as u64,
                kind: DrawBatchKind::BorderStroke,
                style_key: 0xBB02,
                bounds: b,
            });
            idx += 1;
            raw_draws.push(DrawCallItem {
                draw_index: idx,
                node_id: (r * 8 + c + 10) as u64,
                kind: DrawBatchKind::TextRun,
                style_key: 0xCC03,
                bounds: LayoutRect {
                    x: b.x + 8.0,
                    y: b.y + 8.0,
                    w: 100.0,
                    h: 20.0,
                },
            });
            idx += 1;
        }
    }
    // Add 4 overlapping floating notification badges crossing multiple cards
    for k in 0..4 {
        raw_draws.push(DrawCallItem {
            draw_index: idx,
            node_id: 900 + k as u64,
            kind: DrawBatchKind::FillRect,
            style_key: 0xDD04,
            bounds: LayoutRect {
                x: 100.0 + (k as f32) * 240.0,
                y: 60.0 + (k as f32) * 120.0,
                w: 180.0,
                h: 90.0,
            },
        });
        idx += 1;
    }

    let vp = LayoutRect {
        x: 0.0,
        y: 0.0,
        w: 1280.0,
        h: 720.0,
    };
    let (batches, bt_stats) = batch_draw_calls(&raw_draws, Some(vp));
    let checked_overlap_pairs =
        verify_against_overlap_oracle(&raw_draws, &batches).expect("0 order inversions");
    assert!(checked_overlap_pairs > 0);
    assert_eq!(bt_stats.z_buffer_bytes, 0);
    assert!(
        bt_stats.merged_batches < bt_stats.visible_draws / 4,
        "expected strong batching, got {} batches from {} draws",
        bt_stats.merged_batches,
        bt_stats.visible_draws
    );

    // Also verify VelloVectorRenderer::plan_frame_draw_batches on the live 171-node tree!
    let renderer = VelloVectorRenderer::new();
    let (_frame_batches, frame_bt_stats) =
        renderer.plan_frame_draw_batches(&tree, &layout_inc, 1280, 2200);
    assert!(frame_bt_stats.merged_batches < frame_bt_stats.visible_draws);
    assert_eq!(frame_bt_stats.z_buffer_bytes, 0);
    // Keep BoundsTree direct struct exercised too
    let mut direct_bt = BoundsTree::new();
    assert_eq!(direct_bt.insert(LayoutRect { x: 0.0, y: 0.0, w: 50.0, h: 50.0 }), 0);
    assert_eq!(direct_bt.insert(LayoutRect { x: 100.0, y: 0.0, w: 50.0, h: 50.0 }), 0);
    assert_eq!(direct_bt.insert(LayoutRect { x: 25.0, y: 25.0, w: 100.0, h: 20.0 }), 1);

    // =========================================================================
    // 6. Emit Deterministic Proof Receipt `proofs/v2/p8_mcu_scanline_hotreload_reactive_actions.json`
    // =========================================================================
    let det_payload = json!({
        "schema_version": "vux-proof-v1",
        "gate_id": "VUX-SPEC-14-P8-MCU-HOTRELOAD-REACTIVE-ACTIONS-BOUNDSTREE",
        "spec": "VUX-SPEC-14",
        "phase": "P8",
        "mcu_scanline_dirty_rect": {
            "viewport": [MCU_W, MCU_H],
            "full_rgb565_framebuffer_bytes": full_fb_bytes,
            "peak_line_buffer_sram_bytes": line_buf_bytes,
            "sram_reduction_factor": full_fb_bytes / line_buf_bytes,
            "dirty_rect_count": d2.len(),
            "dirty_rects_pairwise_disjoint": d2.is_pairwise_disjoint(),
            "dirty_pixels_flushed": st2.pixels_flushed,
            "dirty_viewport_percent": (flushed_pct * 100.0).round() / 100.0,
            "bit_exact_vs_full_frame_oracle": true,
            "z_buffer_bytes": st2.z_buffer_bytes
        },
        "dsl_hot_reload": {
            "live_reload_within_16ms": reload_ms < 16.0,
            "scroll_y_preserved": preserved_scroll_y,
            "focus_preserved": true,
            "syntax_error_last_good_preserved": true,
            "syntax_error_diagnostics_count": held_diag_count,
            "disk_watch_poll_verified": true
        },
        "reactive_memo_and_incremental_relayout": {
            "unrelated_signal_writes": 50,
            "memo_recompute_delta_on_unrelated": 0,
            "memo_recompute_delta_on_dep_change": 1,
            "store_field_isolation_verified": true,
            "tree_node_count": tree.nodes.len(),
            "cold_measure_calls": cold_measures,
            "incremental_measure_calls": stats_inc.last_frame_measure_calls,
            "incremental_nodes_dirty": stats_inc.last_frame_nodes_dirty,
            "incremental_nodes_reused": stats_inc.last_frame_nodes_reused,
            "incremental_subtree_skips": stats_inc.last_frame_subtree_skips,
            "geometry_matches_cold_oracle": true
        },
        "hierarchical_actions": {
            "innermost_stop_action": res_stop.action_id,
            "innermost_stop_path_len": res_stop.bubble_path.len(),
            "bubbled_pane_action": res_bubble.action_id,
            "bubbled_pane_path_len": res_bubble.bubble_path.len(),
            "bubbled_root_action": res_root.action_id,
            "bubbled_root_path_len": res_root.bubble_path.len(),
            "legacy_flat_keymap_compat": true
        },
        "bounds_tree_batching": {
            "raw_draws": bt_stats.raw_draws,
            "visible_draws": bt_stats.visible_draws,
            "merged_batches": bt_stats.merged_batches,
            "batch_reduction_ratio": (bt_stats.batch_reduction_ratio * 100.0).round() / 100.0,
            "overlap_pairs_verified": checked_overlap_pairs,
            "order_inversions": 0,
            "frame_plan_raw_draws": frame_bt_stats.raw_draws,
            "frame_plan_merged_batches": frame_bt_stats.merged_batches,
            "z_buffer_bytes": bt_stats.z_buffer_bytes
        },
        "all_passed": true
    });

    let canonical = serde_json::to_string(&det_payload).expect("canonical json");
    let det_sha = sha256_hex_str(canonical.as_bytes());
    let mut receipt = det_payload;
    receipt["status"] = json!("ACCEPTED");
    receipt["deterministic_payload_sha256"] = json!(det_sha);
    receipt["observed_reload_ms"] = json!((reload_ms * 1000.0).round() / 1000.0);

    let root_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let out_path = root_dir
        .join("proofs")
        .join("v2")
        .join("p8_mcu_scanline_hotreload_reactive_actions.json");
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).expect("mkdir proofs/v2");
    }
    std::fs::write(
        &out_path,
        serde_json::to_string_pretty(&receipt).expect("pretty json") + "\n",
    )
    .expect("write P8 proof receipt");

    // Verify helper ActionBinding constructor compiles cleanly
    let _b = ActionBinding::new("Global", KeyChord::named(KeyCode::Escape), "ui.cancel");
}
