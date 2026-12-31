#![forbid(unsafe_code)]
//! `vux dsl` — Comprehensive VectorUX DSL Compiler, Checker, QuickFixer, Autocomplete,
//! Headless Equation Testing VM Runner, Navigation FSM Auditor, Multi-Backend Renderer & LSP
//! (`VUX-SPEC-08`, `ADR-18`).

use std::fs;
use std::path::{Path, PathBuf};

use vux_dsl::{
    DslSeverity, RuntimeWorld, VectorUxTestVm, apply_all_suggested_fixes, byte_offset_to_line_col,
    bytes_hex, compile_dsl_with_mode, complete_dsl, dsl_preset_source, line_col_to_byte_offset,
    signature_help,
};
use vux_render::{
    BrailleTtyBackend, Canvas2dJsBackend, DisplayBackend, Mono1BitBackend, PlotterHpglBackend,
    RenderInput, RgbRasterBackend, RuntimeTarget, SvgPathBackend, Webgl2SdfBackend,
    audit_js_banlist, project_screen,
};

use vux_studio_core::{CodegenReport, run_3way_codegen};

use crate::codec_io::{JsonVal, bytes_to_hex};
use crate::dsl_lsp::run_stdio_lsp;
use crate::showcase::BackendTarget;

pub fn run_dsl_cli(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_dsl_usage();
        return Ok(0);
    }
    match args[0].as_str() {
        "compile" => cmd_dsl_compile(&args[1..]),
        "check" => cmd_dsl_check(&args[1..]),
        "fix" => cmd_dsl_fix(&args[1..]),
        "complete" => cmd_dsl_complete(&args[1..]),
        "test" => cmd_dsl_test(&args[1..]),
        "journey" => cmd_dsl_journey(&args[1..]),
        "render" => cmd_dsl_render(&args[1..]),
        "codegen" => cmd_dsl_codegen(&args[1..]),
        "lsp" => run_stdio_lsp(),
        other => Err(format!("unknown dsl subcommand '{}'", other)),
    }
}

fn print_dsl_usage() {
    println!(
        "VectorUX DSL CLI (vux dsl)\n\
         \n\
         SUBCOMMANDS:\n\
           vux dsl compile <file.vuxdsl|preset:NAME> [--mode <mode>] [--screen <id>] [-o|--out <out.vux>] [--json]\n\
           vux dsl check <file.vuxdsl|preset:NAME> [--mode <mode>] [--json]\n\
           vux dsl fix <file.vuxdsl> [--in-place|-o|--out <fixed.vuxdsl>] [--json]\n\
           vux dsl complete <file.vuxdsl|preset:NAME> --line <L> --col <C>\n\
           vux dsl test <file.vuxdsl|preset:NAME> [--mode <mode>] [--junit <report.xml>] [--json <report.json>]\n\
           vux dsl journey <file.vuxdsl|preset:NAME> [--mode <mode>] [--json]\n\
           vux dsl render <file.vuxdsl|preset:NAME> [--screen <id>] [--backend <all|svg|png|braille|mono1bit|hpgl|canvas2d|webgl2>] [--out-dir <dir>] [-o <file>]\n\
           vux dsl codegen <file.vuxdsl|preset:NAME> --out-dir <dir> [--check] [--json]\n\
           vux dsl lsp\n\
         \n\
         PRESETS:\n\
           preset:mission | preset:lcars | preset:salt | preset:quickfix"
    );
}

fn find_flag<'a>(args: &'a [String], names: &[&str]) -> Option<&'a str> {
    let mut i = 0;
    while i + 1 < args.len() {
        if names.contains(&args[i].as_str()) {
            return Some(args[i + 1].as_str());
        }
        i += 1;
    }
    None
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn load_dsl_source(spec: &str) -> Result<(String, String), String> {
    if let Some(p) = spec.strip_prefix("preset:") {
        let idx = match p.to_ascii_lowercase().as_str() {
            "0" | "mission" | "dashboard" | "mission_dashboard" => 0,
            "1" | "lcars" | "bridge" => 1,
            "2" | "salt" | "components" => 2,
            "3" | "quickfix" | "lab" => 3,
            other => {
                return Err(format!(
                    "unknown DSL preset '{}' (expected mission, lcars, salt, quickfix)",
                    other
                ));
            }
        };
        return Ok((format!("preset:{}", p), dsl_preset_source(idx).to_string()));
    }
    let src = fs::read_to_string(spec)
        .map_err(|e| format!("failed reading DSL file '{}': {}", spec, e))?;
    Ok((spec.to_string(), src))
}

