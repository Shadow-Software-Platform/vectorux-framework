#![forbid(unsafe_code)]
//! `vux screen` — Canonical Equation-SoR Compiler, Inspector, Multi-Backend Renderer & Exporter.
//!
//! Compiles, validates, projects, and renders `VuxScreenGraph` System-of-Record screens
//! (both the 4 emblematic presets and canonical `.vux` / `.json` files) across all 6
//! `RuntimeTarget`s and all 7 VectorUX display backends with zero hardware Z-buffer
//! (`z_buffer_bytes == 0`) and bit-exact deterministic JSON receipts.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use vux_font::NyquistStatus;
use vux_math::{Camera3D, PI, Vec3, cos_f64, sin_f64};
use vux_render::{
    BrailleTtyBackend, Canvas2dJsBackend, DisplayBackend, Mono1BitBackend, PlotterHpglBackend,
    ProjectionResult, RenderInput, RenderOutput, RgbRasterBackend, RuntimeTarget,
    SCREEN_ARIA_SCHEMA_VERSION, SvgPathBackend, TargetDiagnostics, VuxScreenGraph,
    Webgl2SdfBackend, audit_js_banlist, migrate_sor_v1_to_v2, preset_app_inspector,
    preset_cinematic_pulse, preset_gaming_mech_hud, preset_physical_gauge, project_screen,
};

use crate::codec_io::{JsonVal, bytes_to_hex};
use crate::showcase::BackendTarget;

// ============================================================================
// Preset & Runtime Target Resolution
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenPreset {
    AppInspector,
    MechHud,
    CinemaPulse,
    PhysicalGauge,
}

impl ScreenPreset {
    pub const ALL: [Self; 4] = [
        Self::AppInspector,
        Self::MechHud,
        Self::CinemaPulse,
        Self::PhysicalGauge,
    ];

    pub const fn cli_name(self) -> &'static str {
        match self {
            Self::AppInspector => "app-inspector",
            Self::MechHud => "mech-hud",
            Self::CinemaPulse => "cinema-pulse",
            Self::PhysicalGauge => "physical-gauge",
        }
    }

    pub const fn default_target(self) -> RuntimeTarget {
        match self {
            Self::AppInspector => RuntimeTarget::AppUi,
            Self::MechHud => RuntimeTarget::GamingHud,
            Self::CinemaPulse => RuntimeTarget::Cinematic,
            Self::PhysicalGauge => RuntimeTarget::PhysicalOled,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "app-inspector" | "app_inspector" | "preset-app-inspector" | "preset_app_inspector" => {
                Some(Self::AppInspector)
            }
            "mech-hud"
            | "mech_hud"
            | "gaming-mech-hud"
            | "gaming_mech_hud"
            | "preset-gaming-mech-hud"
            | "preset_gaming_mech_hud" => Some(Self::MechHud),
            "cinema-pulse"
            | "cinema_pulse"
            | "cinematic-pulse"
            | "cinematic_pulse"
            | "preset-cinematic-pulse"
            | "preset_cinematic_pulse" => Some(Self::CinemaPulse),
            "physical-gauge"
            | "physical_gauge"
            | "preset-physical-gauge"
            | "preset_physical_gauge" => Some(Self::PhysicalGauge),
            _ => None,
        }
    }

    pub fn build(self) -> VuxScreenGraph {
        match self {
            Self::AppInspector => preset_app_inspector(),
            Self::MechHud => preset_gaming_mech_hud(),
            Self::CinemaPulse => preset_cinematic_pulse(),
            Self::PhysicalGauge => preset_physical_gauge(),
        }
    }
}

fn parse_runtime_target(s: &str) -> Result<RuntimeTarget, String> {
    let low = s.trim().to_ascii_lowercase();
    if let Some(t) = RuntimeTarget::from_name(&low) {
        return Ok(t);
    }
    match low.as_str() {
        "app" | "app-ui" | "appui" => Ok(RuntimeTarget::AppUi),
        "gaming" | "game" | "gaming-hud" | "gaminghud" => Ok(RuntimeTarget::GamingHud),
        "cinema" | "cinematic" => Ok(RuntimeTarget::Cinematic),
        "oled" | "physical-oled" | "mono1bit" | "mono_1bit" => Ok(RuntimeTarget::PhysicalOled),
        "braille" | "physical-braille" | "braille_tty" => Ok(RuntimeTarget::PhysicalBraille),
        "plotter" | "hpgl" | "physical-plotter" | "plotter_hpgl" => {
            Ok(RuntimeTarget::PhysicalPlotter)
        }
        _ => Err(format!(
            "unknown runtime target '{}' (expected app, gaming, cinematic, oled, braille, or plotter)",
            s
        )),
    }
}

fn infer_default_target(graph: &VuxScreenGraph, preset: Option<ScreenPreset>) -> RuntimeTarget {
    if let Some(p) = preset {
        return p.default_target();
    }
    if let Some(p) = ScreenPreset::parse(&graph.id) {
        return p.default_target();
    }
    if graph.design_viewport.bit_depth == 1 {
        if graph.design_viewport.width == 80 && graph.design_viewport.height == 24 {
            return RuntimeTarget::PhysicalBraille;
        }
        return RuntimeTarget::PhysicalOled;
    }
    if graph.camera.orthographic {
        RuntimeTarget::AppUi
    } else if !graph.keyframes.is_empty() {
        RuntimeTarget::Cinematic
    } else {
        RuntimeTarget::GamingHud
    }
}

fn natural_target_for_backend(
    backend: BackendTarget,
    default_target: RuntimeTarget,
) -> RuntimeTarget {
    match backend {
        BackendTarget::Braille => RuntimeTarget::PhysicalBraille,
        BackendTarget::Mono1Bit => RuntimeTarget::PhysicalOled,
        BackendTarget::Hpgl => RuntimeTarget::PhysicalPlotter,
        BackendTarget::Png => RuntimeTarget::Cinematic,
        BackendTarget::Svg | BackendTarget::Canvas2d => RuntimeTarget::AppUi,
        BackendTarget::Webgl2 => default_target,
    }
}

fn backend_file_name(stem: &str, backend: BackendTarget) -> String {
    let suffix = match backend {
        BackendTarget::Braille => "class0_braille.txt",
        BackendTarget::Mono1Bit => "class1a_mono1bit.pbm",
        BackendTarget::Png => "class1b_rgb_raster.png",
        BackendTarget::Svg => "class2_svg_path.svg",
        BackendTarget::Hpgl => "class2_plotter_hpgl.hpgl",
        BackendTarget::Canvas2d => "class2_canvas2d.js",
        BackendTarget::Webgl2 => "class3_webgl2_sdf.json",
    };
    format!("{}_{}", stem, suffix)
}

fn sanitize_stem(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "screen".to_string()
    } else {
        cleaned
    }
}

// ============================================================================
// Strict Numeric & Flag Validation Helpers
// ============================================================================

