//! `vux-desktop` — VectorUX OS 2.0 Interactive Pure-Vector Linux Desktop binary.
//!
//! Modes:
//!   --fb <path>      Live interactive 60 FPS pure-vector desktop on Linux /dev/fb0 (default)
//!   --tty            Class 0 Unicode Braille TTY desktop on stdout / serial console
//!   --headless       Deterministic headless PNG render + SHA-256 verification receipt
//!   --self-test      Run deterministic pure-vector desktop & app self-test and exit 0
//!   --version        Print VectorUX OS 2.0 version and Vector Law invariants

#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use vux_desktop::apps::default_home_dir;
use vux_desktop::{
    DesktopState, InputMsg, LinuxFbDevice, Rgba8, ThemePalette, VectorCanvas, render_desktop,
    render_desktop_braille, render_desktop_png, render_desktop_rgba8, silence_fb_console,
    spawn_linux_input_hub,
};
use vux_math::Viewport;
use vux_render::{
    DisplayBackend, RgbRasterBackend, RuntimeTarget, VuxScreenGraph, encode_rgba8_png,
    migrate_sor_v1_to_v2, project_screen,
};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("vux-desktop 2.0.0 (VectorUX OS / Debian Bookworm)");
        println!("invariants: 0_unsafe=true 0_external_crates=true 0_z_buffer_bytes=true 0_os_fonts=true");
        return ExitCode::SUCCESS;
    }

    if args.iter().any(|a| a == "--self-test") {
        return run_self_test();
    }

    let wireframe = args.iter().any(|a| a == "--wireframe") || kernel_cmdline_has("vux.wireframe=1");

    if args.iter().any(|a| a == "--headless") {
        let width = parse_u32_flag(&args, "--width").unwrap_or(1280);
        let height = parse_u32_flag(&args, "--height").unwrap_or(800);
        let out_path = parse_str_flag(&args, "--out").unwrap_or_else(|| "vux_desktop.png".to_string());
        if let Some(screen_path) = parse_str_flag(&args, "--screen") {
            return run_headless_screen(&screen_path, width, height, &out_path);
        }
        return run_headless(width, height, wireframe, &out_path);
    }

    if args.iter().any(|a| a == "--tty") {
        let cols = parse_u32_flag(&args, "--cols").unwrap_or(80);
        let rows = parse_u32_flag(&args, "--rows").unwrap_or(24);
        return run_tty(cols, rows, wireframe);
    }

    let fb_path = parse_str_flag(&args, "--fb").unwrap_or_else(|| "/dev/fb0".to_string());
    let max_frames = parse_u32_flag(&args, "--frames");
    run_framebuffer(&fb_path, wireframe, max_frames)
}

fn kernel_cmdline_has(token: &str) -> bool {
    fs::read_to_string("/proc/cmdline")
        .map(|s| s.split_whitespace().any(|w| w == token))
        .unwrap_or(false)
}

fn parse_str_flag(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn parse_u32_flag(args: &[String], flag: &str) -> Option<u32> {
    parse_str_flag(args, flag).and_then(|s| s.parse::<u32>().ok())
}

fn run_self_test() -> ExitCode {
    let mut state = DesktopState::new(1024, 768);
    let f1 = match render_desktop_rgba8(&mut state) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("[VECTORUX-OS] self-test render failed: {e:?}");
            return ExitCode::FAILURE;
        }
    };
    state.wireframe = true;
    let f2 = match render_desktop_rgba8(&mut state) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("[VECTORUX-OS] self-test wireframe failed: {e:?}");
            return ExitCode::FAILURE;
        }
    };
    if f1.z_buffer_bytes != 0 || f2.z_buffer_bytes != 0 || f1.sha256 == f2.sha256 {
        eprintln!("[VECTORUX-OS] self-test invariant violation");
        return ExitCode::FAILURE;
    }
    println!(
        "[VECTORUX-OS] self-test PASS: solid={} wireframe={} prims={} glyphs={} z_buf=0B",
        f1.sha256_hex(),
        f2.sha256_hex(),
        f1.primitives_drawn,
        f1.glyphs_drawn
    );
    ExitCode::SUCCESS
}