fn write_file_ensuring_parent(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir '{}': {}", parent.display(), e))?;
    }
    fs::write(path, bytes).map_err(|e| format!("write '{}': {}", path.display(), e))
}

fn diagnostics_array_json(src: &str, bundle: &vux_dsl::CompiledDslBundle) -> JsonVal {
    let mut arr = Vec::with_capacity(bundle.diagnostics.len());
    for d in &bundle.diagnostics {
        let (sl, sc) = byte_offset_to_line_col(src, d.span.byte_start);
        let (el, ec) = byte_offset_to_line_col(src, d.span.byte_end);
        let mut o = JsonVal::obj();
        o.insert("code".into(), JsonVal::str_val(&d.code));
        o.insert("severity".into(), JsonVal::str_val(d.severity.as_str()));
        o.insert("message".into(), JsonVal::str_val(&d.message));
        o.insert("tip".into(), JsonVal::str_val(&d.tip));
        o.insert("line".into(), JsonVal::Uint(sl as u64));
        o.insert("col".into(), JsonVal::Uint(sc as u64));
        o.insert("end_line".into(), JsonVal::Uint(el as u64));
        o.insert("end_col".into(), JsonVal::Uint(ec as u64));
        if let Some(ref fix) = d.suggested_fix {
            o.insert("suggested_fix".into(), JsonVal::str_val(&fix.title));
        } else {
            o.insert("suggested_fix".into(), JsonVal::Null);
        }
        arr.push(JsonVal::from_obj(o));
    }
    JsonVal::Arr(arr)
}

// ============================================================================
// 1. vux dsl compile
// ============================================================================

fn cmd_dsl_compile(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux dsl compile <file.vuxdsl|preset:NAME> [--mode <mode>] [--screen <id>] [-o <out.vux>] [--json]".into());
    }
    let (label, src) = load_dsl_source(&args[0])?;
    let mode = find_flag(args, &["--mode"]);
    let screen_id = find_flag(args, &["--screen"]);
    let out_path = find_flag(args, &["--out", "-o"]);
    let want_json = has_flag(args, "--json");

    let bundle = compile_dsl_with_mode(&src, mode);
    let screen = if let Some(sid) = screen_id {
        bundle
            .screens
            .get(sid)
            .ok_or_else(|| format!("screen '{}' not found in '{}'", sid, label))?
    } else {
        bundle
            .primary_screen()
            .ok_or_else(|| format!("no screens compiled from '{}'", label))?
    };

    let sor_json = screen
        .graph
        .to_canonical_json()
        .map_err(|e| format!("SoR serialization error: {:?}", e))?;
    if let Some(out) = out_path {
        write_file_ensuring_parent(Path::new(out), sor_json.as_bytes())?;
    }

    if want_json || out_path.is_some() {
        let mut root = JsonVal::obj();
        root.insert("source".into(), JsonVal::str_val(&label));
        root.insert("screen_id".into(), JsonVal::str_val(&screen.id));
        root.insert("screen_count".into(), JsonVal::Uint(bundle.screens.len() as u64));
        root.insert("node_count".into(), JsonVal::Uint(screen.graph.nodes.len() as u64));
        root.insert("bundle_sha256".into(), JsonVal::str_val(bytes_hex(&bundle.bundle_sha256)));
        let g_sha = screen
            .graph
            .sha256()
            .map_err(|e| format!("graph sha256 error: {:?}", e))?;
        root.insert("graph_sha256".into(), JsonVal::str_val(bytes_hex(&g_sha)));
        root.insert("error_count".into(), JsonVal::Uint(bundle.error_count() as u64));
        root.insert("warning_count".into(), JsonVal::Uint(bundle.warning_count() as u64));
        if let Some(out) = out_path {
            root.insert("out".into(), JsonVal::str_val(out));
        }
        root.insert("diagnostics".into(), diagnostics_array_json(&src, &bundle));
        let txt = JsonVal::from_obj(root)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?;
        print!("{}", txt);
    } else {
        println!("{}", sor_json);
    }

    Ok(if bundle.has_errors() { 1 } else { 0 })
}