const MAX_VIEWPORT_DIM: u32 = 16_384;
const MAX_RASTER_PIXELS: u64 = 16_777_216; // 4096x4096 (~576 MiB peak RGB raster, ~2.1 MiB 1-bit)
const MAX_BRAILLE_CELLS: u64 = 4_194_304; // 2048x2048 cells (~12.6 MB UTF-8 Braille)

fn parse_dim(flag: &str, s: &str) -> Result<u32, String> {
    let v: u32 = s
        .trim()
        .parse()
        .map_err(|_| format!("invalid integer '{}' for {}", s, flag))?;
    if !(2..=MAX_VIEWPORT_DIM).contains(&v) {
        return Err(format!(
            "{} must be in 2..={}, got {}",
            flag, MAX_VIEWPORT_DIM, v
        ));
    }
    Ok(v)
}

fn validate_render_viewport(backend: BackendTarget, w: u32, h: u32) -> Result<(), String> {
    if !(2..=MAX_VIEWPORT_DIM).contains(&w) || !(2..=MAX_VIEWPORT_DIM).contains(&h) {
        return Err(format!(
            "viewport {}x{} for backend '{}' must stay within 2..={}",
            w,
            h,
            backend.cli_name(),
            MAX_VIEWPORT_DIM
        ));
    }
    let area = (w as u64).saturating_mul(h as u64);
    match backend {
        BackendTarget::Png | BackendTarget::Mono1Bit if area > MAX_RASTER_PIXELS => Err(format!(
            "viewport {}x{} ({} pixels) for backend '{}' exceeds raster pixel budget ({})",
            w,
            h,
            area,
            backend.cli_name(),
            MAX_RASTER_PIXELS
        )),
        BackendTarget::Braille if area > MAX_BRAILLE_CELLS => Err(format!(
            "viewport {}x{} ({} cells) for backend '{}' exceeds terminal cell budget ({})",
            w,
            h,
            area,
            backend.cli_name(),
            MAX_BRAILLE_CELLS
        )),
        _ => Ok(()),
    }
}

fn resolve_state_id(graph: &VuxScreenGraph, state_id: Option<u8>) -> Result<u8, String> {
    match state_id {
        Some(id) => {
            if !graph.state_machine.states.is_empty()
                && !graph.state_machine.states.iter().any(|s| s.id == id)
            {
                let defined: Vec<String> = graph
                    .state_machine
                    .states
                    .iter()
                    .map(|s| format!("{} ({})", s.id, s.name))
                    .collect();
                return Err(format!(
                    "unknown state id {} for '{}' (defined states: {})",
                    id,
                    graph.id,
                    defined.join(", ")
                ));
            }
            Ok(id)
        }
        None => Ok(graph.state_machine.initial_state),
    }
}

fn parse_zoom(s: &str) -> Result<f64, String> {
    let z: f64 = s
        .trim()
        .parse()
        .map_err(|_| format!("invalid float '{}' for --zoom", s))?;
    if !z.is_finite() || z <= 0.0 {
        return Err(format!("--zoom must be finite and > 0, got '{}'", s));
    }
    Ok(z)
}

fn parse_finite_f64(flag: &str, s: &str) -> Result<f64, String> {
    let v: f64 = s
        .trim()
        .parse()
        .map_err(|_| format!("invalid float '{}' for {}", s, flag))?;
    if !v.is_finite() {
        return Err(format!("{} must be finite, got '{}'", flag, s));
    }
    Ok(v)
}

fn parse_u8(flag: &str, s: &str) -> Result<u8, String> {
    s.trim()
        .parse::<u8>()
        .map_err(|_| format!("invalid state id '{}' for {}", s, flag))
}

fn take_flag_val<'a>(args: &'a [String], i: &mut usize) -> Result<&'a str, String> {
    let flag = args[*i].as_str();
    if *i + 1 >= args.len() {
        return Err(format!("flag '{}' requires a value", flag));
    }
    *i += 1;
    Ok(args[*i].as_str())
}

fn has_help_flag(args: &[String]) -> bool {
    args.iter().any(|a| matches!(a.as_str(), "-h" | "--help"))
}

struct LoadedSource {
    graph: VuxScreenGraph,
    preset: Option<ScreenPreset>,
    stem: String,
    source_label: String,
}

fn resolve_loaded_source(
    preset_flag: Option<String>,
    file_flag: Option<String>,
    positional: Option<String>,
) -> Result<LoadedSource, String> {
    match (preset_flag, file_flag, positional) {
        (Some(_), Some(_), _) => Err("cannot specify both --preset and --file".into()),
        (Some(_), _, Some(_)) => Err("cannot specify both --preset and positional source".into()),
        (_, Some(_), Some(_)) => Err("cannot specify both --file and positional source".into()),
        (Some(name), None, None) => {
            let p = ScreenPreset::parse(&name)
                .ok_or_else(|| format!("unknown preset '{}'", name))?;
            let graph = p.build();
            graph
                .validate()
                .map_err(|e| format!("preset validation failed: {:?}", e))?;
            Ok(LoadedSource {
                graph,
                preset: Some(p),
                stem: p.cli_name().to_string(),
                source_label: p.cli_name().to_string(),
            })
        }
        (None, Some(path_str), None) => load_graph_from_file(&path_str),
        (None, None, Some(src)) => {
            if let Some(p) = ScreenPreset::parse(&src) {
                let graph = p.build();
                graph
                    .validate()
                    .map_err(|e| format!("preset validation failed: {:?}", e))?;
                Ok(LoadedSource {
                    graph,
                    preset: Some(p),
                    stem: p.cli_name().to_string(),
                    source_label: p.cli_name().to_string(),
                })
            } else {
                load_graph_from_file(&src)
            }
        }
        (None, None, None) => {
            Err("missing screen source (<preset_or_file>, --preset <name>, or --file <path>)".into())
        }
    }
}

fn load_graph_from_file(path_str: &str) -> Result<LoadedSource, String> {
    let path = Path::new(path_str);
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("failed reading screen file '{}': {}", path_str, e))?;
    let graph = VuxScreenGraph::from_canonical_json(&raw)
        .or_else(|_| migrate_sor_v1_to_v2(&raw))
        .map_err(|e| format!("invalid VuxScreenGraph in '{}': {:?}", path_str, e))?;
    graph
        .validate()
        .map_err(|e| format!("VuxScreenGraph validation failed for '{}': {:?}", path_str, e))?;
    let raw_stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&graph.id);
    Ok(LoadedSource {
        stem: sanitize_stem(raw_stem),
        graph,
        preset: None,
        source_label: path_str.to_string(),
    })
}

fn write_text_file(path: &Path, contents: &str) -> Result<(), String> {
    write_bytes_file(path, contents.as_bytes())
}

fn write_bytes_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir '{}': {}", parent.display(), e))?;
    }
    fs::write(path, bytes).map_err(|e| format!("write '{}': {}", path.display(), e))
}

