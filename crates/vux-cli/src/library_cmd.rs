#![forbid(unsafe_code)]
//! `vux library` and `vux sim` — Cross-Spec UI Library Exporter & 13-Hardware Simulator CLI
//! (`VUX-SPEC-07` Epic E15).
//!
//! Zero external crates (`std` + workspace crates only), `#![forbid(unsafe_code)]`.

use std::fs;
use std::path::{Path, PathBuf};

use vux_font::NyquistStatus;
use vux_math::{OklchColor, linear_srgb_to_srgb8, oklch_to_linear_srgb_clamped};
use vux_render::{
    HARDWARE_SIM_SCHEMA_VERSION, HardwareProfile, HardwareProfileId, LIBRARY_CATALOG_SCHEMA_VERSION,
    SimInputState, VuxScreenGraph, all_artifacts, all_atomics, all_hardware_profiles,
    all_templates, all_themes, all_ui_specs, apply_theme_to_graph, build_template_graph,
    export_flipper_c_source, find_template, find_theme, simulate_hardware,
};
use vux_studio_core::simulate_all_13_hardware_profiles;

use crate::codec_io::{JsonVal, bytes_to_hex};

fn write_text(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create '{}': {}", parent.display(), e))?;
    }
    fs::write(path, content.as_bytes())
        .map_err(|e| format!("failed to write '{}': {}", path.display(), e))
}

fn write_bytes(path: &Path, content: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create '{}': {}", parent.display(), e))?;
    }
    fs::write(path, content)
        .map_err(|e| format!("failed to write '{}': {}", path.display(), e))
}

fn oklch_to_hex_and_rgba(c: OklchColor) -> (String, [u8; 4]) {
    let srgb = oklch_to_linear_srgb_clamped(c)
        .map(linear_srgb_to_srgb8)
        .unwrap_or(vux_math::Srgb8 { r: 0, g: 0, b: 0, a: 255 });
    (
        format!("#{:02x}{:02x}{:02x}", srgb.r, srgb.g, srgb.b),
        [srgb.r, srgb.g, srgb.b, srgb.a],
    )
}

fn color_to_json(c: OklchColor) -> JsonVal {
    let (hex, rgba) = oklch_to_hex_and_rgba(c);
    let mut o = JsonVal::obj();
    o.insert("l".into(), JsonVal::Float(c.l));
    o.insert("c".into(), JsonVal::Float(c.c));
    o.insert("h".into(), JsonVal::Float(c.h));
    o.insert("alpha".into(), JsonVal::Float(c.a));
    o.insert("hex".into(), JsonVal::str_val(hex));
    o.insert(
        "rgba8".into(),
        JsonVal::Arr(rgba.iter().map(|&v| JsonVal::Uint(v as u64)).collect()),
    );
    JsonVal::from_obj(o)
}

fn nyquist_str(s: NyquistStatus) -> &'static str {
    match s {
        NyquistStatus::FullAsciiLegible => "full_ascii_legible",
        NyquistStatus::DegradedUppercase => "degraded_uppercase",
        NyquistStatus::SymbolicBrailleFallback => "symbolic_braille_fallback",
    }
}

fn hw_profile_to_json(p: &HardwareProfile) -> JsonVal {
    let mut o = JsonVal::obj();
    o.insert("id".into(), JsonVal::str_val(p.slug));
    o.insert("name".into(), JsonVal::str_val(p.name));
    o.insert("category".into(), JsonVal::str_val(p.category));
    o.insert(
        "display_class".into(),
        JsonVal::str_val(format!("{:?}", p.display_class)),
    );
    o.insert("runtime_target".into(), JsonVal::str_val(p.runtime_target.as_str()));
    o.insert("native_w".into(), JsonVal::Uint(p.native_w as u64));
    o.insert("native_h".into(), JsonVal::Uint(p.native_h as u64));
    o.insert("preview_w".into(), JsonVal::Uint(p.preview_w as u64));
    o.insert("preview_h".into(), JsonVal::Uint(p.preview_h as u64));
    o.insert("bit_depth".into(), JsonVal::Uint(p.bit_depth as u64));
    o.insert("refresh_hz".into(), JsonVal::Uint(p.refresh_hz as u64));
    o.insert("flash_budget_bytes".into(), JsonVal::Uint(p.flash_budget_bytes as u64));
    o.insert("vram_bytes".into(), JsonVal::Uint(p.vram_bytes as u64));
    o.insert("min_touch_target_px".into(), JsonVal::Uint(p.min_touch_target_px as u64));
    o.insert("chassis_mesh".into(), JsonVal::str_val(p.chassis_mesh));
    o.insert("shader_preset".into(), JsonVal::str_val(p.shader_preset));
    o.insert("input_model".into(), JsonVal::str_val(p.input_model));
    o.insert("hardware_notes".into(), JsonVal::str_val(p.hardware_notes));
    JsonVal::from_obj(o)
}