fn run_headless_screen(screen_path: &str, width: u32, height: u32, out_path: &str) -> ExitCode {
    let raw = match fs::read_to_string(screen_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[VECTORUX-OS] failed to read screen '{screen_path}': {e}");
            return ExitCode::FAILURE;
        }
    };
    let raw = raw.trim_start_matches('\u{FEFF}');
    let graph = if raw.trim_start().starts_with('{') {
        match VuxScreenGraph::from_canonical_json(raw) {
            Ok(g) => g,
            Err(_) => match migrate_sor_v1_to_v2(raw) {
                Ok(g) => g,
                Err(e) => {
                    eprintln!("[VECTORUX-OS] invalid .vux SoR '{screen_path}': {e:?}");
                    return ExitCode::FAILURE;
                }
            },
        }
    } else {
        let bundle = vux_dsl::compile_dsl(raw);
        let errors: Vec<_> = bundle
            .diagnostics
            .iter()
            .filter(|d| d.severity == vux_dsl::DslSeverity::Error)
            .collect();
        if !errors.is_empty() {
            for err in &errors {
                eprintln!("[VECTORUX-OS] DSL error: {}", err.message);
            }
            return ExitCode::FAILURE;
        }
        let Some(first_screen) = bundle.screens.values().next() else {
            eprintln!("[VECTORUX-OS] no compiled screen in '{screen_path}'");
            return ExitCode::FAILURE;
        };
        first_screen.graph.clone()
    };

    let proj = match project_screen(&graph, RuntimeTarget::AppUi, 0.0, 0) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("[VECTORUX-OS] screen projection failed: {e:?}");
            return ExitCode::FAILURE;
        }
    };
    let mut inp = proj.as_render_input();
    inp.viewport = Viewport::new(width.clamp(64, 4096), height.clamp(64, 4096), 1.0, 32);
    let out = match RgbRasterBackend::png().render(&inp) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("[VECTORUX-OS] screen render failed: {e:?}");
            return ExitCode::FAILURE;
        }
    };
    if out.z_buffer_bytes != 0 {
        eprintln!("[VECTORUX-OS] DIR-01 violation: z_buffer_bytes={}", out.z_buffer_bytes);
        return ExitCode::FAILURE;
    }
    if let Err(e) = fs::write(out_path, &out.bytes) {
        eprintln!("[VECTORUX-OS] failed to write '{out_path}': {e}");
        return ExitCode::FAILURE;
    }
    println!(
        "[VECTORUX-OS] headless screen OK: screen={} path={} {}x{} png_bytes={} sha256={} prims={} glyphs={} z_buf={}B",
        screen_path,
        out_path,
        out.viewport_w,
        out.viewport_h,
        out.bytes.len(),
        out.sha256_hex(),
        out.primitives_drawn,
        out.glyphs_drawn,
        out.z_buffer_bytes
    );
    ExitCode::SUCCESS
}

