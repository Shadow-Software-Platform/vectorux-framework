#![forbid(unsafe_code)]
//! `vux` — Unified VectorUXFramework Command-Line Interface & Empirical Proof Runner
//! (`02_PRD.md` FR-10, `03_SYSTEM_ARCHITECTURE_AND_ADRS.md` §3.6).
//!
//! Zero third-party dependencies (`std` + workspace crates only), `#![forbid(unsafe_code)]`.

mod build_cmd;
mod codec_io;
mod datasets;
mod demo_cmd;
mod dsl_cmd;
mod dsl_lsp;
mod elf_audit;
mod library_cmd;
mod platform_cmd;
mod run_cmd;
mod screen_cmd;
mod serve;
mod showcase;
mod splat_cmd;
mod verify_adrs;
mod whitepaper;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use vux_bsp::{
    DataBspConfig, DataPrecision, DecodeBudget, SplitStrategy, StiefelFrame, VuxbView, encode_vuxb,
};
use vux_html::compile_html_to_scene;
use vux_math::Viewport;

use crate::codec_io::{JsonVal, sha256_hex};
use crate::datasets::{BENCH_SEED, dump_all_datasets};
use crate::elf_audit::audit_elf32_file;
use crate::showcase::{
    BackendTarget, SHOWCASE_HTML, render_all_7_backends, render_single_backend,
};
use crate::verify_adrs::{AdrSummary, AdrVerdict, run_adrs, run_verify_all};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_usage();
        return ExitCode::SUCCESS;
    }

    match dispatch(&args) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code),
        Err(msg) => {
            eprintln!("vux error: {}", msg);
            ExitCode::from(1)
        }
    }
}

fn print_usage() {
    println!(
        "VectorUXFramework CLI (vux)\n\
         \n\
         COMMANDS:\n\
           vux compile-html <in.html> [--out|-o <out.json>] [--aria <aria.json>]\n\
           vux render <in.html|showcase> --backend <braille|mono1bit|png|svg|hpgl|canvas2d|webgl2|all> [--out-dir <dir>] [-o <out>] [--width <W>] [--height <H>] [--zoom <Z>] [--tilt <DEG>]\n\
           vux bsp compress|encode <in.csv> -o <out.vuxb> [--mode lossless|lossy] [--precision f32|f64] [--strategy axis|sparse|oblique|hybrid] [--lambda <L>] [--target-rmse <E>] [--alpha <A>]\n\
           vux bsp decode <in.vuxb> -o <out.csv|out.json> [--max-alloc-mb <N>]\n\
           vux bsp query <in.vuxb> --point <v1,v2,...> | --range <min...> <max...> | --knn <v...> <K> | --aggregate <min...> <max...>\n\
           vux bsp project <in.vuxb> [--steps <S>] [--angle <RAD>] [-o <out.json>]\n\
           vux bsp dump-datasets --out-dir <dir> [--seed <S>]\n\
           vux audit-elf <file.elf>\n\
           vux verify-adrs [--out-dir|--receipt-dir <dir>] [--adr 01,02,...]\n\
           vux verify-all [--out-dir|--receipt-dir <dir>]\n\
           vux verify --suite <adr|all> [--adr 01,02,...] [--receipt-dir|--out-dir <dir>]\n\
           vux whitepaper <sync|verify> [--root <dir>]\n\
           vux serve [target.html|dir|showcase] [--port 8080] [--host 127.0.0.1] [--studio-dir studio]\n\
           vux platform [init|verify-wal] [--project <dir>] [--host 127.0.0.1] [--port 8787] [--studio-dir studio]\n\
           vux bundle <export|import|diff|push|pull> [args]\n\
           vux run <app.vuxdsl> [--width <W>] [--height <H>] [--snapshot <out.png>] [--svg <out.svg>] [--wireframe]\n\
           vux demo <web|viz3d|present3d|export-all> [--mode <math|bigdata|telemetry|overview|live3d>] [--width <W>] [--height <H>] [--snapshot <out.png>] [--svg <out.svg>] [--out-dir <dir>] [--wireframe]\n\
           vux screen <list|inspect|validate|hash|project|render|export|export-preset|migrate> [args]\n\
           vux dsl <compile|check|fix|complete|test|journey|render|codegen|lsp> [args]\n\
           vux library <catalog|template> [args]\n\
           vux sim <profiles|run|export-flipper> [--all --json] [args]\n\
           vux splat <convert|inspect|fit2d|bench> [args]\n\
           vux build --platform <android|ios> --app <app.vuxdsl|dir> --out-dir <dir> [--bundle-id <id>] [--check] [--json]"
    );
}