fn take_val<'a>(args: &'a [String], i: &mut usize) -> Result<&'a str, String> {
    if *i + 1 >= args.len() {
        return Err(format!("missing value for flag '{}'", args[*i]));
    }
    *i += 1;
    Ok(args[*i].as_str())
}

// ============================================================================
// `vux library` Subcommands
// ============================================================================

pub fn run_library_cli(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        println!(
            "usage:\n  \
             vux library catalog [-o|--out <vux_catalog.json>]\n  \
             vux library template <id> [--theme <theme_id>] [-o|--out <screen.vux>]"
        );
        return Ok(0);
    }
    match args[0].as_str() {
        "catalog" => cmd_library_catalog(&args[1..]),
        "template" => cmd_library_template(&args[1..]),
        other => Err(format!("unknown library subcommand '{}'", other)),
    }
}

fn cmd_library_catalog(args: &[String]) -> Result<u8, String> {
    let mut out_path: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--out" => out_path = Some(PathBuf::from(take_val(args, &mut i)?)),
            other => return Err(format!("unknown flag '{}'", other)),
        }
        i += 1;
    }

    let specs_arr: Vec<JsonVal> = all_ui_specs()
        .iter()
        .map(|s| {
            let mut o = JsonVal::obj();
            o.insert("id".into(), JsonVal::str_val(s.id));
            o.insert("name".into(), JsonVal::str_val(s.name));
            o.insert("category".into(), JsonVal::str_val(s.category));
            o.insert("min_target_px".into(), JsonVal::Uint(s.min_target_px as u64));
            o.insert("viewport_w".into(), JsonVal::Uint(s.viewport_w as u64));
            o.insert("viewport_h".into(), JsonVal::Uint(s.viewport_h as u64));
            o.insert("display_class".into(), JsonVal::str_val(format!("{:?}", s.display_class)));
            o.insert("default_shader".into(), JsonVal::str_val(s.default_shader));
            o.insert("normative_ref".into(), JsonVal::str_val(s.normative_ref));
            o.insert("description".into(), JsonVal::str_val(s.description));
            JsonVal::from_obj(o)
        })
        .collect();

    let themes_arr: Vec<JsonVal> = all_themes()
        .iter()
        .map(|t| {
            let mut o = JsonVal::obj();
            o.insert("id".into(), JsonVal::str_val(t.id));
            o.insert("name".into(), JsonVal::str_val(t.name));
            o.insert("spec_id".into(), JsonVal::str_val(t.spec_id));
            o.insert("shader_preset".into(), JsonVal::str_val(t.shader_preset));
            o.insert("artcraft_material".into(), JsonVal::str_val(t.artcraft_material));
            o.insert("min_wcag_ratio".into(), JsonVal::Float(t.min_wcag_ratio()));
            o.insert("bg".into(), color_to_json(t.bg));
            o.insert("surface".into(), color_to_json(t.surface));
            o.insert("primary".into(), color_to_json(t.primary));
            o.insert("accent".into(), color_to_json(t.accent));
            o.insert("text".into(), color_to_json(t.text));
            o.insert("border".into(), color_to_json(t.border));
            JsonVal::from_obj(o)
        })
        .collect();

    let atomics_arr: Vec<JsonVal> = all_atomics()
        .iter()
        .map(|a| {
            let mut o = JsonVal::obj();
            o.insert("id".into(), JsonVal::str_val(a.id));
            o.insert("name".into(), JsonVal::str_val(a.name));
            o.insert("spec_id".into(), JsonVal::str_val(a.spec_id));
            o.insert("category".into(), JsonVal::str_val(a.category));
            o.insert("primitive_geom".into(), JsonVal::str_val(a.shape.as_str()));
            o.insert("artcraft_mesh".into(), JsonVal::str_val(a.artcraft_mesh));
            o.insert("shader_preset".into(), JsonVal::str_val(a.shader_preset));
            o.insert("default_w".into(), JsonVal::Float(a.default_w));
            o.insert("default_h".into(), JsonVal::Float(a.default_h));
            o.insert("default_depth".into(), JsonVal::Float(a.default_depth));
            o.insert("role".into(), JsonVal::str_val(a.role));
            o.insert("default_label".into(), JsonVal::str_val(a.default_label));
            o.insert("focusable".into(), JsonVal::Bool(a.focusable));
            o.insert("supports_flipper".into(), JsonVal::Bool(a.supports_flipper));
            JsonVal::from_obj(o)
        })
        .collect();

    let artifacts_arr: Vec<JsonVal> = all_artifacts()
        .iter()
        .map(|a| {
            let mut o = JsonVal::obj();
            o.insert("id".into(), JsonVal::str_val(a.id));
            o.insert("name".into(), JsonVal::str_val(a.name));
            o.insert("spec_id".into(), JsonVal::str_val(a.spec_id));
            o.insert("category".into(), JsonVal::str_val(a.category));
            o.insert("artcraft_mesh".into(), JsonVal::str_val(a.artcraft_mesh));
            o.insert("shader_preset".into(), JsonVal::str_val(a.shader_preset));
            o.insert("default_w".into(), JsonVal::Float(a.default_w));
            o.insert("default_h".into(), JsonVal::Float(a.default_h));
            o.insert("default_depth".into(), JsonVal::Float(a.default_depth));
            o.insert("label".into(), JsonVal::str_val(a.label));
            o.insert("supports_flipper".into(), JsonVal::Bool(a.supports_flipper));
            JsonVal::from_obj(o)
        })
        .collect();

    let mut templates_arr: Vec<JsonVal> = Vec::with_capacity(all_templates().len());
    for tpl in all_templates() {
        let g = build_template_graph(tpl.id)
            .map_err(|e| format!("failed to build template '{}': {:?}", tpl.id, e))?;
        let sha = g.sha256().map_err(|e| format!("sha256 failed: {:?}", e))?;
        let mut o = JsonVal::obj();
        o.insert("id".into(), JsonVal::str_val(tpl.id));
        o.insert("name".into(), JsonVal::str_val(tpl.name));
        o.insert("spec_id".into(), JsonVal::str_val(tpl.spec_id));
        o.insert("theme_id".into(), JsonVal::str_val(tpl.theme_id));
        o.insert("default_hardware".into(), JsonVal::str_val(tpl.default_hardware));
        o.insert("mode_hint".into(), JsonVal::str_val(tpl.mode_hint.as_str()));
        o.insert("orthographic".into(), JsonVal::Bool(tpl.orthographic));
        o.insert("description".into(), JsonVal::str_val(tpl.description));
        o.insert("node_count".into(), JsonVal::Uint(g.nodes.len() as u64));
        o.insert("sor_sha256".into(), JsonVal::str_val(bytes_to_hex(&sha)));
        templates_arr.push(JsonVal::from_obj(o));
    }

    let hw_arr: Vec<JsonVal> = all_hardware_profiles()
        .iter()
        .map(hw_profile_to_json)
        .collect();

    let mut counts = JsonVal::obj();
    counts.insert("specs".into(), JsonVal::Uint(specs_arr.len() as u64));
    counts.insert("themes".into(), JsonVal::Uint(themes_arr.len() as u64));
    counts.insert("atomics".into(), JsonVal::Uint(atomics_arr.len() as u64));
    counts.insert("artifacts".into(), JsonVal::Uint(artifacts_arr.len() as u64));
    counts.insert("templates".into(), JsonVal::Uint(templates_arr.len() as u64));
    counts.insert("hardware_profiles".into(), JsonVal::Uint(hw_arr.len() as u64));

    let mut root = JsonVal::obj();
    root.insert("schema_version".into(), JsonVal::str_val(LIBRARY_CATALOG_SCHEMA_VERSION));
    root.insert("counts".into(), JsonVal::from_obj(counts));
    root.insert("specs".into(), JsonVal::Arr(specs_arr));
    root.insert("themes".into(), JsonVal::Arr(themes_arr));
    root.insert("atomics".into(), JsonVal::Arr(atomics_arr));
    root.insert("artifacts".into(), JsonVal::Arr(artifacts_arr));
    root.insert("templates".into(), JsonVal::Arr(templates_arr));
    root.insert("hardware_profiles".into(), JsonVal::Arr(hw_arr));

    let txt = JsonVal::from_obj(root)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;
    if let Some(p) = out_path {
        write_text(&p, &txt)?;
    } else {
        print!("{}", txt);
    }
    Ok(0)
}