// ============================================================================
// 2. vux dsl check
// ============================================================================

fn cmd_dsl_check(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux dsl check <file.vuxdsl|preset:NAME> [--mode <mode>] [--json]".into());
    }
    let (label, src) = load_dsl_source(&args[0])?;
    let mode = find_flag(args, &["--mode"]);
    let want_json = has_flag(args, "--json");
    let bundle = compile_dsl_with_mode(&src, mode);

    if want_json {
        let mut root = JsonVal::obj();
        root.insert("source".into(), JsonVal::str_val(&label));
        root.insert("ok".into(), JsonVal::Bool(!bundle.has_errors()));
        root.insert("errors".into(), JsonVal::Uint(bundle.error_count() as u64));
        root.insert("warnings".into(), JsonVal::Uint(bundle.warning_count() as u64));
        root.insert("bundle_sha256".into(), JsonVal::str_val(bytes_hex(&bundle.bundle_sha256)));
        root.insert("diagnostics".into(), diagnostics_array_json(&src, &bundle));
        let txt = JsonVal::from_obj(root)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?;
        print!("{}", txt);
    } else if bundle.diagnostics.is_empty() {
        println!(
            "OK: '{}' compiled cleanly ({} screens, sha256={})",
            label,
            bundle.screens.len(),
            &bytes_hex(&bundle.bundle_sha256)[..16]
        );
    } else {
        for d in &bundle.diagnostics {
            let (line, col) = byte_offset_to_line_col(&src, d.span.byte_start);
            let tag = match d.severity {
                DslSeverity::Error => "ERROR",
                DslSeverity::Warning => "WARN",
                DslSeverity::Info => "INFO",
                DslSeverity::Hint => "HINT",
            };
            println!(
                "{} [{}] {}:{}:{}: {}",
                tag, d.code, label, line, col, d.message
            );
            println!("  Tip: {}", d.tip);
            if let Some(ref fix) = d.suggested_fix {
                println!("  Suggested Fix: {}", fix.title);
            }
        }
    }

    Ok(if bundle.has_errors() { 1 } else { 0 })
}

// ============================================================================
// 3. vux dsl fix
// ============================================================================

fn cmd_dsl_fix(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux dsl fix <file.vuxdsl|preset:NAME> [--in-place|-o|--out <fixed.vuxdsl>] [--json]".into());
    }
    let (label, src) = load_dsl_source(&args[0])?;
    let in_place = has_flag(args, "--in-place");
    let out_path = find_flag(args, &["--out", "-o"]);
    let want_json = has_flag(args, "--json");

    let before = compile_dsl_with_mode(&src, None);
    let (fixed, applied_count) = apply_all_suggested_fixes(&src, &before.diagnostics);
    let after = compile_dsl_with_mode(&fixed, None);

    if in_place && !args[0].starts_with("preset:") {
        write_file_ensuring_parent(Path::new(&args[0]), fixed.as_bytes())?;
    } else if let Some(out) = out_path {
        write_file_ensuring_parent(Path::new(out), fixed.as_bytes())?;
    }

    if want_json {
        let mut root = JsonVal::obj();
        root.insert("source".into(), JsonVal::str_val(&label));
        root.insert("fixes_applied".into(), JsonVal::Uint(applied_count as u64));
        root.insert("errors_before".into(), JsonVal::Uint(before.error_count() as u64));
        root.insert("errors_after".into(), JsonVal::Uint(after.error_count() as u64));
        root.insert("warnings_before".into(), JsonVal::Uint(before.warning_count() as u64));
        root.insert("warnings_after".into(), JsonVal::Uint(after.warning_count() as u64));
        root.insert("bundle_sha256".into(), JsonVal::str_val(bytes_hex(&after.bundle_sha256)));
        let txt = JsonVal::from_obj(root)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?;
        print!("{}", txt);
    } else if out_path.is_none() && !in_place {
        print!("{}", fixed);
    } else {
        println!(
            "Applied {} fix(es): errors {} -> {}, warnings {} -> {}",
            applied_count,
            before.error_count(),
            after.error_count(),
            before.warning_count(),
            after.warning_count()
        );
    }

    Ok(if after.has_errors() { 1 } else { 0 })
}