fn dispatch(args: &[String]) -> Result<u8, String> {
    match args[0].as_str() {
        "compile" | "compile-html" => cmd_compile_html(&args[1..]),
        "render" => cmd_render(&args[1..]),
        "bsp" => cmd_bsp(&args[1..]),
        "bsp-compress" => cmd_bsp_compress(&args[1..]),
        "bsp-decode" => cmd_bsp_decode(&args[1..]),
        "bsp-query" => cmd_bsp_query(&args[1..]),
        "bsp-project" => cmd_bsp_project(&args[1..]),
        "audit-elf" => cmd_audit_elf(&args[1..]),
        "verify-adrs" => cmd_verify_adrs(&args[1..]),
        "verify-all" => cmd_verify_all(&args[1..]),
        "verify" => cmd_verify(&args[1..]),
        "whitepaper" => cmd_whitepaper(&args[1..]),
        "screen" => screen_cmd::run_screen_cli(&args[1..]),
        "dsl" => dsl_cmd::run_dsl_cli(&args[1..]),
        "library" => library_cmd::run_library_cli(&args[1..]),
        "sim" => library_cmd::run_sim_cli(&args[1..]),
        "splat" => splat_cmd::run_splat_cli(&args[1..]),
        "build" => build_cmd::run_build_cli(&args[1..]),
        "run" => run_cmd::run_app_cli(&args[1..]),
        "demo" => demo_cmd::run_demo_cli(&args[1..]),
        "serve" => serve::run_serve_cli(&args[1..]),
        "platform" => platform_cmd::run_platform_cli(&args[1..]),
        "bundle" => platform_cmd::run_bundle_cli(&args[1..]),
        other => Err(format!("unknown subcommand '{}'", other)),
    }
}

fn cmd_whitepaper(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux whitepaper <sync|verify> [--root <dir>]".into());
    }
    let root = find_flag_val(args, &["--root"])
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    match args[0].as_str() {
        "sync" => {
            let msg = whitepaper::sync_whitepaper_and_ledger(&root)?;
            println!("{}", msg);
            Ok(0)
        }
        "verify" => {
            let msg = whitepaper::verify_whitepaper_and_ledger(&root)?;
            println!("{}", msg);
            Ok(0)
        }
        other => Err(format!("unknown whitepaper subcommand '{}'", other)),
    }
}

fn find_flag_val<'a>(args: &'a [String], names: &[&str]) -> Option<&'a str> {
    let mut i = 0;
    while i + 1 < args.len() {
        if names.contains(&args[i].as_str()) {
            return Some(args[i + 1].as_str());
        }
        i += 1;
    }
    None
}

// ============================================================================
// Command 1: compile-html / compile
// ============================================================================