fn cmd_library_template(args: &[String]) -> Result<u8, String> {
    if args.is_empty() {
        return Err("usage: vux library template <id> [--theme <theme_id>] [-o|--out <file.vux>]".into());
    }
    let tpl_id = args[0].as_str();
    let mut theme_override: Option<String> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--theme" => theme_override = Some(take_val(args, &mut i)?.to_string()),
            "-o" | "--out" => out_path = Some(PathBuf::from(take_val(args, &mut i)?)),
            other => return Err(format!("unknown flag '{}'", other)),
        }
        i += 1;
    }

    let mut graph = build_template_graph(tpl_id)
        .map_err(|_| format!("unknown template '{}'", tpl_id))?;
    if let Some(tid) = theme_override {
        let th = find_theme(&tid).ok_or_else(|| format!("unknown theme '{}'", tid))?;
        apply_theme_to_graph(&mut graph, th);
    }
    let json = graph
        .to_canonical_json()
        .map_err(|e| format!("canonical serialize failed: {:?}", e))?;
    if let Some(p) = out_path {
        write_text(&p, &json)?;
    } else {
        print!("{}", json);
    }
    Ok(0)
}

// ============================================================================
// `vux sim` Subcommands
// ============================================================================

pub fn run_sim_cli(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        println!(
            "usage:\n  \
             vux sim profiles [-o|--out <profiles.json>]\n  \
             vux sim run (--hardware <profile> | --all) [--json] (--file <in.vux> | --template <id>) [--theme <theme_id>] [--state <u8>] [--focus <usize>] [--time <f64>] [--wireframe] [--out-dir <dir>]\n  \
             vux sim export-flipper (--file <in.vux> | --template <id>) [--app <ident>] [-o|--out <app.c>]"
        );
        return Ok(0);
    }
    match args[0].as_str() {
        "profiles" => cmd_sim_profiles(&args[1..]),
        "run" => cmd_sim_run(&args[1..]),
        "export-flipper" => cmd_sim_export_flipper(&args[1..]),
        other => Err(format!("unknown sim subcommand '{}'", other)),
    }
}