// ============================================================================
// 4. vux dsl complete
// ============================================================================

fn cmd_dsl_complete(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux dsl complete <file.vuxdsl|preset:NAME> --line <L> --col <C>".into());
    }
    let (_, src) = load_dsl_source(&args[0])?;
    let line: u32 = find_flag(args, &["--line"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let col: u32 = find_flag(args, &["--col"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let offset = line_col_to_byte_offset(&src, line, col);
    let comp = complete_dsl(&src, offset);
    let sig = signature_help(&src, offset);

    let items: Vec<JsonVal> = comp
        .items
        .iter()
        .map(|it| {
            let mut o = JsonVal::obj();
            o.insert("label".into(), JsonVal::str_val(&it.label));
            o.insert("kind".into(), JsonVal::str_val(it.kind.badge()));
            o.insert("detail".into(), JsonVal::str_val(&it.detail));
            o.insert("documentation".into(), JsonVal::str_val(&it.documentation));
            o.insert("tip".into(), JsonVal::str_val(&it.tip));
            o.insert("insert_text".into(), JsonVal::str_val(&it.insert_text));
            o.insert("is_snippet".into(), JsonVal::Bool(it.is_snippet));
            o.insert("score".into(), JsonVal::Int(it.score as i64));
            JsonVal::from_obj(o)
        })
        .collect();

    let mut root = JsonVal::obj();
    root.insert("line".into(), JsonVal::Uint(line as u64));
    root.insert("col".into(), JsonVal::Uint(col as u64));
    root.insert("offset".into(), JsonVal::Uint(offset as u64));
    root.insert("context".into(), JsonVal::str_val(comp.context_label));
    root.insert("prefix".into(), JsonVal::str_val(&comp.prefix));
    root.insert("items".into(), JsonVal::Arr(items));
    if let Some(sh) = sig {
        let mut s = JsonVal::obj();
        s.insert("label".into(), JsonVal::str_val(&sh.label));
        s.insert(
            "active_param".into(),
            JsonVal::Uint(sh.active_parameter as u64),
        );
        s.insert("documentation".into(), JsonVal::str_val(&sh.documentation));
        s.insert("tip".into(), JsonVal::str_val(&sh.tip));
        root.insert("signature_help".into(), JsonVal::from_obj(s));
    } else {
        root.insert("signature_help".into(), JsonVal::Null);
    }

    let txt = JsonVal::from_obj(root)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;
    print!("{}", txt);
    Ok(0)
}

// ============================================================================
// 5. vux dsl test (Headless Equation-Based Testing VM!)
// ============================================================================

fn cmd_dsl_test(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux dsl test <file.vuxdsl|preset:NAME> [--mode <mode>] [--junit <report.xml>] [--json <report.json>]".into());
    }
    let (label, src) = load_dsl_source(&args[0])?;
    let mode = find_flag(args, &["--mode"]);
    let junit_out = find_flag(args, &["--junit"]);
    let json_out = find_flag(args, &["--json"]);

    let bundle = compile_dsl_with_mode(&src, mode);
    if bundle.has_errors() {
        eprintln!(
            "DSL compilation failed with {} error(s) in '{}':",
            bundle.error_count(),
            label
        );
        for d in &bundle.diagnostics {
            if d.severity == DslSeverity::Error {
                eprintln!("  [{}] {} | Tip: {}", d.code, d.message, d.tip);
            }
        }
        return Ok(1);
    }

    let report = VectorUxTestVm::run_bundle_suites(&bundle);
    let junit_xml = report.to_junit_xml();
    let report_json = report.to_json();

    if let Some(p) = junit_out {
        write_file_ensuring_parent(Path::new(p), junit_xml.as_bytes())?;
    }
    if let Some(p) = json_out {
        write_file_ensuring_parent(Path::new(p), report_json.as_bytes())?;
    }

    println!(
        "VectorUX Equation Testing VM: {}/{} suites PASS ({}/{} steps, browserless, z_buf=0B, sha256={})",
        report.passed_cases,
        report.total_cases,
        report.passed_steps,
        report.total_steps,
        &bytes_hex(&report.suite_sha256)[..16]
    );
    for c in &report.cases {
        let status = if c.passed { "PASS" } else { "FAIL" };
        println!(
            "  [{}] {} ({} steps, vp={}, breadcrumbs={})",
            status,
            c.name,
            c.steps.len(),
            c.final_viewport,
            c.final_breadcrumbs.join(" > ")
        );
        for st in &c.steps {
            if !st.passed {
                println!(
                    "    FAIL step {} ({}): {} [{}]",
                    st.index, st.verb, st.detail, st.equation
                );
            }
        }
    }

    Ok(if report.all_passed() { 0 } else { 1 })
}

// ============================================================================
// 6. vux dsl journey (Global Navigation FSM & 5-Tier Scoped Context Audit)
// ============================================================================

fn cmd_dsl_journey(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux dsl journey <file.vuxdsl|preset:NAME> [--mode <mode>] [--json]".into());
    }
    let (label, src) = load_dsl_source(&args[0])?;
    let mode = find_flag(args, &["--mode"]);
    let want_json = has_flag(args, "--json");

    let bundle = compile_dsl_with_mode(&src, mode);
    let mut world = RuntimeWorld::from_bundle(bundle);
    let audit = world.nav.verify_navigation_graph();
    let crumbs = world.breadcrumbs();
    let ctx_menu = world.resolve_context_menu(None);

    if want_json {
        let mut root = JsonVal::obj();
        root.insert("source".into(), JsonVal::str_val(&label));
        root.insert("initial_viewport".into(), JsonVal::str_val(&world.nav.pointer.viewport_id));
        root.insert("total_viewports".into(), JsonVal::Uint(audit.total_viewports as u64));
        root.insert("reachable_viewports".into(), JsonVal::Uint(audit.reachable_viewports as u64));
        root.insert("total_transitions".into(), JsonVal::Uint(audit.total_transitions as u64));
        root.insert("valid".into(), JsonVal::Bool(audit.valid));
        root.insert(
            "unreachable".into(),
            JsonVal::Arr(audit.unreachable_viewports.iter().map(JsonVal::str_val).collect()),
        );
        root.insert(
            "dead_ends".into(),
            JsonVal::Arr(audit.dead_end_viewports.iter().map(JsonVal::str_val).collect()),
        );
        root.insert(
            "dangling_targets".into(),
            JsonVal::Arr(audit.dangling_targets.iter().map(JsonVal::str_val).collect()),
        );
        root.insert(
            "non_deterministic_triggers".into(),
            JsonVal::Arr(
                audit
                    .non_deterministic_triggers
                    .iter()
                    .map(JsonVal::str_val)
                    .collect(),
            ),
        );
        root.insert(
            "parent_cycle_detected".into(),
            JsonVal::Bool(audit.parent_cycle_detected),
        );
        root.insert(
            "initial_breadcrumbs".into(),
            JsonVal::Arr(crumbs.iter().map(|b| JsonVal::str_val(&b.label)).collect()),
        );
        root.insert(
            "viewport_context_menu".into(),
            JsonVal::Arr(ctx_menu.iter().map(|m| JsonVal::str_val(&m.label)).collect()),
        );
        let txt = JsonVal::from_obj(root)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?;
        print!("{}", txt);
    } else {
        println!(
            "Navigation FSM Audit ('{}'): valid={} viewports={}/{} transitions={}",
            label,
            audit.valid,
            audit.reachable_viewports,
            audit.total_viewports,
            audit.total_transitions
        );
        println!(
            "  Initial pointer : {} (breadcrumbs: {})",
            world.nav.pointer.viewport_id,
            crumbs
                .iter()
                .map(|b| b.label.as_str())
                .collect::<Vec<_>>()
                .join(" > ")
        );
        println!(
            "  Context actions : {}",
            ctx_menu
                .iter()
                .map(|m| format!("[{}] {}", m.origin_scope.as_str(), m.label))
                .collect::<Vec<_>>()
                .join(", ")
        );
        if !audit.unreachable_viewports.is_empty() {
            println!("  Unreachable     : {:?}", audit.unreachable_viewports);
        }
        if !audit.dead_end_viewports.is_empty() {
            println!("  Dead-ends       : {:?}", audit.dead_end_viewports);
        }
    }

    Ok(if audit.valid { 0 } else { 1 })
}

// ============================================================================
// 7. vux dsl render (Project compiled VuxScreenGraph to all 7 display backends)
// ============================================================================

fn cmd_dsl_render(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux dsl render <file.vuxdsl|preset:NAME> [--screen <id>] [--backend <all|svg|png|braille|mono1bit|hpgl|canvas2d|webgl2>] [--out-dir <dir>] [-o <file>]".into());
    }
    let (label, src) = load_dsl_source(&args[0])?;
    let screen_id = find_flag(args, &["--screen"]);
    let backend_str = find_flag(args, &["--backend", "-b"]).unwrap_or("svg");
    let out_dir = PathBuf::from(find_flag(args, &["--out-dir"]).unwrap_or("proofs/dsl/renders"));
    let out_single = find_flag(args, &["--out", "-o"]);

    let bundle = compile_dsl_with_mode(&src, None);
    let screen = if let Some(sid) = screen_id {
        bundle
            .screens
            .get(sid)
            .ok_or_else(|| format!("screen '{}' not found in '{}'", sid, label))?
    } else {
        bundle
            .primary_screen()
            .ok_or_else(|| format!("no screens compiled from '{}'", label))?
    };

    let targets: Vec<BackendTarget> = if backend_str.eq_ignore_ascii_case("all") {
        vec![
            BackendTarget::Braille,
            BackendTarget::Mono1Bit,
            BackendTarget::Png,
            BackendTarget::Svg,
            BackendTarget::Hpgl,
            BackendTarget::Canvas2d,
            BackendTarget::Webgl2,
        ]
    } else {
        let bt = BackendTarget::parse(backend_str)
            .ok_or_else(|| format!("unknown backend '{}'", backend_str))?;
        vec![bt]
    };

    let dq_graph = screen.to_dq_world_graph();
    for bt in targets {
        let rt = match bt {
            BackendTarget::Braille => RuntimeTarget::PhysicalBraille,
            BackendTarget::Mono1Bit => RuntimeTarget::PhysicalOled,
            BackendTarget::Hpgl => RuntimeTarget::PhysicalPlotter,
            BackendTarget::Png => RuntimeTarget::Cinematic,
            BackendTarget::Svg | BackendTarget::Canvas2d | BackendTarget::Webgl2 => {
                RuntimeTarget::AppUi
            }
        };
        let proj = project_screen(&dq_graph, rt, 0.0, 0)
            .map_err(|e| format!("project_screen failed: {:?}", e))?;
        let inp: RenderInput<'_> = proj.as_render_input();
        let out = match bt {
            BackendTarget::Braille => BrailleTtyBackend::mono().render(&inp),
            BackendTarget::Mono1Bit => Mono1BitBackend::pbm_p4().render(&inp),
            BackendTarget::Png => RgbRasterBackend::png().render(&inp),
            BackendTarget::Svg => SvgPathBackend::new(3).render(&inp),
            BackendTarget::Hpgl => PlotterHpglBackend::hpgl2().render(&inp),
            BackendTarget::Canvas2d => Canvas2dJsBackend::new(3).render(&inp),
            BackendTarget::Webgl2 => Webgl2SdfBackend::json().render(&inp),
        }
        .map_err(|e| format!("{} render failed: {:?}", bt.cli_name(), e))?;

        if out.z_buffer_bytes != 0 {
            return Err(format!("DIR-01 violation: z_buffer_bytes={}", out.z_buffer_bytes));
        }
        if bt == BackendTarget::Canvas2d {
            let s = out.as_str().map_err(|e| format!("UTF-8 error: {:?}", e))?;
            audit_js_banlist(s).map_err(|e| format!("DIR-01 banlist violation: {:?}", e))?;
        }

        let ext = match bt {
            BackendTarget::Braille => "txt",
            BackendTarget::Mono1Bit => "pbm",
            BackendTarget::Png => "png",
            BackendTarget::Svg => "svg",
            BackendTarget::Hpgl => "hpgl",
            BackendTarget::Canvas2d => "js",
            BackendTarget::Webgl2 => "webgl2.json",
        };
        let dest = if let Some(single) = out_single
            && !backend_str.eq_ignore_ascii_case("all")
        {
            PathBuf::from(single)
        } else {
            out_dir.join(format!("{}_{}.{}", screen.id, bt.cli_name(), ext))
        };
        write_file_ensuring_parent(&dest, &out.bytes)?;
        println!(
            "  [{:10}] {} ({}x{}, {} B, z_buf=0, sha256={})",
            bt.cli_name(),
            dest.display(),
            out.viewport_w,
            out.viewport_h,
            out.bytes.len(),
            &bytes_to_hex(&vux_math::sha256(&out.bytes))[..16]
        );
    }

    Ok(0)
}