// ============================================================================
// Deterministic JSON Serialization Helpers (Codec-IO BTreeMap, Zero Timestamps)
// ============================================================================

fn nyquist_str(status: NyquistStatus) -> &'static str {
    match status {
        NyquistStatus::FullAsciiLegible => "FullAsciiLegible",
        NyquistStatus::DegradedUppercase => "DegradedUppercase",
        NyquistStatus::SymbolicBrailleFallback => "SymbolicBrailleFallback",
    }
}

fn diagnostics_to_json(d: &TargetDiagnostics) -> JsonVal {
    let mut obj = JsonVal::obj();
    obj.insert("dq_in_bounds".into(), JsonVal::Bool(d.dq_in_bounds));
    obj.insert(
        "out_of_dq_nodes".into(),
        JsonVal::Arr(
            d.out_of_dq_nodes
                .iter()
                .map(|&n| JsonVal::Uint(n as u64))
                .collect(),
        ),
    );
    obj.insert(
        "nyquist_worst".into(),
        JsonVal::str_val(nyquist_str(d.nyquist_worst)),
    );
    obj.insert(
        "nyquist_warnings".into(),
        JsonVal::Uint(d.nyquist_warnings as u64),
    );
    obj.insert(
        "braille_estimated_bytes".into(),
        JsonVal::Uint(d.braille_estimated_bytes as u64),
    );
    obj.insert(
        "braille_within_cap".into(),
        JsonVal::Bool(d.braille_within_cap),
    );
    obj.insert(
        "min_wcag_contrast".into(),
        JsonVal::Float(d.min_wcag_contrast),
    );
    obj.insert(
        "wcag_aa_failures".into(),
        JsonVal::Uint(d.wcag_aa_failures as u64),
    );
    obj.insert(
        "wcag_warnings".into(),
        JsonVal::Arr(
            d.wcag_warnings
                .iter()
                .map(|&n| JsonVal::Uint(n as u64))
                .collect(),
        ),
    );
    obj.insert("bsp_max_depth".into(), JsonVal::Uint(d.bsp_max_depth as u64));
    obj.insert("bsp_depth_ok".into(), JsonVal::Bool(d.bsp_depth_ok));
    obj.insert(
        "smin_samples".into(),
        JsonVal::Arr(d.smin_samples.iter().map(|&v| JsonVal::Float(v)).collect()),
    );
    obj.insert(
        "morph_samples".into(),
        JsonVal::Arr(d.morph_samples.iter().map(|&v| JsonVal::Float(v)).collect()),
    );
    obj.insert("z_buffer_bytes".into(), JsonVal::Uint(0));
    JsonVal::from_obj(obj)
}

fn diagnostics_bundle_json(graph: &VuxScreenGraph, proj: &ProjectionResult) -> Result<String, String> {
    let mut aria_nodes = Vec::with_capacity(proj.aria_tree.nodes.len());
    for n in &proj.aria_tree.nodes {
        let mut ao = JsonVal::obj();
        ao.insert("dom_node_id".into(), JsonVal::Uint(n.dom_node_id as u64));
        ao.insert("role".into(), JsonVal::str_val(&n.role));
        ao.insert("name".into(), JsonVal::str_val(&n.name));
        ao.insert("value".into(), JsonVal::str_val(&n.value));
        ao.insert("focusable".into(), JsonVal::Bool(n.focusable));
        ao.insert(
            "tab_index".into(),
            match n.tab_index {
                Some(t) => JsonVal::Int(t as i64),
                None => JsonVal::Null,
            },
        );
        ao.insert(
            "wcag_contrast".into(),
            match n.wcag_contrast {
                Some(c) => JsonVal::Float(c),
                None => JsonVal::Null,
            },
        );
        aria_nodes.push(JsonVal::from_obj(ao));
    }

    let mut root = JsonVal::obj();
    root.insert(
        "schema_version".into(),
        JsonVal::str_val("vux-aria-wcag-diagnostics/1.0"),
    );
    root.insert(
        "aria_schema_version".into(),
        JsonVal::str_val(SCREEN_ARIA_SCHEMA_VERSION),
    );
    root.insert("id".into(), JsonVal::str_val(&graph.id));
    root.insert("target".into(), JsonVal::str_val(proj.target.as_str()));
    root.insert(
        "sor_sha256".into(),
        JsonVal::str_val(bytes_to_hex(&proj.sor_sha256)),
    );
    root.insert(
        "projection_sha256".into(),
        JsonVal::str_val(bytes_to_hex(&proj.projection_sha256)),
    );
    root.insert(
        "wcag_aa_passed".into(),
        JsonVal::Bool(proj.diagnostics.wcag_aa_failures == 0),
    );
    root.insert("z_buffer_bytes".into(), JsonVal::Uint(0));
    root.insert(
        "focus_order".into(),
        JsonVal::Arr(
            proj.focus_order
                .iter()
                .map(|&f| JsonVal::Uint(f as u64))
                .collect(),
        ),
    );
    root.insert("diagnostics".into(), diagnostics_to_json(&proj.diagnostics));
    root.insert("aria_nodes".into(), JsonVal::Arr(aria_nodes));

    JsonVal::from_obj(root)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))
}