fn cmd_compile_html(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux compile-html <in.html> [--out|-o <out.json>] [--aria <aria.json>]".into());
    }
    let html_src = if args[0] == "showcase" {
        SHOWCASE_HTML.to_string()
    } else {
        fs::read_to_string(&args[0]).map_err(|e| format!("failed reading '{}': {}", args[0], e))?
    };
    let width: u32 = find_flag_val(args, &["--width"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(1280);
    let height: u32 = find_flag_val(args, &["--height"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(720);
    let vp = Viewport {
        width,
        height,
        dpi_scale: 1.0,
        bit_depth: 8,
    };
    let scene = compile_html_to_scene(&html_src, vp, 0.0)
        .map_err(|e| format!("HTML compilation failed: {:?}", e))?;
    let aria_json = scene.aria_tree.to_json();

    let mut root = JsonVal::obj();
    root.insert("source".into(), JsonVal::str_val(&args[0]));
    root.insert("viewport_width".into(), JsonVal::Uint(width as u64));
    root.insert("viewport_height".into(), JsonVal::Uint(height as u64));
    root.insert("dom_node_count".into(), JsonVal::Uint(scene.dom.nodes.len() as u64));
    root.insert("primitive_count".into(), JsonVal::Uint(scene.primitives.len() as u64));
    root.insert("glyph_count".into(), JsonVal::Uint(scene.positioned_glyphs.len() as u64));
    root.insert("glyph_run_count".into(), JsonVal::Uint(scene.glyph_runs.len() as u64));
    root.insert("bsp_node_count".into(), JsonVal::Uint(scene.bsp_static.nodes.len() as u64));
    root.insert("bsp_max_depth".into(), JsonVal::Uint(scene.bsp_static.max_depth as u64));
    root.insert("aria_node_count".into(), JsonVal::Uint(scene.aria_tree.nodes.len() as u64));
    root.insert("focus_order_count".into(), JsonVal::Uint(scene.focus_order.len() as u64));
    root.insert("diagnostic_count".into(), JsonVal::Uint(scene.diagnostics.len() as u64));
    root.insert("aria_sha256".into(), JsonVal::str_val(sha256_hex(aria_json.as_bytes())));
    let summary_json = JsonVal::from_obj(root)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;

    if let Some(aria_out) = find_flag_val(args, &["--aria"]) {
        if let Some(parent) = Path::new(aria_out).parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(aria_out, &aria_json).map_err(|e| e.to_string())?;
    }
    if let Some(out_path) = find_flag_val(args, &["--out", "-o"]) {
        if let Some(parent) = Path::new(out_path).parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(out_path, &summary_json).map_err(|e| e.to_string())?;
    } else {
        print!("{}", summary_json);
    }
    Ok(0)
}

// ============================================================================
// Command 2: render (all 7 display backends!)
// ============================================================================

fn cmd_render(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux render <in.html|showcase> --backend <braille|mono1bit|png|svg|hpgl|canvas2d|webgl2|all> [--out-dir <dir>] [-o <out>]".into());
    }
    let html_src = if args[0] == "showcase" {
        SHOWCASE_HTML.to_string()
    } else {
        fs::read_to_string(&args[0]).map_err(|e| format!("failed reading '{}': {}", args[0], e))?
    };
    let backend_str = find_flag_val(args, &["--backend", "-b"]).unwrap_or("all");
    let zoom: f64 = find_flag_val(args, &["--zoom"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.0);
    let tilt_deg: f64 = find_flag_val(args, &["--tilt"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(12.0);
    let opt_w: Option<u32> = find_flag_val(args, &["--width"]).and_then(|s| s.parse().ok());
    let opt_h: Option<u32> = find_flag_val(args, &["--height"]).and_then(|s| s.parse().ok());
    let override_dims = match (opt_w, opt_h) {
        (Some(w), Some(h)) => Some((w, h)),
        _ => None,
    };

    if backend_str.eq_ignore_ascii_case("all") {
        let out_dir = PathBuf::from(find_flag_val(args, &["--out-dir", "-o"]).unwrap_or("proofs/renders"));
        let entries = render_all_7_backends(&html_src, &out_dir, override_dims, zoom, tilt_deg)
            .map_err(|e| format!("render failed: {:?}", e))?;
        for e in &entries {
            println!(
                "  [{:12}] {:32} {:>4}x{:<4} {:>8} B  z_buf={}  sha256={}..  {:.2}ms",
                e.backend.as_str(),
                e.file_name,
                e.width,
                e.height,
                e.bytes,
                e.z_buffer_bytes,
                &e.sha256[..16],
                e.render_ms
            );
        }
        return Ok(0);
    }

    let target = BackendTarget::parse(backend_str)
        .ok_or_else(|| format!("unknown backend '{}'", backend_str))?;
    let (w, h) = override_dims.unwrap_or_else(|| target.default_viewport());
    let layout_vp = Viewport {
        width: 640,
        height: 360,
        dpi_scale: 1.0,
        bit_depth: 8,
    };
    let scene = compile_html_to_scene(&html_src, layout_vp, 0.0)
        .map_err(|e| format!("HTML compile failed: {:?}", e))?;
    let out = render_single_backend(&scene, target, w, h, zoom, tilt_deg)
        .map_err(|e| format!("render failed: {:?}", e))?;

    let out_path = if let Some(p) = find_flag_val(args, &["-o", "--out"]) {
        PathBuf::from(p)
    } else if let Some(dir) = find_flag_val(args, &["--out-dir"]) {
        Path::new(dir).join(target.file_name())
    } else {
        PathBuf::from(target.file_name())
    };
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&out_path, &out.bytes).map_err(|e| e.to_string())?;
    println!(
        "rendered {} -> {} ({} bytes, z_buf={}, sha256={})",
        target.cli_name(),
        out_path.display(),
        out.bytes.len(),
        out.z_buffer_bytes,
        out.sha256_hex()
    );
    Ok(0)
}

// ============================================================================
// Command 3: bsp compress|encode|decode|query|project|dump-datasets
// ============================================================================

fn cmd_bsp(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux bsp <compress|encode|decode|query|project|dump-datasets> ...".into());
    }
    match args[0].as_str() {
        "compress" | "encode" => cmd_bsp_compress(&args[1..]),
        "decode" => cmd_bsp_decode(&args[1..]),
        "query" => cmd_bsp_query(&args[1..]),
        "project" => cmd_bsp_project(&args[1..]),
        "dump-datasets" => cmd_bsp_dump_datasets(&args[1..]),
        other => Err(format!("unknown bsp subcommand '{}'", other)),
    }
}

fn parse_csv_matrix(text: &str) -> Result<(usize, usize, Vec<f64>), String> {
    let mut rows = 0usize;
    let mut dims: Option<usize> = None;
    let mut flat = Vec::new();
    for (line_no, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|s| !s.is_empty())
            .collect();
        // Skip optional CSV header row if first token is non-numeric on line 0
        if rows == 0 && parts.first().and_then(|s| s.parse::<f64>().ok()).is_none() {
            continue;
        }
        let d = parts.len();
        if let Some(expected) = dims {
            if d != expected {
                return Err(format!(
                    "CSV dimension mismatch on line {}: expected {}, got {}",
                    line_no + 1,
                    expected,
                    d
                ));
            }
        } else {
            dims = Some(d);
        }
        for p in parts {
            let v = p
                .parse::<f64>()
                .map_err(|_| format!("invalid float '{}' on line {}", p, line_no + 1))?;
            if !v.is_finite() {
                return Err(format!("non-finite float on line {}", line_no + 1));
            }
            flat.push(v);
        }
        rows += 1;
    }
    let n = dims.ok_or_else(|| "empty CSV matrix".to_string())?;
    Ok((rows, n, flat))
}

fn parse_vec_arg(s: &str) -> Result<Vec<f64>, String> {
    s.split(',')
        .filter(|tok| !tok.trim().is_empty())
        .map(|tok| {
            tok.trim()
                .parse::<f64>()
                .map_err(|_| format!("invalid coordinate '{}'", tok))
        })
        .collect()
}

fn cmd_bsp_compress(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux bsp compress <in.csv> -o <out.vuxb> [--mode lossless|lossy] [--precision f32|f64] [--strategy axis|sparse|oblique|hybrid] [--lambda <L>] [--target-rmse <E>]".into());
    }
    let in_text = fs::read_to_string(&args[0]).map_err(|e| format!("read '{}': {}", args[0], e))?;
    let (m, n, flat) = parse_csv_matrix(&in_text)?;
    let out_path = find_flag_val(args, &["-o", "--out"]).unwrap_or("out.vuxb");
    let mode = find_flag_val(args, &["--mode"]).unwrap_or("lossless");
    let prec = match find_flag_val(args, &["--precision"]).unwrap_or("f32") {
        "f64" => DataPrecision::F64,
        _ => DataPrecision::F32,
    };
    let strategy = match find_flag_val(args, &["--strategy"]).unwrap_or("hybrid") {
        "axis" | "kd" => SplitStrategy::AxisAligned,
        "sparse" => SplitStrategy::SparseKAxis { max_k: 4 },
        "oblique" | "pca" => SplitStrategy::ObliquePca,
        _ => SplitStrategy::HybridBfos,
    };
    let lambda: f64 = find_flag_val(args, &["--lambda"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.05);
    let target_rmse: Option<f64> = find_flag_val(args, &["--target-rmse"]).and_then(|s| s.parse().ok());
    let alpha: f64 = find_flag_val(args, &["--alpha"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.15);

    let cfg = DataBspConfig {
        strategy,
        precision: prec,
        lossless: !mode.eq_ignore_ascii_case("lossy"),
        lambda,
        target_rmse,
        alpha_balance: alpha,
        store_internal_aabb: true,
        store_sha256_footer: true,
        store_stiefel_init: true,
        ..DataBspConfig::default()
    };
    let mut diags = Vec::new();
    let vuxb = encode_vuxb(&flat, m, n, &cfg, &mut diags)
        .map_err(|e| format!("VUXB encode failed: {:?}", e))?;
    let view = VuxbView::parse(&vuxb).map_err(|e| format!("VUXB verify failed: {:?}", e))?;

    if let Some(parent) = Path::new(out_path).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(out_path, &vuxb).map_err(|e| e.to_string())?;

    let mut receipt = JsonVal::obj();
    receipt.insert("output".into(), JsonVal::str_val(out_path));
    receipt.insert("records".into(), JsonVal::Uint(m as u64));
    receipt.insert("dims".into(), JsonVal::Uint(n as u64));
    receipt.insert("bytes".into(), JsonVal::Uint(vuxb.len() as u64));
    receipt.insert("leaves".into(), JsonVal::Uint(view.header().leaf_count as u64));
    receipt.insert("max_depth".into(), JsonVal::Uint(view.header().max_depth as u64));
    receipt.insert("sha256".into(), JsonVal::str_val(sha256_hex(&vuxb)));
    println!(
        "{}",
        JsonVal::from_obj(receipt)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?
    );
    Ok(0)
}

fn cmd_bsp_decode(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux bsp decode <in.vuxb> -o <out.csv> [--max-alloc-mb <N>]".into());
    }
    let bytes = fs::read(&args[0]).map_err(|e| format!("read '{}': {}", args[0], e))?;
    let max_mb: usize = find_flag_val(args, &["--max-alloc-mb"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(256);
    let budget = DecodeBudget {
        max_records: 10_000_000,
        max_alloc_bytes: max_mb.saturating_mul(1024 * 1024),
    };
    let view = VuxbView::parse(&bytes).map_err(|e| format!("VUXB parse failed: {:?}", e))?;
    let flat = view
        .decode_all(&budget)
        .map_err(|e| format!("VUXB decode failed: {:?}", e))?;
    let m = view.header().record_count as usize;
    let n = view.header().dims as usize;

    let mut csv = String::with_capacity(flat.len() * 12);
    for r in 0..m {
        for c in 0..n {
            if c > 0 {
                csv.push(',');
            }
            csv.push_str(&format!("{}", flat[r * n + c]));
        }
        csv.push('\n');
    }

    if let Some(out_path) = find_flag_val(args, &["-o", "--out"]) {
        if let Some(parent) = Path::new(out_path).parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(out_path, &csv).map_err(|e| e.to_string())?;
        println!("decoded {}x{} records -> {}", m, n, out_path);
    } else {
        print!("{}", csv);
    }
    Ok(0)
}

fn cmd_bsp_query(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux bsp query <in.vuxb> --point <v...> | --range <min...> <max...> | --knn <v...> <K> | --aggregate <min...> <max...>".into());
    }
    let bytes = fs::read(&args[0]).map_err(|e| format!("read '{}': {}", args[0], e))?;
    let view = VuxbView::parse(&bytes).map_err(|e| format!("VUXB parse failed: {:?}", e))?;
    let budget = DecodeBudget::default();
    let mut out = JsonVal::obj();

    if let Some(p_str) = find_flag_val(args, &["--point"]) {
        let pt = parse_vec_arg(p_str)?;
        let hit = view
            .query_point(&pt)
            .map_err(|e| format!("point query failed: {:?}", e))?;
        out.insert("query_type".into(), JsonVal::str_val("point"));
        if let Some(h) = hit {
            out.insert("leaf_id".into(), JsonVal::Uint(h.leaf_id as u64));
            out.insert("leaf_point_count".into(), JsonVal::Uint(h.leaf_point_count as u64));
            out.insert("depth".into(), JsonVal::Uint(h.depth as u64));
            out.insert("nodes_visited".into(), JsonVal::Uint(h.stats.nodes_visited as u64));
            out.insert("bytes_touched".into(), JsonVal::Uint(h.stats.bytes_touched as u64));
            out.insert("scan_pct".into(), JsonVal::Float(h.stats.scan_fraction() * 100.0));
        } else {
            out.insert("hit".into(), JsonVal::Null);
        }
    } else if let Some(idx) = args.iter().position(|a| a == "--range") {
        if idx + 2 >= args.len() {
            return Err("--range requires <min_csv> <max_csv>".into());
        }
        let bmin = parse_vec_arg(&args[idx + 1])?;
        let bmax = parse_vec_arg(&args[idx + 2])?;
        let (_, cnt, st) = view
            .query_range(&bmin, &bmax, &budget)
            .map_err(|e| format!("range query failed: {:?}", e))?;
        out.insert("query_type".into(), JsonVal::str_val("range"));
        out.insert("matches".into(), JsonVal::Uint(cnt as u64));
        out.insert("nodes_visited".into(), JsonVal::Uint(st.nodes_visited as u64));
        out.insert("leaves_decoded".into(), JsonVal::Uint(st.leaves_decoded as u64));
        out.insert("scan_pct".into(), JsonVal::Float(st.scan_fraction() * 100.0));
    } else if let Some(idx) = args.iter().position(|a| a == "--knn") {
        if idx + 2 >= args.len() {
            return Err("--knn requires <target_csv> <K>".into());
        }
        let target = parse_vec_arg(&args[idx + 1])?;
        let k: usize = args[idx + 2].parse().map_err(|_| "invalid K".to_string())?;
        let (hits, st) = view
            .query_knn(&target, k, &budget)
            .map_err(|e| format!("knn query failed: {:?}", e))?;
        out.insert("query_type".into(), JsonVal::str_val("knn"));
        out.insert("k_returned".into(), JsonVal::Uint(hits.len() as u64));
        out.insert(
            "distances".into(),
            JsonVal::Arr(hits.iter().map(|(d, _)| JsonVal::Float(*d)).collect()),
        );
        out.insert("nodes_visited".into(), JsonVal::Uint(st.nodes_visited as u64));
        out.insert("scan_pct".into(), JsonVal::Float(st.scan_fraction() * 100.0));
    } else if let Some(idx) = args.iter().position(|a| a == "--aggregate") {
        if idx + 2 >= args.len() {
            return Err("--aggregate requires <min_csv> <max_csv>".into());
        }
        let bmin = parse_vec_arg(&args[idx + 1])?;
        let bmax = parse_vec_arg(&args[idx + 2])?;
        let (agg, st) = view
            .query_aggregate(&bmin, &bmax)
            .map_err(|e| format!("aggregate query failed: {:?}", e))?;
        out.insert("query_type".into(), JsonVal::str_val("aggregate"));
        out.insert("count".into(), JsonVal::Uint(agg.count));
        out.insert("mean".into(), JsonVal::Arr(agg.mean.into_iter().map(JsonVal::Float).collect()));
        out.insert("variance".into(), JsonVal::Arr(agg.variance.into_iter().map(JsonVal::Float).collect()));
        out.insert("scan_pct".into(), JsonVal::Float(st.scan_fraction() * 100.0));
    } else {
        return Err("specify one of --point, --range, --knn, or --aggregate".into());
    }

    println!(
        "{}",
        JsonVal::from_obj(out)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?
    );
    Ok(0)
}

fn cmd_bsp_project(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux bsp project <in.vuxb> [--steps <S>] [--angle <RAD>] [-o <out.json>]".into());
    }
    let bytes = fs::read(&args[0]).map_err(|e| format!("read '{}': {}", args[0], e))?;
    let view = VuxbView::parse(&bytes).map_err(|e| format!("VUXB parse failed: {:?}", e))?;
    let steps: usize = find_flag_val(args, &["--steps"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let angle: f64 = find_flag_val(args, &["--angle"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.25);

    let dims = view.header().dims as usize;
    let mut frame = view
        .stiefel_init()
        .map_err(|e| format!("{:?}", e))?
        .unwrap_or(StiefelFrame::canonical(dims).map_err(|e| format!("{:?}", e))?);
    let mut tangent = vec![[0.0; 3]; dims.max(3)];
    if dims > 3 {
        tangent[3][0] = 1.0;
    } else {
        tangent[0][1] = 1.0;
        tangent[1][0] = -1.0;
    }
    for _ in 0..steps {
        frame = frame
            .evolve_geodesic(&tangent, angle)
            .map_err(|e| format!("{:?}", e))?;
    }
    let summaries = view.leaf_summaries().map_err(|e| format!("{:?}", e))?;
    let (g_mean, g_scale) = view.global_mean_and_scale();
    let mut projected = Vec::with_capacity(summaries.len());
    for s in &summaries {
        let vis = frame
            .project_leaf_visual(s.leaf_id, &s.centroid, &s.stddevs, &g_mean, &g_scale)
            .map_err(|e| format!("{:?}", e))?;
        let mut o = JsonVal::obj();
        o.insert("leaf_id".into(), JsonVal::Uint(vis.leaf_id as u64));
        o.insert(
            "pos_3d".into(),
            JsonVal::Arr(vec![
                JsonVal::Float(vis.position_3d.x),
                JsonVal::Float(vis.position_3d.y),
                JsonVal::Float(vis.position_3d.z),
            ]),
        );
        o.insert(
            "oklch".into(),
            JsonVal::Arr(vec![
                JsonVal::Float(vis.color.l),
                JsonVal::Float(vis.color.c),
                JsonVal::Float(vis.color.h),
            ]),
        );
        o.insert("eps1".into(), JsonVal::Float(vis.eps1));
        o.insert("eps2".into(), JsonVal::Float(vis.eps2));
        projected.push(JsonVal::from_obj(o));
    }
    let mut root = JsonVal::obj();
    root.insert("dims".into(), JsonVal::Uint(dims as u64));
    root.insert("steps".into(), JsonVal::Uint(steps as u64));
    root.insert("orthonormality_error".into(), JsonVal::Float(frame.orthonormality_error()));
    root.insert("projected_leaves".into(), JsonVal::Arr(projected));
    let txt = JsonVal::from_obj(root)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;
    if let Some(out_path) = find_flag_val(args, &["-o", "--out"]) {
        if let Some(parent) = Path::new(out_path).parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(out_path, &txt).map_err(|e| e.to_string())?;
    } else {
        print!("{}", txt);
    }
    Ok(0)
}

fn cmd_bsp_dump_datasets(args: &[String]) -> Result<u8, String> {
    let out_dir = PathBuf::from(find_flag_val(args, &["--out-dir", "-o"]).unwrap_or("proofs/datasets"));
    let seed: u64 = find_flag_val(args, &["--seed"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(BENCH_SEED);
    let manifest = dump_all_datasets(&out_dir, seed)
        .map_err(|e| format!("dump-datasets failed: {:?}", e))?;
    println!("dumped 7 canonical datasets to {} ({} B manifest)", out_dir.display(), manifest.len());
    Ok(0)
}

// ============================================================================
// Command 4: audit-elf
// ============================================================================

fn cmd_audit_elf(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux audit-elf <file.elf>".into());
    }
    let rep = audit_elf32_file(Path::new(&args[0]))
        .map_err(|e| format!("ELF32 audit failed on '{}': {:?}", args[0], e))?;
    let mut o = JsonVal::obj();
    o.insert("file".into(), JsonVal::str_val(&args[0]));
    o.insert("e_machine".into(), JsonVal::Uint(rep.e_machine as u64));
    o.insert("text_bytes".into(), JsonVal::Uint(rep.text_bytes));
    o.insert("rodata_bytes".into(), JsonVal::Uint(rep.rodata_bytes));
    o.insert("text_plus_rodata_bytes".into(), JsonVal::Uint(rep.text_plus_rodata_bytes()));
    o.insert("data_bytes".into(), JsonVal::Uint(rep.data_bytes));
    o.insert("bss_bytes".into(), JsonVal::Uint(rep.bss_bytes));
    o.insert("aeabi_d_count".into(), JsonVal::Uint(rep.aeabi_d_symbols.len() as u64));
    o.insert("aeabi_f_count".into(), JsonVal::Uint(rep.aeabi_f_symbols.len() as u64));
    o.insert("rust_alloc_count".into(), JsonVal::Uint(rep.rust_alloc_symbols.len() as u64));
    o.insert("clean_q16_baremetal_le_32kb".into(), JsonVal::Bool(rep.is_clean_q16_baremetal(32_768)));
    println!(
        "{}",
        JsonVal::from_obj(o)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?
    );
    Ok(0)
}

// ============================================================================
// Command 5: verify-adrs / verify-all / verify
// ============================================================================

fn parse_adr_filter(args: &[String]) -> Result<Vec<u8>, String> {
    let Some(raw) = find_flag_val(args, &["--adr"]) else {
        return Ok(Vec::new());
    };
    let mut ids = Vec::new();
    for tok in raw.split(',') {
        let n: u8 = tok
            .trim()
            .trim_start_matches("ADR-")
            .trim_start_matches("adr")
            .parse()
            .map_err(|_| format!("invalid ADR selector '{}'", tok))?;
        if !(1..=14).contains(&n) {
            return Err(format!("ADR id out of range 1..=14: {}", n));
        }
        ids.push(n);
    }
    Ok(ids)
}

fn print_adr_table(summaries: &[AdrSummary]) -> u8 {
    println!("=================================================================================================");
    println!(
        "{:<8} | {:<11} | {:<7} | {:<10} | KEY MEASURED METRICS",
        "GATE", "VERDICT", "CHECKS", "TIME"
    );
    println!("-------------------------------------------------------------------------------------------------");
    let mut any_fail = false;
    for s in summaries {
        if s.verdict == AdrVerdict::Fail {
            any_fail = true;
        }
        println!(
            "{:<8} | {:<11} | {:>2}/{:<4} | {:>7.1} ms | {} [{} sha256={}..]",
            s.gate_id,
            s.verdict.as_str(),
            s.passed_count,
            s.passed_count + s.failed_count,
            s.wall_clock_ms,
            s.headline,
            s.file_name,
            &s.deterministic_payload_sha256[..12]
        );
    }
    println!("=================================================================================================");
    if any_fail { 2 } else { 0 }
}

fn cmd_verify_adrs(args: &[String]) -> Result<u8, String> {
    let out_dir = PathBuf::from(
        find_flag_val(args, &["--out-dir", "--receipt-dir"]).unwrap_or("proofs/adr"),
    );
    let selected = parse_adr_filter(args)?;
    let summaries = run_adrs(&out_dir, &selected)
        .map_err(|e| format!("ADR verification failed: {:?}", e))?;
    Ok(print_adr_table(&summaries))
}

fn cmd_verify_all(args: &[String]) -> Result<u8, String> {
    let out_dir = PathBuf::from(
        find_flag_val(args, &["--out-dir", "--receipt-dir"]).unwrap_or("proofs"),
    );
    let diff_against = find_flag_val(args, &["--diff-against"]).map(PathBuf::from);
    let (summaries, renders) = run_verify_all(&out_dir)
        .map_err(|e| format!("verify-all failed: {:?}", e))?;
    let mut exit_code = print_adr_table(&summaries);
    println!("\nMulti-Display 7-Backend Showcase ({}/renders):", out_dir.display());
    for r in &renders {
        println!(
            "  [{:12}] {:32} {:>4}x{:<4} {:>8} B  prims={} glyphs={} z_buf={} banlist_ok={} sha256={}..",
            r.backend.as_str(),
            r.file_name,
            r.width,
            r.height,
            r.bytes,
            r.primitives_drawn,
            r.glyphs_drawn,
            r.z_buffer_bytes,
            r.js_banlist_clean,
            &r.sha256[..16]
        );
    }
    println!("JUnit XML written to {}/junit.xml", out_dir.display());

    if let Some(base_dir) = diff_against {
        println!("\nClean-Room --diff-against ({} vs {}):", out_dir.display(), base_dir.display());
        let mut diff_mismatches = 0usize;

        for s in &summaries {
            let base_path = base_dir.join("adr").join(&s.file_name);
            match whitepaper::read_json_file(&base_path) {
                Ok(base_json) => {
                    let base_sha = whitepaper::j_str(&base_json, &["deterministic_payload_sha256"]);
                    if !base_sha.is_empty() && base_sha == s.deterministic_payload_sha256 {
                        println!("  [DIFF] MATCH    adr/{} ({}..)", s.file_name, &s.deterministic_payload_sha256[..16]);
                    } else {
                        println!(
                            "  [DIFF] MISMATCH adr/{}: got {} vs base {}",
                            s.file_name, s.deterministic_payload_sha256, base_sha
                        );
                        diff_mismatches += 1;
                    }
                }
                Err(e) => {
                    println!("  [DIFF] MISSING  adr/{}: {}", s.file_name, e);
                    diff_mismatches += 1;
                }
            }
        }

        let new_manifest_path = out_dir.join("renders").join("manifest.json");
        let base_manifest_path = base_dir.join("renders").join("manifest.json");
        match (
            whitepaper::read_json_file(&new_manifest_path),
            whitepaper::read_json_file(&base_manifest_path),
        ) {
            (Ok(new_m), Ok(base_m)) => {
                let new_arr = match whitepaper::j_get(&new_m, &["backends"]) {
                    Some(crate::codec_io::JsonVal::Arr(a)) => a.as_slice(),
                    _ => &[],
                };
                let base_arr = match whitepaper::j_get(&base_m, &["backends"]) {
                    Some(crate::codec_io::JsonVal::Arr(a)) => a.as_slice(),
                    _ => &[],
                };
                if new_arr.len() != base_arr.len() || new_arr.is_empty() {
                    println!(
                        "  [DIFF] MISMATCH renders/manifest.json backend count ({} vs {})",
                        new_arr.len(),
                        base_arr.len()
                    );
                    diff_mismatches += 1;
                } else {
                    for (nb, bb) in new_arr.iter().zip(base_arr.iter()) {
                        let name_n = whitepaper::j_str(nb, &["backend"]);
                        let name_b = whitepaper::j_str(bb, &["backend"]);
                        let sha_n = whitepaper::j_str(nb, &["sha256"]);
                        let sha_b = whitepaper::j_str(bb, &["sha256"]);
                        let bytes_n = whitepaper::j_u64(nb, &["bytes"]);
                        let bytes_b = whitepaper::j_u64(bb, &["bytes"]);
                        if name_n == name_b && !sha_n.is_empty() && sha_n == sha_b && bytes_n == bytes_b {
                            println!("  [DIFF] MATCH    renders/{} ({} B, {}..)", name_n, bytes_n, &sha_n[..16]);
                        } else {
                            println!(
                                "  [DIFF] MISMATCH renders/{} vs {}: ({} B, {}) vs ({} B, {})",
                                name_n, name_b, bytes_n, sha_n, bytes_b, sha_b
                            );
                            diff_mismatches += 1;
                        }
                    }
                }
            }
            (r_new, r_base) => {
                println!("  [DIFF] MISSING  renders/manifest.json ({:?} vs {:?})", r_new.err(), r_base.err());
                diff_mismatches += 1;
            }
        }

        if diff_mismatches > 0 {
            exit_code = 2;
        }
    }

    Ok(exit_code)
}

fn cmd_verify(args: &[String]) -> Result<u8, String> {
    let suite = find_flag_val(args, &["--suite"]).unwrap_or("all");
    match suite {
        "adr" => cmd_verify_adrs(args),
        "all" => cmd_verify_all(args),
        other => Err(format!("unsupported --suite '{}' (use 'adr' or 'all')", other)),
    }
}

// ============================================================================
// CLI Round-Trip Integration Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use vux_math::VuxError;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let p = env::temp_dir().join(format!("vux_cli_test_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn cli_bsp_compress_decode_query_project_round_trip() -> Result<(), VuxError> {
        let dir = temp_test_dir("bsp_rt");
        let csv_in = dir.join("in.csv");
        let vuxb_out = dir.join("out.vuxb");
        let csv_dec = dir.join("dec.csv");
        let proj_out = dir.join("proj.json");

        let mut csv_body = String::from("x0,x1,x2,x3\n");
        for i in 0..64 {
            let f = (i as f64) * 0.25 - 8.0;
            csv_body.push_str(&format!("{},{},{},{}\n", f, f * 0.5, -f, (i % 4) as f64));
        }
        fs::write(&csv_in, &csv_body).unwrap();

        assert_eq!(
            dispatch(&[
                "bsp".into(),
                "compress".into(),
                csv_in.to_string_lossy().into(),
                "-o".into(),
                vuxb_out.to_string_lossy().into(),
                "--mode".into(),
                "lossless".into(),
                "--precision".into(),
                "f32".into(),
                "--strategy".into(),
                "hybrid".into(),
            ])
            .unwrap(),
            0
        );
        assert!(vuxb_out.is_file());

        assert_eq!(
            dispatch(&[
                "bsp".into(),
                "decode".into(),
                vuxb_out.to_string_lossy().into(),
                "-o".into(),
                csv_dec.to_string_lossy().into(),
            ])
            .unwrap(),
            0
        );
        let dec_txt = fs::read_to_string(&csv_dec).unwrap();
        let (dm, dn, dflat) = parse_csv_matrix(&dec_txt).unwrap();
        assert_eq!((dm, dn), (64, 4));
        assert_eq!(dflat.len(), 256);

        assert_eq!(
            dispatch(&[
                "bsp".into(),
                "query".into(),
                vuxb_out.to_string_lossy().into(),
                "--point".into(),
                "0.0,0.0,0.0,0.0".into(),
            ])
            .unwrap(),
            0
        );

        assert_eq!(
            dispatch(&[
                "bsp".into(),
                "project".into(),
                vuxb_out.to_string_lossy().into(),
                "--steps".into(),
                "3".into(),
                "-o".into(),
                proj_out.to_string_lossy().into(),
            ])
            .unwrap(),
            0
        );
        assert!(proj_out.is_file());

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn cli_compile_html_and_render_all_7_backends() {
        let dir = temp_test_dir("render7");
        let ir_out = dir.join("scene.json");
        let aria_out = dir.join("aria.json");
        assert_eq!(
            dispatch(&[
                "compile-html".into(),
                "showcase".into(),
                "--out".into(),
                ir_out.to_string_lossy().into(),
                "--aria".into(),
                aria_out.to_string_lossy().into(),
            ])
            .unwrap(),
            0
        );
        assert!(ir_out.is_file());
        assert!(aria_out.is_file());

        let rdir = dir.join("renders");
        assert_eq!(
            dispatch(&[
                "render".into(),
                "showcase".into(),
                "--backend".into(),
                "all".into(),
                "--out-dir".into(),
                rdir.to_string_lossy().into(),
            ])
            .unwrap(),
            0
        );
        for target in BackendTarget::ALL {
            let f = rdir.join(target.file_name());
            assert!(f.is_file(), "Missing rendered backend file {:?}", f);
            assert!(fs::metadata(&f).unwrap().len() > 0);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn native_4stage_digests_are_deterministic() {
        let a = verify_adrs::compute_4stage_canonical_digests(BENCH_SEED).unwrap();
        let b = verify_adrs::compute_4stage_canonical_digests(BENCH_SEED).unwrap();
        assert_eq!(a, b);
        for h in &a {
            assert_eq!(h.len(), 64);
        }
    }

    #[test]
    fn cli_bsp_dump_datasets_emits_all_7_binary_pairs() {
        let dir = temp_test_dir("dump_ds");
        assert_eq!(
            dispatch(&[
                "bsp".into(),
                "dump-datasets".into(),
                "--out-dir".into(),
                dir.to_string_lossy().into(),
            ])
            .unwrap(),
            0
        );
        assert!(dir.join("datasets_manifest.json").is_file());
        for id in ["a1", "a2", "a3", "a4", "b1", "b2", "b3"] {
            assert!(dir.join(format!("{}.f32.bin", id)).is_file());
            assert!(dir.join(format!("{}.f64.bin", id)).is_file());
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