// ============================================================================
// 8. vux dsl codegen (VAF-Style Deterministic 3-Way-Merge Codegen)
// ============================================================================

fn codegen_report_to_json(label: &str, out_dir: &Path, report: &CodegenReport) -> JsonVal {
    let mut obj = JsonVal::obj();
    obj.insert("source".into(), JsonVal::str_val(label));
    obj.insert(
        "out_dir".into(),
        JsonVal::str_val(out_dir.to_string_lossy().into_owned()),
    );
    obj.insert(
        "schema_version".into(),
        JsonVal::str_val(&report.schema_version),
    );
    obj.insert("dsl_sha256".into(), JsonVal::str_val(&report.dsl_sha256));
    obj.insert(
        "generated_files".into(),
        JsonVal::Arr(
            report
                .generated_files
                .iter()
                .map(JsonVal::str_val)
                .collect(),
        ),
    );
    obj.insert(
        "clean_merges".into(),
        JsonVal::Uint(report.clean_merges as u64),
    );
    obj.insert(
        "conflicts".into(),
        JsonVal::Arr(report.conflicts.iter().map(JsonVal::str_val).collect()),
    );
    obj.insert(
        "deterministic_payload_sha256".into(),
        JsonVal::str_val(&report.deterministic_payload_sha256),
    );
    obj.insert(
        "exit_code".into(),
        JsonVal::Uint(if report.conflicts.is_empty() { 0 } else { 2 }),
    );
    JsonVal::from_obj(obj)
}