fn projection_summary_obj(
    graph: &VuxScreenGraph,
    preset: Option<ScreenPreset>,
    proj: &ProjectionResult,
) -> BTreeMap<String, JsonVal> {
    let sor_hex = bytes_to_hex(&proj.sor_sha256);
    let proj_hex = bytes_to_hex(&proj.projection_sha256);

    let mut vp_obj = JsonVal::obj();
    vp_obj.insert("width".into(), JsonVal::Uint(proj.viewport.width as u64));
    vp_obj.insert("height".into(), JsonVal::Uint(proj.viewport.height as u64));
    vp_obj.insert("dpi_scale".into(), JsonVal::Float(proj.viewport.dpi_scale));
    vp_obj.insert("bit_depth".into(), JsonVal::Uint(proj.viewport.bit_depth as u64));

    let mut cam_obj = JsonVal::obj();
    cam_obj.insert("orthographic".into(), JsonVal::Bool(proj.camera.orthographic));
    cam_obj.insert("zoom".into(), JsonVal::Float(proj.camera.zoom));
    cam_obj.insert("fov_y_rad".into(), JsonVal::Float(proj.camera.fov_y_rad));

    let mut root = JsonVal::obj();
    root.insert("schema_version".into(), JsonVal::Uint(graph.schema_version as u64));
    root.insert("id".into(), JsonVal::str_val(&graph.id));
    root.insert("title".into(), JsonVal::str_val(&graph.title));
    if let Some(p) = preset {
        root.insert("preset".into(), JsonVal::str_val(p.cli_name()));
    }
    root.insert("mode_hint".into(), JsonVal::str_val(graph.mode_hint.as_str()));
    root.insert("target".into(), JsonVal::str_val(proj.target.as_str()));
    root.insert("time_s".into(), JsonVal::Float(proj.time_s));
    root.insert("state_id".into(), JsonVal::Uint(proj.state_id as u64));
    root.insert("sha256".into(), JsonVal::str_val(&sor_hex));
    root.insert("sor_sha256".into(), JsonVal::str_val(&sor_hex));
    root.insert("projection_sha256".into(), JsonVal::str_val(&proj_hex));
    root.insert("node_count".into(), JsonVal::Uint(graph.nodes.len() as u64));
    root.insert(
        "state_count".into(),
        JsonVal::Uint(graph.state_machine.states.len() as u64),
    );
    root.insert(
        "snap_block_count".into(),
        JsonVal::Uint(graph.snap_blocks.len() as u64),
    );
    root.insert(
        "keyframe_track_count".into(),
        JsonVal::Uint(graph.keyframes.len() as u64),
    );
    root.insert(
        "primitive_count".into(),
        JsonVal::Uint(proj.primitives.len() as u64),
    );
    root.insert(
        "glyph_count".into(),
        JsonVal::Uint(proj.positioned_glyphs.len() as u64),
    );
    root.insert(
        "glyph_run_count".into(),
        JsonVal::Uint(proj.glyph_runs.len() as u64),
    );
    root.insert(
        "aria_node_count".into(),
        JsonVal::Uint(proj.aria_tree.nodes.len() as u64),
    );
    root.insert(
        "focus_order".into(),
        JsonVal::Arr(
            proj.focus_order
                .iter()
                .map(|&f| JsonVal::Uint(f as u64))
                .collect(),
        ),
    );
    root.insert("has_bsp".into(), JsonVal::Bool(proj.bsp.is_some()));
    root.insert("has_q16_input".into(), JsonVal::Bool(proj.q16_input.is_some()));
    root.insert("z_buffer_bytes".into(), JsonVal::Uint(0));
    root.insert("viewport".into(), JsonVal::from_obj(vp_obj));
    root.insert("camera".into(), JsonVal::from_obj(cam_obj));
    root.insert("diagnostics".into(), diagnostics_to_json(&proj.diagnostics));
    root
}

// ============================================================================
// Usage & Top-Level Dispatch
// ============================================================================

fn print_screen_usage() {
    println!(
        "vux screen — Equation-SoR Screen Compiler & Multi-Backend Exporter\n\
         \n\
         USAGE:\n\
           vux screen list\n\
           vux screen inspect <preset_or_file> [--preset <name>] [--file <path>] [--target <t>] [--time <f64>] [--state <u8>] [--aria <path>] [--diagnostics-out <path>] [-o|--out <path>]\n\
           vux screen validate <preset_or_file> [--preset <name>] [--file <path>] [-o|--out <path>]\n\
           vux screen hash <preset_or_file> [--preset <name>] [--file <path>] [--target <t>] [--time <f64>] [--state <u8>] [-o|--out <path>]\n\
           vux screen project <preset_or_file> [--preset <name>] [--file <path>] [--target <t>] [--time <f64>] [--state <u8>] [--aria <path>] [--diagnostics-out <path>] [-o|--out <path>]\n\
           vux screen render <preset_or_file> [--preset <name>] [--file <path>] [--backend|-b <braille|mono1bit|png|svg|hpgl|canvas2d|webgl2|all>] [--target <t>] [--time <f64>] [--state <u8>] [--width <W>] [--height <H>] [--zoom <Z>] [--tilt <DEG>] [--out-dir <dir>] [-o|--out <path>] [--aria <path>] [--diagnostics-out <path>] [--receipt <path>]\n\
           vux screen export <preset_or_file> [--preset <name>] [--file <path>] [-o|--out <path>]\n\
           vux screen export-preset <preset_or_file> [--preset <name>] [--file <path>] [-o|--out <path>]\n\
           vux screen migrate <file> [-o|--out <path>]"
    );
}

pub fn run_screen_cli(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_screen_usage();
        return Ok(0);
    }
    match args[0].as_str() {
        "list" => cmd_list(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "validate" => cmd_validate(&args[1..]),
        "hash" => cmd_hash(&args[1..]),
        "project" => cmd_project(&args[1..]),
        "render" => cmd_render(&args[1..]),
        "export" | "export-preset" => cmd_export(&args[1..]),
        "migrate" => cmd_migrate(&args[1..]),
        other => Err(format!("unknown screen subcommand '{}'", other)),
    }
}

fn cmd_migrate(args: &[String]) -> Result<u8, String> {
    if has_help_flag(args) {
        println!("usage: vux screen migrate <file> [-o|--out <path>]");
        return Ok(0);
    }
    let mut input: Option<String> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" => input = Some(take_flag_val(args, &mut i)?.to_string()),
            "-o" | "--out" => out_path = Some(PathBuf::from(take_flag_val(args, &mut i)?)),
            tok if tok.starts_with('-') => return Err(format!("unknown flag '{}'", tok)),
            tok => {
                if input.is_some() {
                    return Err(format!("unexpected positional argument '{}'", tok));
                }
                input = Some(tok.to_string());
            }
        }
        i += 1;
    }
    let path_str = input.ok_or_else(|| "missing input file for `vux screen migrate`".to_string())?;
    let raw = fs::read_to_string(&path_str)
        .map_err(|e| format!("failed reading '{}': {}", path_str, e))?;
    let migrated = migrate_sor_v1_to_v2(&raw)
        .map_err(|e| format!("v1->v2 migration failed for '{}': {:?}", path_str, e))?;
    let json = migrated
        .to_canonical_json()
        .map_err(|e| format!("canonical v2 serialization failed: {:?}", e))?;
    if let Some(p) = out_path {
        write_text_file(&p, &json)?;
    } else {
        println!("{}", json);
    }
    Ok(0)
}

// ============================================================================
// Subcommand: list
// ============================================================================

fn cmd_list(args: &[String]) -> Result<u8, String> {
    if has_help_flag(args) {
        println!("usage: vux screen list [-o|--out <path>]");
        return Ok(0);
    }
    let mut out_path: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--out" => out_path = Some(PathBuf::from(take_flag_val(args, &mut i)?)),
            tok if tok.starts_with('-') => return Err(format!("unknown flag '{}'", tok)),
            tok => return Err(format!("unexpected positional argument '{}'", tok)),
        }
        i += 1;
    }

    let mut presets_arr = Vec::with_capacity(ScreenPreset::ALL.len());
    for p in ScreenPreset::ALL {
        let g = p.build();
        let sha = g.sha256().map_err(|e| format!("sha256 error: {:?}", e))?;
        let mut o = JsonVal::obj();
        o.insert("name".into(), JsonVal::str_val(p.cli_name()));
        o.insert("id".into(), JsonVal::str_val(&g.id));
        o.insert("title".into(), JsonVal::str_val(&g.title));
        o.insert(
            "default_target".into(),
            JsonVal::str_val(p.default_target().as_str()),
        );
        o.insert("mode_hint".into(), JsonVal::str_val(g.mode_hint.as_str()));
        o.insert("node_count".into(), JsonVal::Uint(g.nodes.len() as u64));
        o.insert(
            "state_count".into(),
            JsonVal::Uint(g.state_machine.states.len() as u64),
        );
        o.insert("sha256".into(), JsonVal::str_val(bytes_to_hex(&sha)));
        presets_arr.push(JsonVal::from_obj(o));
    }

    let mut root = JsonVal::obj();
    root.insert("schema_version".into(), JsonVal::Uint(1));
    root.insert("presets".into(), JsonVal::Arr(presets_arr));
    let txt = JsonVal::from_obj(root)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;
    if let Some(p) = out_path {
        write_text_file(&p, &txt)?;
    } else {
        print!("{}", txt);
    }
    Ok(0)
}

