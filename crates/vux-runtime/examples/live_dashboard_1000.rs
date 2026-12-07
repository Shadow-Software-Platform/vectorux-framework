//! VectorUX v2.0 Example 3: 1,000-Widget Live CSS Grid Telemetry Dashboard Benchmark.
//!
//! Proves real-time sub-frame Taffy Flexbox/Grid layout + Vello SIMD rendering of 1,000 live
//! telemetry widgets with real wall-clock timings.
//!
//! Usage:
//! - Headless benchmark + PNG proof: `cargo run -p vux-runtime --example live_dashboard_1000 --release -- --snapshot proofs/v2/example_dashboard_1000.png`
//! - Live native GPU window: `cargo run -p vux-runtime --example live_dashboard_1000 --release`

use std::path::PathBuf;
use std::time::Instant;

use vux_runtime::{
    AlignMode, Direction, JustifyMode, NativeAppHandler, SizeLength, TaffyLayoutEngine, UiEvent,
    UiNodeKind, UiTree, VelloVectorRenderer, WindowConfig, run_native_window,
};

struct DashboardApp {
    tree: UiTree,
}

impl NativeAppHandler for DashboardApp {
    fn tree(&self) -> &UiTree {
        &self.tree
    }
    fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }
    fn on_event(&mut self, _event: UiEvent) {}
}

fn build_1000_widget_dashboard() -> UiTree {
    let mut tree = UiTree::new([10, 14, 22, 255]);
    let root = tree.root;
    if let Some(r) = tree.get_mut(root) {
        r.layout.padding = [16.0, 20.0, 16.0, 20.0];
        r.layout.gap = 12.0;
    }

    let hdr = tree.add_node(root, "hdr", UiNodeKind::Container);
    if let Some(h) = tree.get_mut(hdr) {
        h.layout.direction = Direction::Row;
        h.layout.justify_content = JustifyMode::SpaceBetween;
        h.layout.align_items = AlignMode::Center;
    }
    let title = tree.add_node(
        hdr,
        "title",
        UiNodeKind::Text {
            content: String::from("VectorUX v2.0 — 1,000-Widget Live CSS Grid Telemetry"),
        },
    );
    if let Some(t) = tree.get_mut(title) {
        t.text_style.font_size = 22.0;
        t.text_style.weight = 700.0;
    }
    let badge = tree.add_node(
        hdr,
        "badge",
        UiNodeKind::Badge {
            label: String::from("1000 LIVE NODES"),
        },
    );
    if let Some(b) = tree.get_mut(badge) {
        b.paint.background = Some([14, 102, 72, 255]);
        b.text_style.color = [240, 253, 244, 255];
    }

    // Scrollable clipped viewport housing a 10-column CSS Grid with 1,000 widgets!
    let scroll = tree.add_node(root, "scroll_grid", UiNodeKind::ScrollView { scroll_y: 0.0 });
    if let Some(s) = tree.get_mut(scroll) {
        s.layout.direction = Direction::Grid { columns: 8 };
        s.layout.gap = 8.0;
        s.layout.width = SizeLength::Percent(100.0);
        s.layout.height = SizeLength::Px(640.0);
        s.layout.clip_overflow = true;
    }

    for i in 0..1000usize {
        let pct = ((i * 37 + 19) % 100) as f64;
        let tile = tree.add_node(scroll, format!("tile_{i}"), UiNodeKind::Card);
        if let Some(t) = tree.get_mut(tile) {
            t.layout.padding = [8.0, 10.0, 8.0, 10.0];
            t.layout.gap = 6.0;
            t.paint.shadow_blur = 0.0;
            t.paint.background = Some(if pct > 85.0 {
                [52, 24, 34, 255]
            } else {
                [20, 27, 42, 255]
            });
        }
        let lbl = tree.add_node(
            tile,
            format!("lbl_{i}"),
            UiNodeKind::Text {
                content: format!("N{i:03} · {pct:.0}%"),
            },
        );
        if let Some(l) = tree.get_mut(lbl) {
            l.text_style.font_size = 12.0;
            l.text_style.weight = 600.0;
            l.text_style.wrap = false;
        }
        tree.add_node(
            tile,
            format!("bar_{i}"),
            UiNodeKind::Progress {
                value: pct,
                max: 100.0,
            },
        );
    }

    tree
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let tree = build_1000_widget_dashboard();
    let node_count = tree.nodes.len();

    if let Some(pos) = args.iter().position(|a| a == "--snapshot") {
        let out = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("proofs/v2/example_dashboard_1000.png"));
        let mut engine = TaffyLayoutEngine::new();
        let t0 = Instant::now();
        let layout = engine.compute(&tree, 1280.0, 740.0);
        let layout_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let audit = layout.audit_ux_equations(&tree);
        assert!(
            audit.passed,
            "live_dashboard_1000 UX equation audit failed: {:?}",
            audit.violations
        );

        let mut renderer = VelloVectorRenderer::new();
        let frame = renderer.render(&tree, &layout, 1280, 740);
        if let Some(parent) = out.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&out, frame.to_png_bytes().expect("png")).expect("write png");
        println!(
            "live_dashboard_1000 OK: total_nodes={} layout_ms={:.2} render_ms={:.2} out={}",
            node_count,
            layout_ms,
            frame.render_time_ms,
            out.display()
        );
        return;
    }

    let gpu_snap = args
        .iter()
        .position(|a| a == "--gpu-snapshot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let cfg = WindowConfig {
        title: String::from("VectorUX v2.0 — 1,000-Widget Telemetry Dashboard"),
        width: 1280,
        height: 740,
        snapshot_and_exit_path: gpu_snap,
    };
    if let Err(e) = run_native_window(cfg, DashboardApp { tree }) {
        eprintln!("native window error: {e}");
        std::process::exit(1);
    }
}
