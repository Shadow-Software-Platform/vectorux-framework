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
    AlignMode, Direction, HeadlessGpuPresenter, JustifyMode, NativeAppHandler, SizeLength,
    TaffyLayoutEngine, UiEvent, UiNodeKind, UiTree, VelloVectorRenderer, WindowConfig,
    run_native_window,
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

fn percentile_ms(samples: &[f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let idx = (((sorted.len() - 1) as f64) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut tree = build_1000_widget_dashboard();
    let node_count = tree.nodes.len();

    if let Some(pos) = args.iter().position(|a| a == "--bench-frames") {
        let frames: usize = args
            .get(pos + 1)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(60)
            .clamp(1, 600);
        let scroll_id = tree
            .nodes
            .values()
            .find(|n| n.key == "scroll_grid")
            .map(|n| n.id)
            .expect("scroll_grid node");
        let bar0_id = tree
            .nodes
            .values()
            .find(|n| n.key == "bar_0")
            .map(|n| n.id)
            .expect("bar_0 node");

        let mut engine = TaffyLayoutEngine::new();
        let mut renderer = VelloVectorRenderer::new();
        let mut gpu = HeadlessGpuPresenter::new().expect("wgpu headless adapter");
        let z_buffer_bytes = gpu.z_buffer_bytes();

        let mut rgba_buf = Vec::new();

        // Warmup 3 frames (cold font DB + Taffy initial pass + GPU texture allocation)
        for _ in 0..3 {
            let layout = engine.compute(&tree, 1280.0, 740.0);
            let _ = renderer.render_rgba8_into(&tree, &layout, 1280, 740, 1.0, &mut rgba_buf);
            let _ = gpu
                .composite_rgba8(1280, 740, &rgba_buf)
                .expect("warmup gpu composite");
        }

        let mut layout_samples = Vec::with_capacity(frames);
        let mut render_samples = Vec::with_capacity(frames);
        let mut cpu_samples = Vec::with_capacity(frames);
        let mut gpu_samples = Vec::with_capacity(frames);
        let mut blit_samples = Vec::with_capacity(frames);
        let mut last_drawn = 0usize;

        for f in 0..frames {
            // Mutate live scroll offset & telemetry bar every frame (genuine incremental dirty update)
            if let Some(sn) = tree.get_mut(scroll_id)
                && let UiNodeKind::ScrollView { scroll_y } = &mut sn.kind
            {
                *scroll_y = ((f * 24) % 1200) as f32;
            }
            if let Some(bn) = tree.get_mut(bar0_id)
                && let UiNodeKind::Progress { value, .. } = &mut bn.kind
            {
                *value = ((f * 7 + 15) % 100) as f64;
            }

            let t0 = Instant::now();
            let layout = engine.compute(&tree, 1280.0, 740.0);
            let layout_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let (drawn, _, render_ms) =
                renderer.render_rgba8_into(&tree, &layout, 1280, 740, 1.0, &mut rgba_buf);
            let cpu_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let blit_ms = gpu
                .composite_rgba8(1280, 740, &rgba_buf)
                .expect("gpu composite");
            let total_ms = cpu_ms + blit_ms;

            layout_samples.push(layout_ms);
            render_samples.push(render_ms);
            cpu_samples.push(cpu_ms);
            gpu_samples.push(total_ms);
            blit_samples.push(blit_ms);
            last_drawn = drawn;
        }

        let layout_p95 = percentile_ms(&layout_samples, 0.95);
        let render_p95 = percentile_ms(&render_samples, 0.95);
        let cpu_p50 = percentile_ms(&cpu_samples, 0.50);
        let cpu_p95 = percentile_ms(&cpu_samples, 0.95);
        let gpu_p50 = percentile_ms(&gpu_samples, 0.50);
        let gpu_p95 = percentile_ms(&gpu_samples, 0.95);
        let blit_p95 = percentile_ms(&blit_samples, 0.95);

        println!(
            "live_dashboard_1000 BENCH: frames={frames} total_nodes={node_count} visible_nodes_drawn={last_drawn} adapter=\"{}\" layout_p95_ms={layout_p95:.2} render_p95_ms={render_p95:.2} cpu_p50_frame_ms={cpu_p50:.2} cpu_p95_frame_ms={cpu_p95:.2} gpu_p50_frame_ms={gpu_p50:.2} gpu_p95_frame_ms={gpu_p95:.2} wgpu_blit_p95_ms={blit_p95:.2} z_buffer_bytes={z_buffer_bytes}",
            gpu.adapter_name()
        );
        assert_eq!(z_buffer_bytes, 0, "Zero-Z-buffer invariant violated");
        assert!(
            cpu_p95 < 16.67,
            "VUX-STRESS-03 CPU warm p95 {cpu_p95:.2} ms exceeded 16.67 ms (60 FPS) budget"
        );
        assert!(
            gpu_p95 < 8.33,
            "VUX-STRESS-03 GPU composited warm p95 {gpu_p95:.2} ms exceeded 8.33 ms (120 FPS) budget"
        );
        return;
    }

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