// ============================================================================
// Subcommand: inspect / project / hash / validate
// ============================================================================

struct CommonQueryArgs {
    source: LoadedSource,
    target: RuntimeTarget,
    time_s: f64,
    state_id: u8,
    aria_out: Option<PathBuf>,
    diagnostics_out: Option<PathBuf>,
    out_path: Option<PathBuf>,
}

fn parse_common_query_args(args: &[String], allow_aria_diag: bool) -> Result<CommonQueryArgs, String> {
    let mut preset_flag: Option<String> = None;
    let mut file_flag: Option<String> = None;
    let mut positional: Option<String> = None;
    let mut target_flag: Option<RuntimeTarget> = None;
    let mut time_s = 0.0_f64;
    let mut state_id: Option<u8> = None;
    let mut aria_out: Option<PathBuf> = None;
    let mut diagnostics_out: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => preset_flag = Some(take_flag_val(args, &mut i)?.to_string()),
            "--file" => file_flag = Some(take_flag_val(args, &mut i)?.to_string()),
            "--target" => {
                let val = take_flag_val(args, &mut i)?;
                target_flag = Some(parse_runtime_target(val)?);
            }
            "--time" => {
                let val = take_flag_val(args, &mut i)?;
                time_s = parse_finite_f64("--time", val)?;
            }
            "--state" => {
                let val = take_flag_val(args, &mut i)?;
                state_id = Some(parse_u8("--state", val)?);
            }
            "--aria" if allow_aria_diag => {
                aria_out = Some(PathBuf::from(take_flag_val(args, &mut i)?));
            }
            "--diagnostics-out" if allow_aria_diag => {
                diagnostics_out = Some(PathBuf::from(take_flag_val(args, &mut i)?));
            }
            "-o" | "--out" => {
                out_path = Some(PathBuf::from(take_flag_val(args, &mut i)?));
            }
            tok if tok.starts_with('-') => return Err(format!("unknown flag '{}'", tok)),
            tok => {
                if positional.is_some() {
                    return Err(format!("unexpected positional argument '{}'", tok));
                }
                positional = Some(tok.to_string());
            }
        }
        i += 1;
    }

    let source = resolve_loaded_source(preset_flag, file_flag, positional)?;
    let target = target_flag.unwrap_or_else(|| infer_default_target(&source.graph, source.preset));
    let resolved_state = resolve_state_id(&source.graph, state_id)?;

    Ok(CommonQueryArgs {
        source,
        target,
        time_s,
        state_id: resolved_state,
        aria_out,
        diagnostics_out,
        out_path,
    })
}

fn cmd_inspect(args: &[String]) -> Result<u8, String> {
    if has_help_flag(args) {
        println!(
            "usage: vux screen inspect <preset_or_file> [--preset <name>] [--file <path>] [--target <t>] [--time <f64>] [--state <u8>] [--aria <path>] [--diagnostics-out <path>] [-o|--out <path>]"
        );
        return Ok(0);
    }
    let parsed = parse_common_query_args(args, true)?;
    let proj = project_screen(
        &parsed.source.graph,
        parsed.target,
        parsed.time_s,
        parsed.state_id,
    )
    .map_err(|e| format!("screen projection failed: {:?}", e))?;

    if let Some(ref aria_p) = parsed.aria_out {
        let aria_json = proj
            .aria_tree
            .to_json()
            .map_err(|e| format!("ARIA serialization failed: {:?}", e))?;
        write_text_file(aria_p, &aria_json)?;
    }
    if let Some(ref diag_p) = parsed.diagnostics_out {
        let diag_json = diagnostics_bundle_json(&parsed.source.graph, &proj)?;
        write_text_file(diag_p, &diag_json)?;
    }

    let mut obj = projection_summary_obj(&parsed.source.graph, parsed.source.preset, &proj);
    obj.insert("source".into(), JsonVal::str_val(&parsed.source.source_label));
    let txt = JsonVal::from_obj(obj)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;
    if let Some(p) = parsed.out_path {
        write_text_file(&p, &txt)?;
    } else {
        print!("{}", txt);
    }
    Ok(0)
}

fn cmd_project(args: &[String]) -> Result<u8, String> {
    if has_help_flag(args) {
        println!(
            "usage: vux screen project <preset_or_file> [--preset <name>] [--file <path>] [--target <t>] [--time <f64>] [--state <u8>] [--aria <path>] [--diagnostics-out <path>] [-o|--out <path>]"
        );
        return Ok(0);
    }
    let parsed = parse_common_query_args(args, true)?;
    let proj = project_screen(
        &parsed.source.graph,
        parsed.target,
        parsed.time_s,
        parsed.state_id,
    )
    .map_err(|e| format!("screen projection failed: {:?}", e))?;

    if let Some(ref aria_p) = parsed.aria_out {
        let aria_json = proj
            .aria_tree
            .to_json()
            .map_err(|e| format!("ARIA serialization failed: {:?}", e))?;
        write_text_file(aria_p, &aria_json)?;
    }
    if let Some(ref diag_p) = parsed.diagnostics_out {
        let diag_json = diagnostics_bundle_json(&parsed.source.graph, &proj)?;
        write_text_file(diag_p, &diag_json)?;
    }

    let obj = projection_summary_obj(&parsed.source.graph, parsed.source.preset, &proj);
    let txt = JsonVal::from_obj(obj)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;
    if let Some(p) = parsed.out_path {
        write_text_file(&p, &txt)?;
    } else {
        print!("{}", txt);
    }
    Ok(0)
}