fn run_headless(width: u32, height: u32, wireframe: bool, out_path: &str) -> ExitCode {
    let mut state = DesktopState::new(width, height);
    state.wireframe = wireframe;
    match render_desktop_png(&mut state) {
        Ok((png, frame)) => {
            if let Err(e) = fs::write(out_path, &png) {
                eprintln!("[VECTORUX-OS] failed to write {out_path}: {e}");
                return ExitCode::FAILURE;
            }
            println!(
                "[VECTORUX-OS] headless render OK: path={} {}x{} png_bytes={} sha256={} prims={} glyphs={} z_buf={}B",
                out_path,
                frame.width,
                frame.height,
                png.len(),
                frame.sha256_hex(),
                frame.primitives_drawn,
                frame.glyphs_drawn,
                frame.z_buffer_bytes
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("[VECTORUX-OS] headless render error: {e:?}");
            ExitCode::FAILURE
        }
    }
}

fn run_tty(cols: u32, rows: u32, wireframe: bool) -> ExitCode {
    let mut state = DesktopState::new(1024, 768);
    state.wireframe = wireframe;
    match render_desktop_braille(&state, cols, rows) {
        Ok(braille) => {
            println!("{braille}");
            println!("[VECTORUX-OS] braille-tty render OK ({cols}x{rows}, 0 B Z-buffer)");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("[VECTORUX-OS] braille-tty render error: {e:?}");
            ExitCode::FAILURE
        }
    }
}

/// Interactive 60 FPS Linux `/dev/fb0` desktop compositor loop with <0.3 ms cursor fast-path.
fn run_framebuffer(fb_path: &str, wireframe: bool, max_frames: Option<u32>) -> ExitCode {
    silence_fb_console();

    let mut fb = match LinuxFbDevice::open(fb_path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[VECTORUX-OS] cannot open framebuffer {fb_path}: {e}");
            return run_tty(80, 24, wireframe);
        }
    };

    let w = fb.info.width;
    let h = fb.info.height;
    let mut state = DesktopState::new(w, h);
    state.wireframe = wireframe;
    state.telemetry.refresh_disk();

    let mut canvas = VectorCanvas::new(w, h);
    let mut front_bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut last_cursor = (state.cursor_x, state.cursor_y);

    let input_rx = spawn_linux_input_hub();
    let mut last_telemetry = Instant::now();
    let mut last_tick = Instant::now();
    let mut frames_rendered = 0u32;

    loop {
        // 1. Drain & coalesce all pending Linux evdev mouse/tablet/keyboard events
        let mut cursor_moved = false;
        let mut coalesced_rel_dx = 0i32;
        let mut coalesced_rel_dy = 0i32;
        let mut coalesced_abs: Option<(f32, f32)> = None;

        // Wait up to 16ms for the first event so idle CPU usage stays <1% while maintaining 60Hz response
        let first_msg = if state.dirty_full {
            input_rx.try_recv().ok()
        } else {
            input_rx.recv_timeout(Duration::from_millis(16)).ok()
        };

        let mut pending: Vec<InputMsg> = Vec::with_capacity(32);
        if let Some(m) = first_msg {
            pending.push(m);
            while let Ok(m2) = input_rx.try_recv() {
                pending.push(m2);
                if pending.len() >= 128 {
                    break;
                }
            }
        }

        for msg in pending {
            match msg {
                InputMsg::MouseMoveRel { dx, dy } => {
                    coalesced_rel_dx = coalesced_rel_dx.saturating_add(dx);
                    coalesced_rel_dy = coalesced_rel_dy.saturating_add(dy);
                    cursor_moved = true;
                }
                InputMsg::MouseMoveAbs { norm_x, norm_y } => {
                    coalesced_abs = Some((norm_x, norm_y));
                    cursor_moved = true;
                }
                other => {
                    // Flush any accumulated cursor movement before button/key event so clicks land accurately!
                    if coalesced_rel_dx != 0 || coalesced_rel_dy != 0 {
                        if state.handle_input(InputMsg::MouseMoveRel {
                            dx: coalesced_rel_dx,
                            dy: coalesced_rel_dy,
                        }) {
                            state.dirty_full = true;
                        }
                        coalesced_rel_dx = 0;
                        coalesced_rel_dy = 0;
                    }
                    if let Some((nx, ny)) = coalesced_abs.take()
                        && state.handle_input(InputMsg::MouseMoveAbs {
                            norm_x: nx,
                            norm_y: ny,
                        })
                    {
                        state.dirty_full = true;
                    }
                    if state.handle_input(other) {
                        state.dirty_full = true;
                    }
                }
            }
        }

        if (coalesced_rel_dx != 0 || coalesced_rel_dy != 0)
            && state.handle_input(InputMsg::MouseMoveRel {
                dx: coalesced_rel_dx,
                dy: coalesced_rel_dy,
            })
        {
            state.dirty_full = true;
        }
        if let Some((nx, ny)) = coalesced_abs.take()
            && state.handle_input(InputMsg::MouseMoveAbs {
                norm_x: nx,
                norm_y: ny,
            })
        {
            state.dirty_full = true;
        }

        // 2. Non-blocking async browser poll + gentle 2-second telemetry refresh (zero jitter!)
        if state.poll_background_tasks() {
            state.dirty_full = true;
        }
        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32();
        if dt >= 0.25 {
            state.tick(dt);
            last_tick = now;
        }
        if now.duration_since(last_telemetry) >= Duration::from_secs(2) {
            let old_clock = state.telemetry.clock_hm.clone();
            state.telemetry.refresh();
            last_telemetry = now;
            let has_live_mon = state.windows.iter().any(|win| {
                !win.minimized
                    && win.workspace == state.active_workspace
                    && matches!(
                        win.kind,
                        vux_desktop::AppKind::SysMon | vux_desktop::AppKind::Settings
                    )
            });
            if has_live_mon || state.telemetry.clock_hm != old_clock || state.calendar_open {
                state.dirty_full = true;
            }
        }

        // 3. Render & present using ZERO-TEAR diff-scanline blitting!
        let pal = ThemePalette::for_theme(state.theme, state.wireframe);
        if state.dirty_full {
            render_desktop(&mut state, &mut canvas);
            front_bgra.copy_from_slice(&canvas.bgra);
            VectorCanvas::draw_cursor_overlay(
                &mut front_bgra,
                w,
                h,
                state.cursor_x,
                state.cursor_y,
                Rgba8::new(255, 255, 255, 255),
                pal.accent,
            );
            if let Err(e) = fb.present_bgra_diff(&front_bgra, w, h) {
                eprintln!("[VECTORUX-OS] fb present error: {e}");
                return ExitCode::FAILURE;
            }
            if frames_rendered == 0 {
                eprintln!(
                    "[VECTORUX-OS] vux-desktop 2.1 live on {} ({}x{}@{}bpp, prims={}, glyphs={}, z_buf=0B, fbcon=unbound)",
                    fb_path,
                    fb.info.width,
                    fb.info.height,
                    fb.info.bits_per_pixel,
                    canvas.primitives_drawn,
                    canvas.glyphs_drawn
                );
            }
            if state.request_screenshot {
                state.request_screenshot = false;
                let rgba = bgra_to_rgba(&front_bgra);
                if let Ok(png) = encode_rgba8_png(&rgba, w, h) {
                    let shot_path = default_home_dir().join("Documents/vectorux_screenshot.png");
                    if let Some(parent) = shot_path.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    if fs::write(&shot_path, png).is_ok() {
                        state.push_toast(format!("Screenshot saved: {}", shot_path.display()));
                    }
                }
            }
            last_cursor = (state.cursor_x, state.cursor_y);
            state.dirty_full = false;
            frames_rendered = frames_rendered.saturating_add(1);
        } else if cursor_moved
            && ((state.cursor_x - last_cursor.0).abs() > 0.25
                || (state.cursor_y - last_cursor.1).abs() > 0.25)
        {
            // Ultra-fast <0.3 ms cursor-only diff-band update!
            let row_bytes = (w as usize) * 4;
            let old_y0 = (last_cursor.1.floor() as i32 - 3).clamp(0, h as i32) as u32;
            let old_y1 = (last_cursor.1.ceil() as i32 + 22).clamp(0, h as i32) as u32;
            let r0 = (old_y0 as usize) * row_bytes;
            let r1 = (old_y1 as usize) * row_bytes;
            if r1 <= front_bgra.len() {
                front_bgra[r0..r1].copy_from_slice(&canvas.bgra[r0..r1]);
            }
            VectorCanvas::draw_cursor_overlay(
                &mut front_bgra,
                w,
                h,
                state.cursor_x,
                state.cursor_y,
                Rgba8::new(255, 255, 255, 255),
                pal.accent,
            );
            let _ = fb.present_bgra_diff(&front_bgra, w, h);
            last_cursor = (state.cursor_x, state.cursor_y);
        }

        if state.should_quit {
            return ExitCode::SUCCESS;
        }
        if let Some(limit) = max_frames
            && frames_rendered >= limit
        {
            return ExitCode::SUCCESS;
        }
    }
}

fn bgra_to_rgba(bgra: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; bgra.len()];
    let n = bgra.len() / 4;
    for i in 0..n {
        let p = i * 4;
        out[p] = bgra[p + 2];
        out[p + 1] = bgra[p + 1];
        out[p + 2] = bgra[p];
        out[p + 3] = 255;
    }
    out
}
