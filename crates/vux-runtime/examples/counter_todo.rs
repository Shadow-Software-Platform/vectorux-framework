//! VectorUX v2.0 Example 1: Interactive Reactive Counter & Todo App (`winit` + `wgpu` + `taffy` +
//! `parley` + `vello_cpu` + `accesskit`).
//!
//! Usage:
//! - Interactive native OS window: `cargo run -p vux-runtime --example counter_todo --release`
//! - Real live GPU window snapshot: `cargo run -p vux-runtime --example counter_todo --release -- --gpu-snapshot proofs/v2/example_counter_todo_gpu.png`
//! - Headless CI snapshot: `cargo run -p vux-runtime --example counter_todo --release -- --snapshot proofs/v2/example_counter_todo.png`

use std::path::PathBuf;

use vux_runtime::{
    AlignMode, Direction, GradientPaint, JustifyMode, NativeAppHandler, SizeLength,
    TaffyLayoutEngine, UiEvent, UiNodeKind, UiTree, VelloVectorRenderer, WindowConfig,
    run_native_window,
};

struct CounterTodoApp {
    count: i64,
    tasks: Vec<(String, bool)>,
    tree: UiTree,
}

impl CounterTodoApp {
    fn new() -> Self {
        let mut app = Self {
            count: 3,
            tasks: vec![
                ("Compile Tier-0 #![no_std] math & font kernel".into(), true),
                ("Verify Pre-Render GenUI Equation Gate (WCAG 2.2 AA)".into(), true),
                ("Present live wgpu + Vello SIMD frame on Windows UIA".into(), false),
            ],
            tree: UiTree::new([12, 16, 26, 255]),
        };
        app.rebuild_tree();
        app
    }

    fn rebuild_tree(&mut self) {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let root = tree.root;
        if let Some(r) = tree.get_mut(root) {
            r.layout.padding = [22.0, 26.0, 22.0, 26.0];
            r.layout.gap = 16.0;
        }

        // Header Row
        let header = tree.add_node(root, "header_row", UiNodeKind::Container);
        if let Some(h) = tree.get_mut(header) {
            h.layout.direction = Direction::Row;
            h.layout.justify_content = JustifyMode::SpaceBetween;
            h.layout.align_items = AlignMode::Center;
        }
        let title = tree.add_node(
            header,
            "title",
            UiNodeKind::Text {
                content: String::from("VectorUX v2.0 — Counter & Todo"),
            },
        );
        if let Some(t) = tree.get_mut(title) {
            t.text_style.font_size = 24.0;
            t.text_style.weight = 700.0;
        }
        let done_count = self.tasks.iter().filter(|(_, d)| *d).count();
        let badge = tree.add_node(
            header,
            "progress_badge",
            UiNodeKind::Badge {
                label: format!("{done_count}/{} DONE", self.tasks.len()),
            },
        );
        if let Some(b) = tree.get_mut(badge) {
            b.paint.background = Some([14, 102, 72, 255]);
            b.text_style.color = [240, 253, 244, 255];
        }

        // Counter Card
        let counter_card = tree.add_node(root, "counter_card", UiNodeKind::Card);
        let counter_row = tree.add_node(counter_card, "counter_row", UiNodeKind::Container);
        if let Some(cr) = tree.get_mut(counter_row) {
            cr.layout.direction = Direction::Row;
            cr.layout.gap = 12.0;
            cr.layout.align_items = AlignMode::Center;
            cr.layout.justify_content = JustifyMode::SpaceBetween;
        }
        let counter_lbl = tree.add_node(
            counter_row,
            "counter_label",
            UiNodeKind::Text {
                content: format!("Active Deployments: {}", self.count),
            },
        );
        if let Some(l) = tree.get_mut(counter_lbl) {
            l.text_style.font_size = 18.0;
            l.text_style.weight = 600.0;
        }
        let btn_group = tree.add_node(counter_row, "btn_group", UiNodeKind::Container);
        if let Some(bg) = tree.get_mut(btn_group) {
            bg.layout.direction = Direction::Row;
            bg.layout.gap = 10.0;
        }
        let dec = tree.add_node(
            btn_group,
            "dec_btn",
            UiNodeKind::Button {
                label: String::from("− Decrement"),
                action_id: String::from("counter.dec"),
            },
        );
        if let Some(b) = tree.get_mut(dec) {
            b.paint.background = Some([48, 58, 82, 255]);
            b.paint.gradient = None;
        }
        let inc = tree.add_node(
            btn_group,
            "inc_btn",
            UiNodeKind::Button {
                label: String::from("+ Increment"),
                action_id: String::from("counter.inc"),
            },
        );
        if let Some(b) = tree.get_mut(inc) {
            b.paint.gradient = Some(GradientPaint {
                start: [56, 128, 248, 255],
                end: [32, 90, 212, 255],
                angle_deg: 180.0,
            });
        }

        // Todo List Card
        let todo_card = tree.add_node(root, "todo_card", UiNodeKind::Card);
        let todo_hdr = tree.add_node(
            todo_card,
            "todo_hdr",
            UiNodeKind::Text {
                content: String::from("Release Verification Checklist"),
            },
        );
        if let Some(th) = tree.get_mut(todo_hdr) {
            th.text_style.font_size = 16.0;
            th.text_style.weight = 600.0;
            th.text_style.color = [184, 200, 228, 255];
        }
        for (idx, (label, checked)) in self.tasks.iter().enumerate() {
            let chk = tree.add_node(
                todo_card,
                format!("task_{idx}"),
                UiNodeKind::Checkbox {
                    label: label.clone(),
                    checked: *checked,
                },
            );
            if let Some(c) = tree.get_mut(chk) {
                c.layout.min_height = SizeLength::Px(32.0);
            }
        }

        self.tree = tree;
    }
}