fn cmd_validate(args: &[String]) -> Result<u8, String> {
    if has_help_flag(args) {
        println!(
            "usage: vux screen validate <preset_or_file> [--preset <name>] [--file <path>] [-o|--out <path>]"
        );
        return Ok(0);
    }
    let mut preset_flag: Option<String> = None;
    let mut file_flag: Option<String> = None;
    let mut positional: Option<String> = None;
    let mut out_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => preset_flag = Some(take_flag_val(args, &mut i)?.to_string()),
            "--file" => file_flag = Some(take_flag_val(args, &mut i)?.to_string()),
            "-o" | "--out" => {
                out_path = Some(PathBuf::from(take_flag_val(args, &mut i)?));
            }
            tok if tok.starts_with('-') => return Err(format!("unknown flag '{}'", tok)),
            tok => {
                if positional.is_some() {
                    return Err(format!("unexpected positional argument '{}'", tok));
                }
                positional = Some(tok.to_string());
            }
        }
        i += 1;
    }

    let source = resolve_loaded_source(preset_flag, file_flag, positional)?;
    source
        .graph
        .validate()
        .map_err(|e| format!("validation failed: {:?}", e))?;
    let mut cloned = source.graph.clone();
    cloned
        .compile_snap_blocks()
        .map_err(|e| format!("snap-block validation failed: {:?}", e))?;
    let sha = source
        .graph
        .sha256()
        .map_err(|e| format!("sha256 failed: {:?}", e))?;

    let mut root = JsonVal::obj();
    root.insert("valid".into(), JsonVal::Bool(true));
    root.insert(
        "schema_version".into(),
        JsonVal::Uint(source.graph.schema_version as u64),
    );
    root.insert("id".into(), JsonVal::str_val(&source.graph.id));
    root.insert("title".into(), JsonVal::str_val(&source.graph.title));
    root.insert(
        "node_count".into(),
        JsonVal::Uint(source.graph.nodes.len() as u64),
    );
    root.insert(
        "snap_block_count".into(),
        JsonVal::Uint(source.graph.snap_blocks.len() as u64),
    );
    root.insert("sha256".into(), JsonVal::str_val(bytes_to_hex(&sha)));

    let txt = JsonVal::from_obj(root)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;
    if let Some(p) = out_path {
        write_text_file(&p, &txt)?;
    } else {
        print!("{}", txt);
    }
    Ok(0)
}

fn cmd_hash(args: &[String]) -> Result<u8, String> {
    if has_help_flag(args) {
        println!(
            "usage: vux screen hash <preset_or_file> [--preset <name>] [--file <path>] [--target <t>] [--time <f64>] [--state <u8>] [-o|--out <path>]"
        );
        return Ok(0);
    }
    let parsed = parse_common_query_args(args, false)?;
    let proj = project_screen(
        &parsed.source.graph,
        parsed.target,
        parsed.time_s,
        parsed.state_id,
    )
    .map_err(|e| format!("projection hash failed: {:?}", e))?;

    let sor_hex = bytes_to_hex(&proj.sor_sha256);
    let proj_hex = bytes_to_hex(&proj.projection_sha256);

    let mut root = JsonVal::obj();
    root.insert("id".into(), JsonVal::str_val(&parsed.source.graph.id));
    root.insert("target".into(), JsonVal::str_val(proj.target.as_str()));
    root.insert("time_s".into(), JsonVal::Float(proj.time_s));
    root.insert("state_id".into(), JsonVal::Uint(proj.state_id as u64));
    root.insert("sha256".into(), JsonVal::str_val(&sor_hex));
    root.insert("sor_sha256".into(), JsonVal::str_val(&sor_hex));
    root.insert("projection_sha256".into(), JsonVal::str_val(&proj_hex));

    let txt = JsonVal::from_obj(root)
        .to_pretty_json()
        .map_err(|e| format!("{:?}", e))?;
    if let Some(p) = parsed.out_path {
        write_text_file(&p, &txt)?;
    } else {
        print!("{}", txt);
    }
    Ok(0)
}

// ============================================================================
// Subcommand: export / export-preset
// ============================================================================

fn cmd_export(args: &[String]) -> Result<u8, String> {
    if has_help_flag(args) {
        println!(
            "usage: vux screen export <preset_or_file> [--preset <name>] [--file <path>] [-o|--out <path>]"
        );
        return Ok(0);
    }
    let mut preset_flag: Option<String> = None;
    let mut file_flag: Option<String> = None;
    let mut positional: Option<String> = None;
    let mut out_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => preset_flag = Some(take_flag_val(args, &mut i)?.to_string()),
            "--file" => file_flag = Some(take_flag_val(args, &mut i)?.to_string()),
            "-o" | "--out" => {
                out_path = Some(PathBuf::from(take_flag_val(args, &mut i)?));
            }
            tok if tok.starts_with('-') => return Err(format!("unknown flag '{}'", tok)),
            tok => {
                if positional.is_some() {
                    return Err(format!("unexpected positional argument '{}'", tok));
                }
                positional = Some(tok.to_string());
            }
        }
        i += 1;
    }

    let source = resolve_loaded_source(preset_flag, file_flag, positional)?;
    let canonical = source
        .graph
        .to_canonical_json()
        .map_err(|e| format!("canonical JSON serialization failed: {:?}", e))?;
    let sha = source
        .graph
        .sha256()
        .map_err(|e| format!("sha256 failed: {:?}", e))?;

    if let Some(p) = out_path {
        write_text_file(&p, &canonical)?;
        let mut receipt = JsonVal::obj();
        receipt.insert("id".into(), JsonVal::str_val(&source.graph.id));
        receipt.insert(
            "output".into(),
            JsonVal::str_val(p.to_string_lossy().as_ref()),
        );
        receipt.insert("bytes".into(), JsonVal::Uint(canonical.len() as u64));
        receipt.insert("sha256".into(), JsonVal::str_val(bytes_to_hex(&sha)));
        let rtxt = JsonVal::from_obj(receipt)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?;
        print!("{}", rtxt);
    } else {
        println!("{}", canonical);
    }
    Ok(0)
}

// ============================================================================
// Subcommand: render
// ============================================================================

fn apply_camera_overrides(
    mut cam: Camera3D,
    zoom_mult: Option<f64>,
    tilt_deg: Option<f64>,
) -> Result<Camera3D, String> {
    if let Some(z) = zoom_mult {
        cam.zoom *= z;
        if !cam.zoom.is_finite() || cam.zoom <= 0.0 {
            return Err("effective camera zoom is non-finite or <= 0".into());
        }
    }
    if let Some(deg) = tilt_deg {
        let dist = (cam.eye - cam.target).length().max(1.0);
        let tilt = deg * PI / 180.0;
        cam.eye = Vec3::new(
            cam.target.x + dist * sin_f64(tilt) * 0.4,
            cam.target.y - dist * sin_f64(tilt) * 0.6,
            cam.target.z + dist * cos_f64(tilt).max(0.15),
        );
    }
    Ok(cam)
}