fn cmd_sim_profiles(args: &[String]) -> Result<u8, String> {
    let mut out_path: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--out" => out_path = Some(PathBuf::from(take_val(args, &mut i)?)),
            other => return Err(format!("unknown flag '{}'", other)),
        }
        i += 1;
    }
    let mut root = JsonVal::obj();
    root.insert("schema_version".into(), JsonVal::str_val(HARDWARE_SIM_SCHEMA_VERSION));
    root.insert(
        "profiles".into(),
        JsonVal::Arr(all_hardware_profiles().iter().map(hw_profile_to_json).collect()),
    );
    let txt = JsonVal::from_obj(root)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;
    if let Some(p) = out_path {
        write_text(&p, &txt)?;
    } else {
        print!("{}", txt);
    }
    Ok(0)
}

fn load_sim_graph(
    file: Option<&str>,
    template: Option<&str>,
    theme_id: Option<&str>,
) -> Result<VuxScreenGraph, String> {
    let mut graph = if let Some(path) = file {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("failed to read '{}': {}", path, e))?;
        VuxScreenGraph::from_canonical_json(&raw)
            .map_err(|e| format!("invalid .vux SoR '{}': {:?}", path, e))?
    } else if let Some(tid) = template {
        if find_template(tid).is_none() {
            return Err(format!("unknown template '{}'", tid));
        }
        build_template_graph(tid).map_err(|e| format!("template build error: {:?}", e))?
    } else {
        build_template_graph("flipper-zero-launcher")
            .map_err(|e| format!("default template build error: {:?}", e))?
    };
    if let Some(th_id) = theme_id {
        let th = find_theme(th_id).ok_or_else(|| format!("unknown theme '{}'", th_id))?;
        apply_theme_to_graph(&mut graph, th);
    }
    Ok(graph)
}

