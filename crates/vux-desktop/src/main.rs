//! `vux-desktop` — Pure-Vector Linux Desktop Environment binary for VectorUX OS.
//!
//! Modes:
//!   --fb <path>          Live interactive pure-vector desktop on Linux framebuffer (default: /dev/fb0)
//!   --tty                Class 0 Unicode Braille TTY desktop on stdout / serial console
//!   --headless           Deterministic headless PNG render + SHA-256 verification receipt
//!   --self-test          Run deterministic pure-vector desktop self-test and exit 0
//!   --version            Print VectorUX OS Desktop version and Vector Law invariants

#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use vux_desktop::{
    DesktopEvent, DesktopState, LinuxFbDevice, read_system_telemetry, render_desktop_braille,
    render_desktop_png, render_desktop_rgba8,
};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("vux-desktop 1.0.0 (VectorUX OS / Debian Bookworm)");
        println!("invariants: 0_unsafe=true 0_external_crates=true 0_z_buffer_bytes=true 0_os_fonts=true");
        return ExitCode::SUCCESS;
    }

    if args.iter().any(|a| a == "--self-test") {
        return run_self_test();
    }

    let wireframe = args.iter().any(|a| a == "--wireframe");

    if args.iter().any(|a| a == "--headless") {
        let width = parse_u32_flag(&args, "--width").unwrap_or(1024);
        let height = parse_u32_flag(&args, "--height").unwrap_or(768);
        let out_path = parse_str_flag(&args, "--out").unwrap_or_else(|| "vux_desktop.png".to_string());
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

fn parse_str_flag(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn parse_u32_flag(args: &[String], flag: &str) -> Option<u32> {
    parse_str_flag(args, flag).and_then(|s| s.parse::<u32>().ok())
}

fn run_self_test() -> ExitCode {
    let mut state = DesktopState::new(640, 480);
    let f1 = match render_desktop_rgba8(&state) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("[VECTORUX-OS] self-test render failed: {e:?}");
            return ExitCode::FAILURE;
        }
    };
    state.handle_event(DesktopEvent::ToggleWireframe);
    let f2 = match render_desktop_rgba8(&state) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("[VECTORUX-OS] self-test wireframe render failed: {e:?}");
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

fn run_headless(width: u32, height: u32, wireframe: bool, out_path: &str) -> ExitCode {
    let mut state = DesktopState::new(width, height);
    let tel = read_system_telemetry();
    state.os_pretty_name = tel.os_pretty_name;
    state.mem_used_mb = tel.mem_used_mb;
    state.mem_total_mb = tel.mem_total_mb;
    state.uptime_sec = tel.uptime_sec;
    state.wireframe = wireframe;

    match render_desktop_png(&state) {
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
    let mut state = DesktopState::new(640, 480);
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

fn run_framebuffer(fb_path: &str, wireframe: bool, max_frames: Option<u32>) -> ExitCode {
    let mut fb = match LinuxFbDevice::open(fb_path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[VECTORUX-OS] cannot open framebuffer {fb_path}: {e}");
            eprintln!("[VECTORUX-OS] falling back to Class 0 Braille TTY mode");
            return run_tty(80, 24, wireframe);
        }
    };

    let mut state = DesktopState::new(fb.info.width, fb.info.height);
    state.wireframe = wireframe;

    let mut frames_rendered = 0u32;
    loop {
        let tel = read_system_telemetry();
        state.os_pretty_name = tel.os_pretty_name;
        state.mem_used_mb = tel.mem_used_mb;
        state.mem_total_mb = tel.mem_total_mb;
        state.uptime_sec = tel.uptime_sec;

        match render_desktop_rgba8(&state) {
            Ok(frame) => {
                if let Err(e) = fb.present_rgba8(&frame.rgba8, frame.width, frame.height) {
                    eprintln!("[VECTORUX-OS] fb present error: {e}");
                    return ExitCode::FAILURE;
                }
                if frames_rendered == 0 {
                    println!(
                        "[VECTORUX-OS] vux-desktop live on {} ({}x{}@{}bpp, prims={}, glyphs={}, z_buf=0B, sha256={})",
                        fb_path,
                        fb.info.width,
                        fb.info.height,
                        fb.info.bits_per_pixel,
                        frame.primitives_drawn,
                        frame.glyphs_drawn,
                        frame.sha256_hex()
                    );
                }
            }
            Err(e) => {
                eprintln!("[VECTORUX-OS] render error: {e:?}");
                return ExitCode::FAILURE;
            }
        }

        frames_rendered = frames_rendered.saturating_add(1);
        if let Some(limit) = max_frames
            && frames_rendered >= limit
        {
            return ExitCode::SUCCESS;
        }
        state.handle_event(DesktopEvent::Tick { dt_sec: 1.0 });
        thread::sleep(Duration::from_secs(1));
    }
}
