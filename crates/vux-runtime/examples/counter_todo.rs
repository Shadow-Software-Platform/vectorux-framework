//! VectorUX v2.0 Example 1 (Declarative `VUX-SPEC-10`): Counter & Todo App (< 95 LOC).
//! Usage: `--snapshot <png>` | `--gpu-snapshot <png>` | native window (no args).

use std::path::PathBuf;
use vux_runtime::prelude::*;

struct CounterTodoApp {
    count: i64,
    tasks: Vec<(String, bool)>,
}

impl CounterTodoApp {
    fn new() -> Self {
        Self {
            count: 3,
            tasks: vec![
                ("Compile Tier-0 #![no_std] math & font kernel".into(), true),
                ("Verify Pre-Render GenUI Equation Gate (WCAG 2.2 AA)".into(), true),
                ("Present live wgpu + Vello SIMD frame on Windows UIA".into(), false),
            ],
        }
    }
}

impl VuxApp for CounterTodoApp {
    type Message = ();

    fn view(&self, ctx: &ViewContext<'_>) -> Element {
        let done = self.tasks.iter().filter(|(_, d)| *d).count();
        col()
            .key("root").pad_xy(26.0, 22.0).gap(16.0)
            .child(
                row().key("header_row").justify(JustifyMode::SpaceBetween)
                    .child(heading("VectorUX v2.0 — Counter & Todo").key("title").font_size(24.0))
                    .child(badge(format!("{done}/{} DONE", self.tasks.len())).key("progress_badge").bg(ctx.theme.success).text_color(ctx.theme.success_ink)),
            )
            .child(
                card().key("counter_card").child(
                    row().key("counter_row").gap(12.0).justify(JustifyMode::SpaceBetween)
                        .child(text(format!("Active Deployments: {}", self.count)).key("counter_label").font_size(18.0).font_weight(600.0))
                        .child(
                            row().key("btn_group").gap(10.0)
                                .child(button_secondary("− Decrement", "counter.dec").key("dec_btn"))
                                .child(button("+ Increment", "counter.inc").key("inc_btn")),
                        ),
                ),
            )
            .child(
                card().key("todo_card")
                    .child(text("Release Verification Checklist").key("todo_hdr").font_size(16.0).font_weight(600.0).text_color(ctx.theme.ink_muted))
                    .children(self.tasks.iter().enumerate().map(|(i, (lbl, chk))| {
                        checkbox(lbl.clone(), *chk).key(format!("task_{i}")).min_size(28.0, 32.0)
                    })),
            )
    }

    fn update(&mut self, _msg: (), _cmds: &mut CommandQueue<()>) {}

    fn on_ui_event(&mut self, event: UiEvent, _cmds: &mut CommandQueue<()>) {
        match event {
            UiEvent::Click { action_id, .. } if action_id == "counter.inc" => self.count += 1,
            UiEvent::Click { action_id, .. } if action_id == "counter.dec" => self.count -= 1,
            UiEvent::Toggle { node_id, checked } => {
                if let Some(item) = self.tasks.get_mut((node_id as usize).saturating_sub(13)) {
                    item.1 = checked;
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--snapshot") {
        let out = args.get(pos + 1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("proofs/v2/example_counter_todo.png"));
        let mut h = AppTestHarness::new(CounterTodoApp::new(), 820, 460);
        assert!(h.click_key("inc_btn"));
        let audit = h.audit_ux();
        assert!(audit.passed, "UX audit failed: {:?}", audit.violations);
        let frame = h.render_solid();
        if let Some(p) = out.parent() { let _ = std::fs::create_dir_all(p); }
        std::fs::write(&out, frame.to_png_bytes().expect("png")).expect("write snapshot");
        println!("counter_todo snapshot OK: path={} count={} nodes={} render_ms={:.2}", out.display(), h.app().count, audit.checked_nodes, frame.render_time_ms);
        return;
    }
    let gpu_snap = args.iter().position(|a| a == "--gpu-snapshot").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let cfg = WindowConfig { title: "VectorUX v2.0 — Counter & Todo".into(), width: 820, height: 460, snapshot_and_exit_path: gpu_snap };
    if let Err(e) = run_vux_app(cfg, CounterTodoApp::new()) { eprintln!("native window error: {e}"); std::process::exit(1); }
}