fn cmd_sim_run(args: &[String]) -> Result<u8, String> {
    let mut hw_str = "flipper-zero".to_string();
    let mut run_all = false;
    let mut json_mode = false;
    let mut file_path: Option<String> = None;
    let mut template_id: Option<String> = None;
    let mut theme_id: Option<String> = None;
    let mut state_id: u8 = 0;
    let mut focus_index: usize = 0;
    let mut time_s: f64 = 0.0;
    let mut wireframe = false;
    let mut out_dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--hardware" | "--hw" => hw_str = take_val(args, &mut i)?.to_string(),
            "--all" => run_all = true,
            "--json" => json_mode = true,
            "--file" => file_path = Some(take_val(args, &mut i)?.to_string()),
            "--template" => template_id = Some(take_val(args, &mut i)?.to_string()),
            "--theme" => theme_id = Some(take_val(args, &mut i)?.to_string()),
            "--state" => {
                let s = take_val(args, &mut i)?;
                state_id = s.parse::<u8>().map_err(|_| format!("invalid --state '{}'", s))?;
            }
            "--focus" => {
                let s = take_val(args, &mut i)?;
                focus_index = s.parse::<usize>().map_err(|_| format!("invalid --focus '{}'", s))?;
            }
            "--time" => {
                let s = take_val(args, &mut i)?;
                time_s = s.parse::<f64>().map_err(|_| format!("invalid --time '{}'", s))?;
                if !time_s.is_finite() {
                    return Err("--time must be finite".into());
                }
            }
            "--wireframe" => wireframe = true,
            "--out-dir" => out_dir = Some(PathBuf::from(take_val(args, &mut i)?)),
            other => return Err(format!("unknown flag '{}'", other)),
        }
        i += 1;
    }

    let graph = load_sim_graph(
        file_path.as_deref(),
        template_id.as_deref(),
        theme_id.as_deref(),
    )?;
    let sim_in = SimInputState {
        state_id,
        focus_index,
        time_s,
        wireframe,
    };

    if run_all {
        let matrix = simulate_all_13_hardware_profiles(&graph, sim_in)?;
        let mut profiles_arr = Vec::with_capacity(matrix.profiles.len());
        for p in &matrix.profiles {
            let mut po = JsonVal::obj();
            po.insert("hardware_id".into(), JsonVal::str_val(&p.hardware_id));
            po.insert("hardware_name".into(), JsonVal::str_val(&p.hardware_name));
            po.insert("runtime_target".into(), JsonVal::str_val(&p.runtime_target));
            po.insert("native_w".into(), JsonVal::Uint(p.native_w as u64));
            po.insert("native_h".into(), JsonVal::Uint(p.native_h as u64));
            po.insert("z_buffer_bytes".into(), JsonVal::Uint(p.z_buffer_bytes as u64));
            po.insert("primitives_drawn".into(), JsonVal::Uint(p.primitives_drawn as u64));
            po.insert("glyphs_drawn".into(), JsonVal::Uint(p.glyphs_drawn as u64));
            po.insert("flash_estimate_bytes".into(), JsonVal::Uint(p.flash_estimate_bytes as u64));
            po.insert("flash_budget_bytes".into(), JsonVal::Uint(p.flash_budget_bytes as u64));
            po.insert("vram_used_bytes".into(), JsonVal::Uint(p.vram_used_bytes as u64));
            po.insert("wcag_pass".into(), JsonVal::Bool(p.wcag_pass));
            po.insert("dq_bounds_ok".into(), JsonVal::Bool(p.dq_bounds_ok));
            po.insert("sor_sha256".into(), JsonVal::str_val(&p.sor_sha256));
            po.insert("projection_sha256".into(), JsonVal::str_val(&p.projection_sha256));
            po.insert("preview_sha256".into(), JsonVal::str_val(&p.preview_sha256));
            po.insert("native_payload_ext".into(), JsonVal::str_val(&p.native_payload_ext));
            po.insert("native_payload_bytes".into(), JsonVal::Uint(p.native_payload_bytes as u64));
            po.insert("native_payload_sha256".into(), JsonVal::str_val(&p.native_payload_sha256));
            po.insert(
                "warnings".into(),
                JsonVal::Arr(p.warnings.iter().map(JsonVal::str_val).collect()),
            );
            profiles_arr.push(JsonVal::from_obj(po));
        }
        let mut root = JsonVal::obj();
        root.insert("schema_version".into(), JsonVal::str_val(&matrix.schema_version));
        root.insert("screen_id".into(), JsonVal::str_val(&matrix.screen_id));
        root.insert("screen_title".into(), JsonVal::str_val(&matrix.screen_title));
        root.insert("profile_count".into(), JsonVal::Uint(matrix.profile_count as u64));
        root.insert("all_z_buffer_zero".into(), JsonVal::Bool(matrix.all_z_buffer_zero));
        root.insert("all_dq_bounds_ok".into(), JsonVal::Bool(matrix.all_dq_bounds_ok));
        root.insert("profiles".into(), JsonVal::Arr(profiles_arr));
        let txt = JsonVal::from_obj(root)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?;
        if let Some(ref dir) = out_dir {
            for pid in HardwareProfileId::ALL {
                let res = simulate_hardware(&graph, pid, sim_in)
                    .map_err(|e| format!("hardware sim failed for '{}': {:?}", pid.as_str(), e))?;
                let pdir = dir.join(pid.as_str());
                write_bytes(&pdir.join("sim_frame.png"), &res.preview_png_bytes)?;
                write_bytes(
                    &pdir.join(format!("sim_native.{}", res.native_payload_ext)),
                    &res.native_payload_bytes,
                )?;
            }
            write_text(&dir.join("hardware_matrix.json"), &txt)?;
        }
        let _ = json_mode;
        println!("{}", txt);
        return Ok(0);
    }

    let _ = json_mode;
    let profile_id = HardwareProfileId::parse(&hw_str)
        .ok_or_else(|| format!("unknown hardware profile '{}'", hw_str))?;
    let res = simulate_hardware(&graph, profile_id, sim_in)
        .map_err(|e| format!("hardware simulation failed: {:?}", e))?;

    let mut preview_file_str = String::new();
    let mut native_file_str = String::new();
    if let Some(ref dir) = out_dir {
        let preview_path = dir.join("sim_frame.png");
        write_bytes(&preview_path, &res.preview_png_bytes)?;
        preview_file_str = preview_path.to_string_lossy().to_string();

        let native_path = dir.join(format!("sim_native.{}", res.native_payload_ext));
        write_bytes(&native_path, &res.native_payload_bytes)?;
        native_file_str = native_path.to_string_lossy().to_string();
    }

    let mut receipt = JsonVal::obj();
    receipt.insert("schema_version".into(), JsonVal::str_val(HARDWARE_SIM_SCHEMA_VERSION));
    receipt.insert("hardware_id".into(), JsonVal::str_val(res.profile.slug));
    receipt.insert("hardware_name".into(), JsonVal::str_val(res.profile.name));
    receipt.insert("screen_id".into(), JsonVal::str_val(&graph.id));
    receipt.insert("screen_title".into(), JsonVal::str_val(&graph.title));
    receipt.insert("native_w".into(), JsonVal::Uint(res.profile.native_w as u64));
    receipt.insert("native_h".into(), JsonVal::Uint(res.profile.native_h as u64));
    receipt.insert("preview_w".into(), JsonVal::Uint(res.profile.preview_w as u64));
    receipt.insert("preview_h".into(), JsonVal::Uint(res.profile.preview_h as u64));
    receipt.insert("bit_depth".into(), JsonVal::Uint(res.profile.bit_depth as u64));
    receipt.insert("refresh_hz".into(), JsonVal::Uint(res.profile.refresh_hz as u64));
    receipt.insert("state_id".into(), JsonVal::Uint(res.state_id as u64));
    receipt.insert("focus_index".into(), JsonVal::Uint(res.focus_index as u64));
    receipt.insert(
        "focused_node_id".into(),
        match res.focused_node_id {
            Some(id) => JsonVal::Uint(id as u64),
            None => JsonVal::Null,
        },
    );
    receipt.insert("wireframe".into(), JsonVal::Bool(res.wireframe));
    receipt.insert("z_buffer_bytes".into(), JsonVal::Uint(res.z_buffer_bytes as u64));
    receipt.insert("primitives_drawn".into(), JsonVal::Uint(res.primitives_drawn as u64));
    receipt.insert("glyphs_drawn".into(), JsonVal::Uint(res.glyphs_drawn as u64));
    receipt.insert("flash_estimate_bytes".into(), JsonVal::Uint(res.flash_estimate_bytes as u64));
    receipt.insert("flash_budget_bytes".into(), JsonVal::Uint(res.profile.flash_budget_bytes as u64));
    receipt.insert("vram_used_bytes".into(), JsonVal::Uint(res.vram_used_bytes as u64));
    receipt.insert("wcag_min_ratio".into(), JsonVal::Float(res.wcag_min_ratio));
    receipt.insert("wcag_pass".into(), JsonVal::Bool(res.wcag_pass));
    receipt.insert("nyquist_status".into(), JsonVal::str_val(nyquist_str(res.nyquist_status)));
    receipt.insert("dq_bounds_ok".into(), JsonVal::Bool(res.dq_bounds_ok));
    receipt.insert("bsp_depth".into(), JsonVal::Uint(res.bsp_depth as u64));
    receipt.insert("sor_sha256".into(), JsonVal::str_val(bytes_to_hex(&res.sor_sha256)));
    receipt.insert(
        "projection_sha256".into(),
        JsonVal::str_val(bytes_to_hex(&res.projection_sha256)),
    );
    receipt.insert("preview_sha256".into(), JsonVal::str_val(bytes_to_hex(&res.preview_sha256)));
    receipt.insert(
        "native_payload_ext".into(),
        JsonVal::str_val(res.native_payload_ext),
    );
    receipt.insert(
        "native_payload_bytes".into(),
        JsonVal::Uint(res.native_payload_bytes.len() as u64),
    );
    receipt.insert(
        "native_payload_sha256".into(),
        JsonVal::str_val(bytes_to_hex(&res.native_payload_sha256)),
    );
    if !preview_file_str.is_empty() {
        receipt.insert("preview_file".into(), JsonVal::str_val(preview_file_str));
        receipt.insert("native_file".into(), JsonVal::str_val(native_file_str));
    }
    receipt.insert(
        "focus_order".into(),
        JsonVal::Arr(res.focus_order.iter().map(|&f| JsonVal::Uint(f as u64)).collect()),
    );
    receipt.insert(
        "warnings".into(),
        JsonVal::Arr(res.warnings.iter().map(JsonVal::str_val).collect()),
    );

    let txt = JsonVal::from_obj(receipt)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;
    if let Some(ref dir) = out_dir {
        write_text(&dir.join("sim_receipt.json"), &txt)?;
    }
    print!("{}", txt);
    Ok(0)
}

fn cmd_sim_export_flipper(args: &[String]) -> Result<u8, String> {
    let mut file_path: Option<String> = None;
    let mut template_id: Option<String> = None;
    let mut app_ident = "vux_generated".to_string();
    let mut out_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" => file_path = Some(take_val(args, &mut i)?.to_string()),
            "--template" => template_id = Some(take_val(args, &mut i)?.to_string()),
            "--app" => app_ident = take_val(args, &mut i)?.to_string(),
            "-o" | "--out" => out_path = Some(PathBuf::from(take_val(args, &mut i)?)),
            other => return Err(format!("unknown flag '{}'", other)),
        }
        i += 1;
    }

    let graph = load_sim_graph(file_path.as_deref(), template_id.as_deref(), None)?;
    let c_src = export_flipper_c_source(&graph, &app_ident)
        .map_err(|e| format!("flipper export failed: {:?}", e))?;
    if let Some(p) = out_path {
        write_text(&p, &c_src)?;
        println!(
            "{{\"exported\": \"{}\", \"bytes\": {}, \"screen_id\": \"{}\"}}",
            p.display().to_string().replace('\\', "/"),
            c_src.len(),
            graph.id
        );
    } else {
        print!("{}", c_src);
    }
    Ok(0)
}
