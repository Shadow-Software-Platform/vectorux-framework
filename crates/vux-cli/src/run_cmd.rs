//! `vux run <app.vuxdsl>` — Direct Pure-Vector Desktop & Headless Application Runner (`VUX-SPEC-10`).

use std::fs;
use std::path::{Path, PathBuf};

use vux_runtime::{
    DslApp, DslHotReloadSession, DslNativeHandler, RenderMode, TaffyLayoutEngine,
    VelloVectorRenderer, WindowConfig, lower_ui_tree_to_tier0, run_native_window,
};

pub fn run_app_cli(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        println!(
            "usage: vux run <app.vuxdsl> [--width <W>] [--height <H>] [--title <T>] \
             [--snapshot <out.png>] [--gpu-snapshot <out.png>] [--svg <out.svg>] [--wireframe] [--watch]"
        );
        return Ok(0);
    }

    let source_path = Path::new(&args[0]);
    let src = fs::read_to_string(source_path)
        .map_err(|e| format!("failed reading '{}': {e}", source_path.display()))?;
    let width: u32 = find_flag(args, "--width")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024)
        .clamp(120, 4096);
    let height: u32 = find_flag(args, "--height")
        .and_then(|v| v.parse().ok())
        .unwrap_or(680)
        .clamp(120, 4096);
    let wireframe = args.iter().any(|a| a == "--wireframe");
    let watch = args.iter().any(|a| a == "--watch");
    let title = find_flag(args, "--title")
        .map(String::from)
        .unwrap_or_else(|| {
            format!(
                "VectorUX — {}",
                source_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("App")
            )
        });

    let dsl_app = DslApp::from_source(&src);
    let snap_out = find_flag(args, "--snapshot").map(PathBuf::from);
    let svg_out = find_flag(args, "--svg").map(PathBuf::from);
    let gpu_snap = find_flag(args, "--gpu-snapshot").map(PathBuf::from);

    if snap_out.is_some() || svg_out.is_some() {
        let tree = dsl_app.build_tree();
        let mut layout_engine = TaffyLayoutEngine::new();
        let layout = layout_engine.compute(&tree, width as f32, height as f32);
        let audit = layout.audit_ux_equations(&tree);

        if let Some(png_path) = snap_out {
            let mut renderer = VelloVectorRenderer::new();
            let mode = if wireframe {
                RenderMode::Wireframe
            } else {
                RenderMode::Solid
            };
            let frame =
                renderer.render_with_mode(&tree, &layout, width as u16, height as u16, mode);
            if let Some(parent) = png_path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
            }
            let png = frame.to_png_bytes()?;
            fs::write(&png_path, png).map_err(|e| format!("write png failed: {e}"))?;
            println!(
                "vux run snapshot OK: path={} mode={:?} nodes={} glyphs={} render_ms={:.2} ux_audit={}",
                png_path.display(),
                mode,
                frame.nodes_drawn,
                frame.glyphs_drawn,
                frame.render_time_ms,
                audit.passed
            );
        }

        if let Some(svg_path) = svg_out {
            let tier0 = lower_ui_tree_to_tier0(&tree, &layout);
            let svg = tier0.to_pure_vector_svg(wireframe);
            if let Some(parent) = svg_path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
            }
            fs::write(&svg_path, &svg).map_err(|e| format!("write svg failed: {e}"))?;
            println!(
                "vux run svg OK: path={} primitives={} bytes={} wireframe={}",
                svg_path.display(),
                tier0.primitives.len(),
                svg.len(),
                wireframe
            );
        }
        return Ok(0);
    }

    let cfg = WindowConfig {
        title,
        width,
        height,
        snapshot_and_exit_path: gpu_snap,
    };
    if watch {
        let session = DslHotReloadSession::from_file(source_path)?;
        run_native_window(cfg, session)?;
    } else {
        let handler = DslNativeHandler::new(dsl_app);
        run_native_window(cfg, handler)?;
    }
    Ok(0)
}

fn find_flag<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}
