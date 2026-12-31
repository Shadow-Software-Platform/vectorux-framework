#![forbid(unsafe_code)]
//! `bench_10k_interactive` — Deterministic Warm High-Entity Interactive Benchmark (`VUX-SPEC-13` §5.1.2).
//!
//! Constructs a dense enterprise UI combining:
//! - A `10,000`-row virtualized editable `UiNodeKind::Table`,
//! - A `10,000`-item virtualized `UiNodeKind::ScrollView` of interactive rows, and
//! - A live `SpringStepperQ30`-driven `RenderTransform2D` via `MotionController`.
//!
//! Executes `5` warmup frames + `60` measured warm frames mutating scroll offsets along the
//! affine-only path (`apply_scroll_2d_affine`), advancing spring `RenderTransform2D`, running live
//! pointer hit-testing (`hit_test_interactive_2d`), rendering into RGBA8 via `VelloVectorRenderer`
//! (exercising the geometry-keyed `BezPath` cache), and compositing onto `HeadlessGpuPresenter`
//! (`depth_stencil: None`, `z_buffer_bytes == 0`).
//!
//! Usage:
//!   cargo run --release -p vux-runtime --example bench_10k_interactive -- -o proofs/perf/high_entity_10k_interactive.json [--json]

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use serde::Serialize;
use vux_math::{Sha256Hasher, SpringParams};
use vux_runtime::prelude::*;
use vux_runtime::{
    AnimProperty, HeadlessGpuPresenter, MotionController, RenderMode, TableColumn,
    TaffyLayoutEngine, UiNodeKind, VelloVectorRenderer,
};

#[derive(Debug, Serialize)]
struct Bench10kReceipt {
    schema_version: String,
    gate_id: String,
    viewport_width: u16,
    viewport_height: u16,
    table_rows: usize,
    scroll_items: usize,
    total_interactive_entities: usize,
    warmup_frames: usize,
    measured_frames: usize,
    cold_solve_us: u64,
    full_taffy_solves_total: u64,
    full_taffy_solves_during_warm: u64,
    affine_fast_paths_during_warm: u64,
    path_cache_entries: usize,
    z_buffer_bytes: usize,
    gpu_adapter: String,
    visible_nodes_drawn_last: usize,
    visible_glyphs_drawn_last: usize,
    hit_test_hits: usize,
    hit_test_p50_us: f64,
    hit_test_p95_us: f64,
    cpu_p50_ms: f64,
    cpu_p95_ms: f64,
    cpu_p99_ms: f64,
    cpu_mean_ms: f64,
    gpu_p50_ms: f64,
    gpu_p95_ms: f64,
    gpu_p99_ms: f64,
    gpu_mean_ms: f64,
    final_frame_sha256: String,
    passed: bool,
    deterministic_schema_version: String,
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (((sorted.len() - 1) as f64) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn find_flag<'a>(args: &'a [String], names: &[&str]) -> Option<&'a str> {
    let mut i = 0;
    while i < args.len() {
        for &k in names {
            if args[i] == k && i + 1 < args.len() {
                return Some(args[i + 1].as_str());
            }
            if let Some(rest) = args[i].strip_prefix(k)
                && let Some(val) = rest.strip_prefix('=')
            {
                return Some(val);
            }
        }
        i += 1;
    }
    None
}

