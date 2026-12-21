//! `vux demo <web|viz3d|present3d>` — First-Class Production CLI Launcher & Headless Proof Renderer
//! for VectorUX Domains 1–3 (`vux-web`, `vux-viz3d`, `vux-present3d`, `VUX-SPEC-11`).

use std::fs;
use std::path::PathBuf;

use vux_present3d::{Present3dApp, Present3dMsg};
use vux_render::{VuxScreenGraph, preset_app_inspector};
use vux_runtime::{AppTestHarness, VuxApp, WindowConfig, run_vux_app};
use vux_studio_core::export_all_5_targets;
use vux_viz3d::{Viz3dApp, Viz3dMode, Viz3dMsg};
use vux_web::WebReplacementApp;

use crate::codec_io::JsonVal;

pub fn run_demo_cli(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        println!(
            "usage: vux demo <web|viz3d|present3d|export-all> [--mode <math|bigdata|telemetry|overview|live3d>] \
             [--width <W>] [--height <H>] [--dataset-size <N>] \
             [--snapshot <out.png>] [--svg <out.svg>] [--out-dir <dir>] [--file <screen.vux>] [--app <ident>] [--wireframe]"
        );
        return Ok(0);
    }

    let domain = args[0].as_str();
    let mode_flag = find_flag(args, "--mode");
    let width: u32 = find_flag(args, "--width")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1280)
        .clamp(240, 4096);
    let height: u32 = find_flag(args, "--height")
        .and_then(|v| v.parse().ok())
        .unwrap_or(800)
        .clamp(240, 4096);
    let dataset_size: usize = find_flag(args, "--dataset-size")
        .and_then(|v| v.parse().ok())
        .unwrap_or(12_000)
        .clamp(200, 50_000);
    let wireframe = args.iter().any(|a| a == "--wireframe");
    let snap_out = find_flag(args, "--snapshot").map(PathBuf::from);
    let svg_out = find_flag(args, "--svg").map(PathBuf::from);
    let gpu_snap = find_flag(args, "--gpu-snapshot").map(PathBuf::from);

    match domain {
        "web" => {
            let mut app = WebReplacementApp::new();
            app.wireframe = wireframe;
            if snap_out.is_some() || svg_out.is_some() {
                run_headless_demo(
                    "web",
                    app,
                    width,
                    height,
                    wireframe,
                    snap_out,
                    svg_out,
                    |_| {},
                )
            } else {
                let cfg = WindowConfig {
                    title: String::from("VectorUX — Domain 1: Web Replacement Workbench"),
                    width,
                    height,
                    snapshot_and_exit_path: gpu_snap,
                };
                run_vux_app(cfg, app)?;
                Ok(0)
            }
        }
        "viz3d" => {
            let mut app = Viz3dApp::new_with_dataset_size(dataset_size);
            app.wireframe = wireframe;
            let target_mode = match mode_flag {
                Some("bigdata") => Viz3dMode::BigData,
                Some("telemetry") => Viz3dMode::Telemetry,
                _ => Viz3dMode::MathPlot,
            };
            if target_mode != Viz3dMode::MathPlot {
                app.mode = target_mode;
                app.refresh_scene();
            }
            if snap_out.is_some() || svg_out.is_some() {
                run_headless_demo(
                    "viz3d",
                    app,
                    width,
                    height,
                    wireframe,
                    snap_out,
                    svg_out,
                    |h| {
                        if target_mode == Viz3dMode::Telemetry {
                            h.send(Viz3dMsg::TickTelemetry(200));
                        }
                    },
                )
            } else {
                let cfg = WindowConfig {
                    title: format!("VectorUX — Domain 2: 3D Viz ({})", target_mode.label()),
                    width,
                    height,
                    snapshot_and_exit_path: gpu_snap,
                };
                run_vux_app(cfg, app)?;
                Ok(0)
            }
        }
        "present3d" => {
            let mut app = Present3dApp::new().map_err(|e| format!("present3d init failed: {e}"))?;
            app.wireframe = wireframe;
            if snap_out.is_some() || svg_out.is_some() {
                run_headless_demo(
                    "present3d",
                    app,
                    width,
                    height,
                    wireframe,
                    snap_out,
                    svg_out,
                    |h| match mode_flag {
                        Some("overview") => {
                            h.send(Present3dMsg::Overview);
                            h.send(Present3dMsg::StepChoreography(1.0));
                        }
                        Some("live3d") => {
                            h.send(Present3dMsg::Next);
                            h.send(Present3dMsg::StepChoreography(1.0));
                            h.send(Present3dMsg::Next);
                            h.send(Present3dMsg::StepChoreography(1.0));
                        }
                        _ => {}
                    },
                )
            } else {
                let mut cmds = vux_runtime::CommandQueue::new();
                match mode_flag {
                    Some("overview") => {
                        app.update(Present3dMsg::Overview, &mut cmds);
                        app.update(Present3dMsg::StepChoreography(1.0), &mut cmds);
                    }
                    Some("live3d") => {
                        app.update(Present3dMsg::Next, &mut cmds);
                        app.update(Present3dMsg::StepChoreography(1.0), &mut cmds);
                        app.update(Present3dMsg::Next, &mut cmds);
                        app.update(Present3dMsg::StepChoreography(1.0), &mut cmds);
                    }
                    _ => {}
                }
                let cfg = WindowConfig {
                    title: String::from("VectorUX — Domain 3: Present3D Sequenced 3D Deck"),
                    width,
                    height,
                    snapshot_and_exit_path: gpu_snap,
                };
                run_vux_app(cfg, app)?;
                Ok(0)
            }
        }
        "export-all" => {
            let out_dir = find_flag(args, "--out-dir").map(PathBuf::from);
            let app_ident = find_flag(args, "--app").unwrap_or("vux_studio_export");
            let graph = if let Some(path) = find_flag(args, "--file") {
                let raw = fs::read_to_string(path)
                    .map_err(|e| format!("failed to read '{path}': {e}"))?;
                VuxScreenGraph::from_canonical_json(&raw)
                    .map_err(|e| format!("invalid .vux SoR '{path}': {e:?}"))?
            } else {
                preset_app_inspector()
            };
            let bundle = export_all_5_targets(&graph, app_ident, width, height, wireframe)?;
            let mut arts_arr = Vec::with_capacity(bundle.artifacts.len());
            if let Some(ref dir) = out_dir {
                fs::create_dir_all(dir).map_err(|e| format!("mkdir failed: {e}"))?;
            }
            for a in &bundle.artifacts {
                if let Some(ref dir) = out_dir {
                    fs::write(dir.join(&a.filename), &a.bytes)
                        .map_err(|e| format!("write '{}' failed: {e}", a.filename))?;
                }
                let mut ao = JsonVal::obj();
                ao.insert("target".into(), JsonVal::str_val(format!("{:?}", a.target)));
                ao.insert("format".into(), JsonVal::str_val(&a.format));
                ao.insert("filename".into(), JsonVal::str_val(&a.filename));
                ao.insert("payload_sha256".into(), JsonVal::str_val(&a.payload_sha256));
                ao.insert("byte_len".into(), JsonVal::Uint(a.byte_len as u64));
                ao.insert("z_buffer_bytes".into(), JsonVal::Uint(a.z_buffer_bytes));
                ao.insert("text_tags".into(), JsonVal::Uint(a.text_tags as u64));
                ao.insert("image_tags".into(), JsonVal::Uint(a.image_tags as u64));
                ao.insert("ux_audit_passed".into(), JsonVal::Bool(a.ux_audit_passed));
                arts_arr.push(JsonVal::from_obj(ao));
            }
            let mut root = JsonVal::obj();
            root.insert("schema_version".into(), JsonVal::str_val(&bundle.schema_version));
            root.insert("screen_id".into(), JsonVal::str_val(&bundle.screen_id));
            root.insert("screen_title".into(), JsonVal::str_val(&bundle.screen_title));
            root.insert("wireframe".into(), JsonVal::Bool(bundle.wireframe));
            root.insert("all_z_buffer_zero".into(), JsonVal::Bool(bundle.all_z_buffer_zero));
            root.insert("bundle_sha256".into(), JsonVal::str_val(&bundle.bundle_sha256));
            root.insert("artifact_count".into(), JsonVal::Uint(bundle.artifacts.len() as u64));
            root.insert("artifacts".into(), JsonVal::Arr(arts_arr));
            let manifest_json = JsonVal::from_obj(root)
                .to_pretty_json()
                .map_err(|e| format!("json serialize failed: {e:?}"))?;
            if let Some(ref dir) = out_dir {
                fs::write(dir.join("export_manifest.json"), &manifest_json)
                    .map_err(|e| format!("write manifest failed: {e}"))?;
            }
            println!("{manifest_json}");
            Ok(0)
        }
        other => Err(format!(
            "unknown demo domain '{other}'; expected one of: web, viz3d, present3d, export-all"
        )),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_headless_demo<A, F>(
    domain: &str,
    app: A,
    width: u32,
    height: u32,
    wireframe: bool,
    snap_out: Option<PathBuf>,
    svg_out: Option<PathBuf>,
    setup: F,
) -> Result<u8, String>
where
    A: VuxApp,
    F: FnOnce(&mut AppTestHarness<A>),
{
    let mut h = AppTestHarness::new(app, width, height);
    setup(&mut h);
    let audit = h.audit_ux();

    if let Some(png_path) = snap_out {
        let frame = if wireframe {
            h.render_wireframe()
        } else {
            h.render_solid()
        };
        if let Some(parent) = png_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
        }
        let png = frame.to_png_bytes()?;
        fs::write(&png_path, png).map_err(|e| format!("write png failed: {e}"))?;
        println!(
            "vux demo {domain} snapshot OK: path={} {}x{} wireframe={} nodes={} glyphs={} render_ms={:.2} ux_audit={} zbuffer_bytes=0",
            png_path.display(),
            width,
            height,
            wireframe,
            frame.nodes_drawn,
            frame.glyphs_drawn,
            frame.render_time_ms,
            audit.passed
        );
    }

    if let Some(svg_path) = svg_out {
        let svg = h.export_tier0_svg(wireframe);
        if svg.contains("<text") || svg.contains("<image") {
            return Err(format!(
                "VectorUX Law violation in {domain} Tier-0 SVG: contains <text> or <image>"
            ));
        }
        if let Some(parent) = svg_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
        }
        fs::write(&svg_path, &svg).map_err(|e| format!("write svg failed: {e}"))?;
        println!(
            "vux demo {domain} svg OK: path={} bytes={} wireframe={} text_tags=0 image_tags=0 zbuffer_bytes=0",
            svg_path.display(),
            svg.len(),
            wireframe
        );
    }

    Ok(0)
}

fn find_flag<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}