fn render_projection_on_backend(
    proj: &ProjectionResult,
    backend: BackendTarget,
    width_override: Option<u32>,
    height_override: Option<u32>,
    zoom_mult: Option<f64>,
    tilt_deg: Option<f64>,
) -> Result<(RenderOutput, bool), String> {
    let mut vp = proj.viewport;
    if let Some(w) = width_override {
        vp.width = w;
    }
    if let Some(h) = height_override {
        vp.height = h;
    }
    vp.bit_depth = match backend {
        BackendTarget::Braille | BackendTarget::Mono1Bit => 1,
        _ => 8,
    };
    validate_render_viewport(backend, vp.width, vp.height)?;

    let cam = apply_camera_overrides(proj.camera, zoom_mult, tilt_deg)?;
    let mut inp: RenderInput<'_> = proj.as_render_input();
    inp.viewport = vp;
    inp.camera = cam;

    let out = match backend {
        BackendTarget::Braille => BrailleTtyBackend::mono().render(&inp),
        BackendTarget::Mono1Bit => Mono1BitBackend::pbm_p4().render(&inp),
        BackendTarget::Png => RgbRasterBackend::png().render(&inp),
        BackendTarget::Svg => SvgPathBackend::new(3).render(&inp),
        BackendTarget::Hpgl => PlotterHpglBackend::hpgl2().render(&inp),
        BackendTarget::Canvas2d => Canvas2dJsBackend::new(3).render(&inp),
        BackendTarget::Webgl2 => Webgl2SdfBackend::json().render(&inp),
    }
    .map_err(|e| format!("{} render failed: {:?}", backend.cli_name(), e))?;

    if out.z_buffer_bytes != 0 {
        return Err(format!(
            "DIR-01 invariant violated: {} reported z_buffer_bytes={}",
            backend.cli_name(),
            out.z_buffer_bytes
        ));
    }

    let js_clean = if backend == BackendTarget::Canvas2d {
        let s = out
            .as_str()
            .map_err(|e| format!("canvas2d UTF-8 decode failed: {:?}", e))?;
        audit_js_banlist(s)
            .map_err(|e| format!("DIR-01 canvas2d JS banlist violation: {:?}", e))?;
        true
    } else {
        true
    };

    Ok((out, js_clean))
}

fn backend_entry_json(
    backend: BackendTarget,
    file_name: &str,
    target: RuntimeTarget,
    proj: &ProjectionResult,
    out: &RenderOutput,
    js_clean: bool,
) -> JsonVal {
    let mut obj = JsonVal::obj();
    obj.insert("backend".into(), JsonVal::str_val(backend.cli_name()));
    obj.insert("file".into(), JsonVal::str_val(file_name));
    obj.insert("target".into(), JsonVal::str_val(target.as_str()));
    obj.insert("width".into(), JsonVal::Uint(out.viewport_w as u64));
    obj.insert("height".into(), JsonVal::Uint(out.viewport_h as u64));
    obj.insert("bytes".into(), JsonVal::Uint(out.bytes.len() as u64));
    obj.insert("sha256".into(), JsonVal::str_val(out.sha256_hex()));
    obj.insert(
        "projection_sha256".into(),
        JsonVal::str_val(bytes_to_hex(&proj.projection_sha256)),
    );
    obj.insert(
        "z_buffer_bytes".into(),
        JsonVal::Uint(out.z_buffer_bytes as u64),
    );
    obj.insert(
        "primitives_drawn".into(),
        JsonVal::Uint(out.primitives_drawn as u64),
    );
    obj.insert("glyphs_drawn".into(), JsonVal::Uint(out.glyphs_drawn as u64));
    obj.insert(
        "max_bsp_depth_visited".into(),
        JsonVal::Uint(out.max_bsp_depth_visited as u64),
    );
    obj.insert("js_banlist_clean".into(), JsonVal::Bool(js_clean));
    JsonVal::from_obj(obj)
}