fn build_10k_enterprise_tree(theme: &Theme, table_rows: usize, scroll_items: usize) -> UiTree {
    let columns = vec![
        TableColumn::new("ID", 84.0),
        TableColumn::new("Cluster", 140.0),
        TableColumn::new("Latency", 100.0),
        TableColumn::new("Status", 120.0),
    ];
    let mut rows = Vec::with_capacity(table_rows);
    for i in 0..table_rows {
        rows.push(vec![
            format!("TX-{i:05}"),
            format!("US-EAST-{}", (i % 16) + 1),
            format!("{:.2} ms", 0.40 + ((i % 97) as f64) * 0.07),
            if i % 11 == 0 {
                String::from("WARN")
            } else {
                String::from("OK")
            },
        ]);
    }

    let mut scroll_children = Vec::with_capacity(scroll_items);
    for i in 0..scroll_items {
        scroll_children.push(
            button(
                format!("Item #{i:05} · Node Telemetry Active"),
                format!("select_item_{i}"),
            )
            .key(format!("scroll_item_{i}"))
            .width_pct(100.0)
            .height_px(32.0)
            .radius(6.0),
        );
    }

    let root = col()
        .key("root_10k")
        .width_pct(100.0)
        .height_pct(100.0)
        .pad(12.0)
        .gap(10.0)
        .child(
            row()
                .key("hdr_row")
                .width_pct(100.0)
                .height_px(44.0)
                .gap(12.0)
                .child(
                    card()
                        .key("spring_banner")
                        .width_px(340.0)
                        .height_px(42.0)
                        .radius(8.0)
                        .child(
                            heading("VUX 10k Interactive Enterprise Bench")
                                .key("hdr_title"),
                        ),
                )
                .child(
                    badge("10,000 Rows + 10,000 Scroll Items")
                        .key("hdr_badge"),
                ),
        )
        .child(
            row()
                .key("split_body")
                .width_pct(100.0)
                .height_px(630.0)
                .gap(12.0)
                .child(
                    table(columns, rows)
                        .key("enterprise_table_10k")
                        .width_px(520.0)
                        .height_px(630.0)
                        .radius(8.0),
                )
                .child(
                    scroll_view()
                        .key("enterprise_scroll_10k")
                        .grow(1.0)
                        .height_px(630.0)
                        .gap(4.0)
                        .pad(6.0)
                        .children(scroll_children),
                ),
        );

    let mut tree = root.build_tree(theme);
    if let Some(tid) = tree.find_by_key("enterprise_table_10k")
        && let Some(node) = tree.get_mut(tid)
        && let UiNodeKind::Table { editable, .. } = &mut node.kind
    {
        *editable = true;
    }
    tree
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let out_path = find_flag(&args, &["-o", "--out"]);
    let want_json = args.iter().any(|a| a == "--json");

    let width: u16 = 1280;
    let height: u16 = 720;
    let table_rows: usize = 10_000;
    let scroll_items: usize = 10_000;
    let warmup_frames: usize = 5;
    let measured_frames: usize = 60;

    let theme = Theme::obsidian();
    let mut tree = build_10k_enterprise_tree(&theme, table_rows, scroll_items);

    let table_id = tree
        .find_by_key("enterprise_table_10k")
        .expect("enterprise_table_10k node");
    let scroll_id = tree
        .find_by_key("enterprise_scroll_10k")
        .expect("enterprise_scroll_10k node");
    let banner_id = tree
        .find_by_key("spring_banner")
        .expect("spring_banner node");

    let spring_params = SpringParams {
        omega0: 18.0,
        zeta: 0.78,
        eps_pos: 1.0e-3,
        eps_vel: 1.0e-3,
    };
    let mut motion = MotionController::new();
    let _ = motion.set_spring_target(
        banner_id,
        AnimProperty::TranslateX,
        spring_params,
        0.0,
        14.0,
        1.0 / 60.0,
    );

    let mut layout = TaffyLayoutEngine::new();
    let mut renderer = VelloVectorRenderer::new();
    renderer.set_render_mode(RenderMode::Solid);

    let mut gpu = match HeadlessGpuPresenter::new() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("bench_10k_interactive error: {e}");
            return ExitCode::from(1);
        }
    };

    // Cold solve (frame 0): runs Taffy once and caches geometry baseline
    let mut computed = layout.compute(&tree, width as f32, height as f32);
    let cold_stats = layout.stats();
    let cold_solve_us = cold_stats.last_compute_us;
    let max_table_y = computed.scroll_max_y.get(&table_id).copied().unwrap_or(0.0);
    let max_scroll_y = computed.scroll_max_y.get(&scroll_id).copied().unwrap_or(0.0);
    let scroll_rect = computed.rects.get(&scroll_id).copied().expect("scroll rect");

    let mut rgba8 = vec![0u8; (width as usize) * (height as usize) * 4];
    let _ = renderer.render_rgba8_into(&tree, &computed, width, height, 1.0, &mut rgba8);
    if let Err(e) = gpu.composite_rgba8(width as u32, height as u32, &rgba8) {
        eprintln!("bench_10k_interactive cold GPU composite failed: {e}");
        return ExitCode::from(1);
    }

    // Warmup frames (excluded from measured percentiles)
    let mut hit_x = scroll_rect.x + 80.0;
    let mut hit_y = scroll_rect.y + 48.0;
    for w_idx in 0..warmup_frames {
        let dy = 36.0;
        let _ = tree.apply_scroll_2d_affine(scroll_id, 0.0, dy, 0.0, max_scroll_y);
        let _ = tree.apply_scroll_2d_affine(table_id, 0.0, 28.0, 0.0, max_table_y);
        if w_idx % 2 == 0 {
            let _ = motion.set_spring_target(
                banner_id,
                AnimProperty::TranslateX,
                spring_params,
                0.0,
                18.0,
                1.0 / 60.0,
            );
        } else {
            let _ = motion.set_spring_target(
                banner_id,
                AnimProperty::TranslateX,
                spring_params,
                18.0,
                4.0,
                1.0 / 60.0,
            );
        }
        let _ = motion.step(&mut tree, 1.0 / 60.0);
        computed = layout.compute(&tree, width as f32, height as f32);
        let _ = computed.hit_test_interactive_2d(&tree, hit_x, hit_y);
        let _ = renderer.render_rgba8_into(&tree, &computed, width, height, 1.0, &mut rgba8);
        if let Err(e) = gpu.composite_rgba8(width as u32, height as u32, &rgba8) {
            eprintln!("bench_10k_interactive warmup GPU composite failed: {e}");
            return ExitCode::from(1);
        }
    }

    let stats_before_warm = layout.stats();
    let mut cpu_samples_ms = Vec::with_capacity(measured_frames);
    let mut layout_samples_ms = Vec::with_capacity(measured_frames);
    let mut render_samples_ms = Vec::with_capacity(measured_frames);
    let mut gpu_samples_ms = Vec::with_capacity(measured_frames);
    let mut hit_samples_us = Vec::with_capacity(measured_frames);
    let mut hit_test_hits = 0usize;
    let mut last_nodes_drawn = 0usize;
    let mut last_glyphs_drawn = 0usize;

    for f_idx in 0..measured_frames {
        let t_cpu = Instant::now();
        let dy = if f_idx < 30 { 72.0 } else { -56.0 };
        let _ = tree.apply_scroll_2d_affine(scroll_id, 0.0, dy, 0.0, max_scroll_y);
        let _ = tree.apply_scroll_2d_affine(table_id, 0.0, dy * 0.5, 0.0, max_table_y);
        if f_idx % 10 == 0 {
            let target = if (f_idx / 10) % 2 == 0 { 22.0 } else { 0.0 };
            let _ = motion.set_spring_target(
                banner_id,
                AnimProperty::TranslateX,
                spring_params,
                0.0,
                target,
                1.0 / 60.0,
            );
        }
        let _ = motion.step(&mut tree, 1.0 / 60.0);
        let t_lay = Instant::now();
        computed = layout.compute(&tree, width as f32, height as f32);
        layout_samples_ms.push(t_lay.elapsed().as_secs_f64() * 1000.0);

        hit_x = scroll_rect.x + 60.0 + ((f_idx % 5) as f32) * 24.0;
        hit_y = scroll_rect.y + 42.0 + ((f_idx % 8) as f32) * 36.0;
        let t_hit = Instant::now();
        let hit = computed.hit_test_interactive_2d(&tree, hit_x, hit_y);
        let hit_us = t_hit.elapsed().as_secs_f64() * 1_000_000.0;
        hit_samples_us.push(hit_us);
        if hit.is_some() {
            hit_test_hits += 1;
        }

        let t_ren = Instant::now();
        let (nd, gd, _) =
            renderer.render_rgba8_into(&tree, &computed, width, height, 1.0, &mut rgba8);
        render_samples_ms.push(t_ren.elapsed().as_secs_f64() * 1000.0);
        last_nodes_drawn = nd;
        last_glyphs_drawn = gd;
        let cpu_ms = t_cpu.elapsed().as_secs_f64() * 1000.0;
        cpu_samples_ms.push(cpu_ms);

        let gpu_ms = match gpu.composite_rgba8(width as u32, height as u32, &rgba8) {
            Ok(ms) => ms,
            Err(e) => {
                eprintln!("bench_10k_interactive warm GPU composite failed: {e}");
                return ExitCode::from(1);
            }
        };
        gpu_samples_ms.push(gpu_ms);
    }

    let stats_after_warm = layout.stats();
    let full_taffy_solves_during_warm = stats_after_warm
        .full_taffy_solves
        .saturating_sub(stats_before_warm.full_taffy_solves);
    let affine_fast_paths_during_warm = stats_after_warm
        .affine_fast_paths
        .saturating_sub(stats_before_warm.affine_fast_paths);

    cpu_samples_ms.sort_by(|a, b| a.total_cmp(b));
    layout_samples_ms.sort_by(|a, b| a.total_cmp(b));
    render_samples_ms.sort_by(|a, b| a.total_cmp(b));
    gpu_samples_ms.sort_by(|a, b| a.total_cmp(b));
    hit_samples_us.sort_by(|a, b| a.total_cmp(b));

    let layout_p95_ms = percentile(&layout_samples_ms, 0.95);
    let render_p95_ms = percentile(&render_samples_ms, 0.95);

    let cpu_p50_ms = percentile(&cpu_samples_ms, 0.50);
    let cpu_p95_ms = percentile(&cpu_samples_ms, 0.95);
    let cpu_p99_ms = percentile(&cpu_samples_ms, 0.99);
    let cpu_mean_ms = cpu_samples_ms.iter().sum::<f64>() / (cpu_samples_ms.len() as f64);

    let gpu_p50_ms = percentile(&gpu_samples_ms, 0.50);
    let gpu_p95_ms = percentile(&gpu_samples_ms, 0.95);
    let gpu_p99_ms = percentile(&gpu_samples_ms, 0.99);
    let gpu_mean_ms = gpu_samples_ms.iter().sum::<f64>() / (gpu_samples_ms.len() as f64);

    let hit_test_p50_us = percentile(&hit_samples_us, 0.50);
    let hit_test_p95_us = percentile(&hit_samples_us, 0.95);

    let mut hasher = Sha256Hasher::new();
    hasher.update(&rgba8);
    let digest = hasher.finalize();
    let mut final_frame_sha256 = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut final_frame_sha256, "{b:02x}");
    }

    let path_cache_entries = renderer.path_cache_len();
    let z_buffer_bytes = gpu.z_buffer_bytes();
    let passed = full_taffy_solves_during_warm == 0
        && affine_fast_paths_during_warm == measured_frames as u64
        && z_buffer_bytes == 0
        && path_cache_entries > 0
        && hit_test_hits > 0
        && cpu_p95_ms < 8.33
        && gpu_p95_ms < 8.33;

    let receipt = Bench10kReceipt {
        schema_version: String::from("vux-perf-10k-interactive/v1"),
        gate_id: String::from("VUX-SPEC-13-P3-HIGH-ENTITY-10K-INTERACTIVE"),
        viewport_width: width,
        viewport_height: height,
        table_rows,
        scroll_items,
        total_interactive_entities: table_rows + scroll_items,
        warmup_frames,
        measured_frames,
        cold_solve_us,
        full_taffy_solves_total: stats_after_warm.full_taffy_solves,
        full_taffy_solves_during_warm,
        affine_fast_paths_during_warm,
        path_cache_entries,
        z_buffer_bytes,
        gpu_adapter: gpu.adapter_name().to_string(),
        visible_nodes_drawn_last: last_nodes_drawn,
        visible_glyphs_drawn_last: last_glyphs_drawn,
        hit_test_hits,
        hit_test_p50_us: round3(hit_test_p50_us),
        hit_test_p95_us: round3(hit_test_p95_us),
        cpu_p50_ms: round3(cpu_p50_ms),
        cpu_p95_ms: round3(cpu_p95_ms),
        cpu_p99_ms: round3(cpu_p99_ms),
        cpu_mean_ms: round3(cpu_mean_ms),
        gpu_p50_ms: round3(gpu_p50_ms),
        gpu_p95_ms: round3(gpu_p95_ms),
        gpu_p99_ms: round3(gpu_p99_ms),
        gpu_mean_ms: round3(gpu_mean_ms),
        final_frame_sha256,
        passed,
        deterministic_schema_version: String::from("vux-perf-10k-interactive/v1"),
    };

    let json = serde_json::to_string_pretty(&receipt).expect("serialize Bench10kReceipt");
    if let Some(out) = out_path {
        let p = Path::new(out);
        if let Some(parent) = p.parent()
            && !parent.as_os_str().is_empty()
            && let Err(e) = fs::create_dir_all(parent)
        {
            eprintln!("mkdir '{}' failed: {e}", parent.display());
            return ExitCode::from(1);
        }
        if let Err(e) = fs::write(p, format!("{json}\n")) {
            eprintln!("write '{}' failed: {e}", p.display());
            return ExitCode::from(1);
        }
    }

    if want_json {
        println!("{json}");
    } else {
        println!(
            "bench_10k_interactive: {} rows + {} scroll items | warm taffy_solves={} affine_fast_paths={} | cpu p50={:.3} ms p95={:.3} ms (layout_p95={:.3} ms render_p95={:.3} ms) | gpu p50={:.3} ms p95={:.3} ms | hit p95={:.1} us ({}/{}) | path_cache={} | z_buf=0 B | passed={}",
            receipt.table_rows,
            receipt.scroll_items,
            receipt.full_taffy_solves_during_warm,
            receipt.affine_fast_paths_during_warm,
            receipt.cpu_p50_ms,
            receipt.cpu_p95_ms,
            layout_p95_ms,
            render_p95_ms,
            receipt.gpu_p50_ms,
            receipt.gpu_p95_ms,
            receipt.hit_test_p95_us,
            receipt.hit_test_hits,
            receipt.measured_frames,
            receipt.path_cache_entries,
            receipt.passed,
        );
    }

    if passed {
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "bench_10k_interactive FAILED gate: taffy_warm={} affine_warm={} cpu_p95={:.3}ms gpu_p95={:.3}ms hit_hits={} path_cache={}",
            receipt.full_taffy_solves_during_warm,
            receipt.affine_fast_paths_during_warm,
            receipt.cpu_p95_ms,
            receipt.gpu_p95_ms,
            receipt.hit_test_hits,
            receipt.path_cache_entries,
        );
        ExitCode::from(1)
    }
}