impl NativeAppHandler for CounterTodoApp {
    fn tree(&self) -> &UiTree {
        &self.tree
    }

    fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }

    fn on_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Click { action_id, .. } => {
                if action_id == "counter.inc" {
                    self.count += 1;
                    self.rebuild_tree();
                } else if action_id == "counter.dec" {
                    self.count -= 1;
                    self.rebuild_tree();
                }
            }
            UiEvent::Toggle { node_id, checked } => {
                if let Some(key) = self.tree.get(node_id).map(|n| n.key.clone())
                    && let Some(idx_str) = key.strip_prefix("task_")
                    && let Ok(idx) = idx_str.parse::<usize>()
                    && let Some(item) = self.tasks.get_mut(idx)
                {
                    item.1 = checked;
                    self.rebuild_tree();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut app = CounterTodoApp::new();

    if let Some(pos) = args.iter().position(|a| a == "--snapshot") {
        let out = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("proofs/v2/example_counter_todo.png"));
        // Exercise live interactive state mutation before snapshotting!
        app.on_event(UiEvent::Click {
            node_id: 0,
            action_id: String::from("counter.inc"),
        });
        let mut engine = TaffyLayoutEngine::new();
        let layout = engine.compute(app.tree(), 820.0, 460.0);
        let audit = layout.audit_ux_equations(app.tree());
        assert!(audit.passed, "UX equation audit failed: {:?}", audit.violations);
        let mut renderer = VelloVectorRenderer::new();
        let frame = renderer.render(app.tree(), &layout, 820, 460);
        if let Some(parent) = out.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&out, frame.to_png_bytes().expect("png")).expect("write snapshot");
        println!(
            "counter_todo snapshot OK: path={} count={} nodes={} render_ms={:.2}",
            out.display(),
            app.count,
            audit.checked_nodes,
            frame.render_time_ms
        );
        return;
    }

    let gpu_snap = args
        .iter()
        .position(|a| a == "--gpu-snapshot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);

    let cfg = WindowConfig {
        title: String::from("VectorUX v2.0 — Counter & Todo"),
        width: 820,
        height: 460,
        snapshot_and_exit_path: gpu_snap,
    };
    if let Err(e) = run_native_window(cfg, app) {
        eprintln!("native window error: {e}");
        std::process::exit(1);
    }
}