fn cmd_render(args: &[String]) -> Result<u8, String> {
    if has_help_flag(args) {
        println!(
            "usage: vux screen render <preset_or_file> [--preset <name>] [--file <path>] [--backend|-b <braille|mono1bit|png|svg|hpgl|canvas2d|webgl2|all>] [--target <t>] [--time <f64>] [--state <u8>] [--width <W>] [--height <H>] [--zoom <Z>] [--tilt <DEG>] [--out-dir <dir>] [-o|--out <path>] [--aria <path>] [--diagnostics-out <path>] [--receipt <path>]"
        );
        return Ok(0);
    }

    let mut preset_flag: Option<String> = None;
    let mut file_flag: Option<String> = None;
    let mut positional: Option<String> = None;
    let mut backend_str = "all".to_string();
    let mut target_flag: Option<RuntimeTarget> = None;
    let mut time_s = 0.0_f64;
    let mut state_id: Option<u8> = None;
    let mut width_override: Option<u32> = None;
    let mut height_override: Option<u32> = None;
    let mut zoom_override: Option<f64> = None;
    let mut tilt_override: Option<f64> = None;
    let mut out_dir_flag: Option<PathBuf> = None;
    let mut out_flag: Option<PathBuf> = None;
    let mut aria_out: Option<PathBuf> = None;
    let mut diagnostics_out: Option<PathBuf> = None;
    let mut receipt_out: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => preset_flag = Some(take_flag_val(args, &mut i)?.to_string()),
            "--file" => file_flag = Some(take_flag_val(args, &mut i)?.to_string()),
            "--backend" | "-b" => {
                backend_str = take_flag_val(args, &mut i)?.to_string();
            }
            "--target" => {
                let val = take_flag_val(args, &mut i)?;
                target_flag = Some(parse_runtime_target(val)?);
            }
            "--time" => {
                let val = take_flag_val(args, &mut i)?;
                time_s = parse_finite_f64("--time", val)?;
            }
            "--state" => {
                let val = take_flag_val(args, &mut i)?;
                state_id = Some(parse_u8("--state", val)?);
            }
            "--width" => {
                let val = take_flag_val(args, &mut i)?;
                width_override = Some(parse_dim("--width", val)?);
            }
            "--height" => {
                let val = take_flag_val(args, &mut i)?;
                height_override = Some(parse_dim("--height", val)?);
            }
            "--zoom" => {
                let val = take_flag_val(args, &mut i)?;
                zoom_override = Some(parse_zoom(val)?);
            }
            "--tilt" => {
                let val = take_flag_val(args, &mut i)?;
                tilt_override = Some(parse_finite_f64("--tilt", val)?);
            }
            "--out-dir" => {
                out_dir_flag = Some(PathBuf::from(take_flag_val(args, &mut i)?));
            }
            "-o" | "--out" => {
                out_flag = Some(PathBuf::from(take_flag_val(args, &mut i)?));
            }
            "--aria" => {
                aria_out = Some(PathBuf::from(take_flag_val(args, &mut i)?));
            }
            "--diagnostics-out" => {
                diagnostics_out = Some(PathBuf::from(take_flag_val(args, &mut i)?));
            }
            "--receipt" => {
                receipt_out = Some(PathBuf::from(take_flag_val(args, &mut i)?));
            }
            tok if tok.starts_with('-') => return Err(format!("unknown flag '{}'", tok)),
            tok => {
                if positional.is_some() {
                    return Err(format!("unexpected positional argument '{}'", tok));
                }
                positional = Some(tok.to_string());
            }
        }
        i += 1;
    }

    if out_dir_flag.is_some() && out_flag.is_some() {
        return Err("cannot specify both --out-dir and -o/--out".into());
    }

    let source = resolve_loaded_source(preset_flag, file_flag, positional)?;
    let default_target = infer_default_target(&source.graph, source.preset);
    let resolved_state = resolve_state_id(&source.graph, state_id)?;

    if backend_str.eq_ignore_ascii_case("all") {
        let out_dir = out_dir_flag
            .or(out_flag)
            .unwrap_or_else(|| PathBuf::from("proofs/screens").join(&source.stem));

        let mut planned = Vec::with_capacity(BackendTarget::ALL.len());
        for backend in BackendTarget::ALL {
            let target =
                target_flag.unwrap_or_else(|| natural_target_for_backend(backend, default_target));
            let proj = project_screen(&source.graph, target, time_s, resolved_state)
                .map_err(|e| format!("projection failed for {}: {:?}", target.as_str(), e))?;
            let eff_w = width_override.unwrap_or(proj.viewport.width);
            let eff_h = height_override.unwrap_or(proj.viewport.height);
            validate_render_viewport(backend, eff_w, eff_h)?;
            planned.push((backend, target, proj));
        }

        let mut rendered = Vec::with_capacity(planned.len());
        for (backend, target, proj) in planned {
            let (out, js_clean) = render_projection_on_backend(
                &proj,
                backend,
                width_override,
                height_override,
                zoom_override,
                tilt_override,
            )?;
            rendered.push((backend, target, proj, out, js_clean));
        }

        fs::create_dir_all(&out_dir)
            .map_err(|e| format!("mkdir '{}': {}", out_dir.display(), e))?;

        let mut backend_entries = Vec::with_capacity(rendered.len());
        let mut primary_proj: Option<ProjectionResult> = None;

        for (backend, target, proj, out, js_clean) in rendered {
            let fname = backend_file_name(&source.stem, backend);
            let fpath = out_dir.join(&fname);
            write_bytes_file(&fpath, &out.bytes)?;

            println!(
                "  [{:12}] {:36} {:>4}x{:<4} {:>8} B  z_buf={}  sha256={}",
                out.backend.as_str(),
                fname,
                out.viewport_w,
                out.viewport_h,
                out.bytes.len(),
                out.z_buffer_bytes,
                &out.sha256_hex()[..16]
            );

            backend_entries.push(backend_entry_json(
                backend, &fname, target, &proj, &out, js_clean,
            ));
            if target == default_target || primary_proj.is_none() {
                primary_proj = Some(proj);
            }
        }

        let summary_proj = primary_proj.ok_or_else(|| "internal projection missing".to_string())?;
        let sor_hex = bytes_to_hex(&summary_proj.sor_sha256);

        let mut manifest = JsonVal::obj();
        manifest.insert("schema_version".into(), JsonVal::Uint(1));
        manifest.insert("id".into(), JsonVal::str_val(&source.graph.id));
        manifest.insert("title".into(), JsonVal::str_val(&source.graph.title));
        manifest.insert("sor_sha256".into(), JsonVal::str_val(&sor_hex));
        manifest.insert("time_s".into(), JsonVal::Float(time_s));
        manifest.insert("state_id".into(), JsonVal::Uint(resolved_state as u64));
        manifest.insert("z_buffer_bytes".into(), JsonVal::Uint(0));
        manifest.insert(
            "diagnostics".into(),
            diagnostics_to_json(&summary_proj.diagnostics),
        );
        manifest.insert("backends".into(), JsonVal::Arr(backend_entries));

        let manifest_txt = JsonVal::from_obj(manifest)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?;
        write_text_file(&out_dir.join("manifest.json"), &manifest_txt)?;

        if let Some(ref aria_p) = aria_out {
            let aria_json = summary_proj
                .aria_tree
                .to_json()
                .map_err(|e| format!("ARIA serialization failed: {:?}", e))?;
            write_text_file(aria_p, &aria_json)?;
        }
        if let Some(ref diag_p) = diagnostics_out {
            let diag_json = diagnostics_bundle_json(&source.graph, &summary_proj)?;
            write_text_file(diag_p, &diag_json)?;
        }
        if let Some(ref rec_p) = receipt_out {
            write_text_file(rec_p, &manifest_txt)?;
        }
        return Ok(0);
    }

    let backend = BackendTarget::parse(&backend_str)
        .ok_or_else(|| format!("unknown backend '{}'", backend_str))?;
    let target = target_flag.unwrap_or_else(|| natural_target_for_backend(backend, default_target));
    let proj = project_screen(&source.graph, target, time_s, resolved_state)
        .map_err(|e| format!("projection failed: {:?}", e))?;
    let (out, js_clean) = render_projection_on_backend(
        &proj,
        backend,
        width_override,
        height_override,
        zoom_override,
        tilt_override,
    )?;

    let fname = backend_file_name(&source.stem, backend);
    let out_path = if let Some(p) = out_flag {
        p
    } else if let Some(dir) = out_dir_flag {
        dir.join(&fname)
    } else {
        PathBuf::from(&fname)
    };
    write_bytes_file(&out_path, &out.bytes)?;

    if let Some(ref aria_p) = aria_out {
        let aria_json = proj
            .aria_tree
            .to_json()
            .map_err(|e| format!("ARIA serialization failed: {:?}", e))?;
        write_text_file(aria_p, &aria_json)?;
    }
    if let Some(ref diag_p) = diagnostics_out {
        let diag_json = diagnostics_bundle_json(&source.graph, &proj)?;
        write_text_file(diag_p, &diag_json)?;
    }
    if let Some(ref rec_p) = receipt_out {
        let mut rec = JsonVal::obj();
        rec.insert("schema_version".into(), JsonVal::Uint(1));
        rec.insert("id".into(), JsonVal::str_val(&source.graph.id));
        rec.insert(
            "sor_sha256".into(),
            JsonVal::str_val(bytes_to_hex(&proj.sor_sha256)),
        );
        rec.insert("z_buffer_bytes".into(), JsonVal::Uint(0));
        rec.insert("diagnostics".into(), diagnostics_to_json(&proj.diagnostics));
        rec.insert(
            "backends".into(),
            JsonVal::Arr(vec![backend_entry_json(
                backend,
                &out_path.to_string_lossy(),
                target,
                &proj,
                &out,
                js_clean,
            )]),
        );
        let rtxt = JsonVal::from_obj(rec)
            .to_pretty_json()
            .map_err(|e| format!("{:?}", e))?;
        write_text_file(rec_p, &rtxt)?;
    }

    println!(
        "rendered {} ({}) -> {} ({} bytes, z_buf={}, sha256={})",
        backend.cli_name(),
        target.as_str(),
        out_path.display(),
        out.bytes.len(),
        out.z_buffer_bytes,
        out.sha256_hex()
    );
    Ok(0)
}