fn cmd_dsl_codegen(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err(
            "usage: vux dsl codegen <file.vuxdsl|preset:NAME> --out-dir <dir> [--check] [--json]"
                .into(),
        );
    }
    let (label, src) = load_dsl_source(&args[0])?;
    let out_dir_str = find_flag(args, &["--out-dir", "-o"])
        .ok_or("`vux dsl codegen` requires --out-dir <dir>")?;
    let check_only = has_flag(args, "--check");
    let want_json = has_flag(args, "--json");
    let out_dir = PathBuf::from(out_dir_str);

    let report = run_3way_codegen(&src, &out_dir, check_only)?;
    if want_json {
        let txt = codegen_report_to_json(&label, &out_dir, &report)
            .to_pretty_json()
            .map_err(|e| format!("json serialize error: {e:?}"))?;
        print!("{txt}");
    } else if report.conflicts.is_empty() {
        println!(
            "OK: codegen '{}' -> '{}' ({} files, {} clean merges, 0 conflicts, sha256={})",
            label,
            out_dir.display(),
            report.generated_files.len(),
            report.clean_merges,
            &report.deterministic_payload_sha256[..16],
        );
    } else {
        eprintln!(
            "CONFLICT: codegen '{}' -> '{}' encountered {} merge conflict(s): {}",
            label,
            out_dir.display(),
            report.conflicts.len(),
            report.conflicts.join(", "),
        );
    }

    Ok(if report.conflicts.is_empty() { 0 } else { 2 })
}
