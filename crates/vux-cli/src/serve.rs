#![forbid(unsafe_code)]
//! Zero-Dependency Live HTML-to-3D VectorUX Dev Server (`vux serve`, `ADR-11`).
//!
//! Serves the zero-HTML/CSS WebGL2 + zero-import WASM32 VectorUX Studio (`studio/index.html` +
//! `studio/vux_wasm_shim.wasm`) and hot-compiles arbitrary local `.html` files or directories
//! via `vux-html::compile_html_to_scene` with:
//! - Strictly zero third-party runtime crates (`std::net::TcpListener` + workspace crates only).
//! - `#![forbid(unsafe_code)]`.
//! - Loopback-only default bind (`127.0.0.1`), CWE-22/CWE-59 canonical path confinement,
//!   512 KiB max request cap, and 2 s read/write socket timeouts.
//! - Monotonic SHA-256 revision tracking on `GET /api/live` for live file-save hot-reload.

use std::fs;
use std::io::{Read, Write};
#[cfg(test)]
use std::net::SocketAddr;
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vux_html::compile_html_to_scene;
use vux_math::Viewport;

use crate::codec_io::{JsonVal, sha256_hex};

/// Maximum accepted HTTP request size (512 KiB) to prevent memory exhaustion.
const MAX_HTTP_REQUEST_BYTES: usize = 512 * 1024;
/// Maximum served `.html` file size (256 KiB, matching WASM32 `.bss` staging buffer).
const MAX_LIVE_HTML_BYTES: usize = 256 * 1024;
/// Maximum served static `/vux/*` portal asset size (8 MiB, covers JS bundles & VUXF font banks).
const MAX_VUX_ASSET_BYTES: usize = 8 * 1024 * 1024;

/// Built-in daylight Web UI showcase HTML target (`showcase.html`).
pub const BUILTIN_WEB_SHOWCASE_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>VectorUX Live Web UI</title>
  <style>
    body { background-color: #f8fafc; color: #0f172a; font-size: 16px; padding: 14px; }
    header { background-color: #ffffff; border-color: #cbd5e1; border-width: 1px; border-radius: 10px; padding: 12px; margin: 6px; --vux-depth: 10px; }
    main { display: flex; gap: 22px; padding: 10px; background-color: #f8fafc; }
    section { background-color: #ffffff; border-color: #e2e8f0; border-width: 1px; border-radius: 8px; padding: 14px; width: 310px; --vux-depth: 8px; }
    form { background-color: #ffffff; padding: 4px; }
    input { background-color: #f8fafc; color: #334155; border-color: #cbd5e1; }
    table { background-color: #ffffff; border-color: #e2e8f0; }
    th { background-color: #f1f5f9; color: #475569; border-color: #e2e8f0; }
    td { background-color: #ffffff; color: #334155; border-color: #e2e8f0; }
    details { background-color: #eff6ff; color: #1e3a8a; border-color: #93c5fd; padding: 6px; }
    summary { color: #2563eb; }
    button { background-color: #2563eb; color: #ffffff; border-radius: 6px; padding: 6px; }
  </style>
</head>
<body>
  <header>
    <h1>VectorUX Equation Architecture</h1>
    <p>Live HTML5 + CSS-3D + SVG + MathML Served by vux serve — Zero DOM UI</p>
  </header>
  <main>
    <section>
      <h2>Interactive Vector Form</h2>
      <form>
        <input type="text" value="Stiefel V3(R32)">
        <input type="range" min="0" max="100" value="68">
        <input type="checkbox" checked>
        <progress value="78" max="100"></progress>
        <button type="submit">Inspect Cell</button>
      </form>
      <table>
        <thead><tr><th>Class</th><th>Backend</th><th>Z-Buf</th></tr></thead>
        <tbody>
          <tr><td>0</td><td>Braille TTY</td><td>0 B</td></tr>
          <tr><td>1A</td><td>Mono 1-bit</td><td>0 B</td></tr>
          <tr><td>3</td><td>WebGL2 SDF</td><td>0 B</td></tr>
        </tbody>
      </table>
    </section>
    <section>
      <h2>SVG 2.0 &amp; MathML Core</h2>
      <svg width="240" height="108" viewBox="0 0 240 108">
        <rect x="6" y="6" width="228" height="96" rx="10" fill="#0284c7" stroke="#bae6fd" stroke-width="2"/>
        <circle cx="68" cy="54" r="28" fill="#f59e0b" stroke="#fef3c7" stroke-width="2"/>
        <path d="M 114 82 Q 156 16 212 74" fill="none" stroke="#ffffff" stroke-width="3"/>
      </svg>
      <math>
        <mrow><mi>J</mi><mo>=</mo><mi>D</mi><mo>+</mo><mi>λ</mi><mi>R</mi></mrow>
      </math>
      <details open>
        <summary>BSP Invariant</summary>
        <p>Strict Painter Order: 0 Occlusion Inversions</p>
      </details>
    </section>
  </main>
</body>
</html>"##;

/// Built-in translucent dialog + occlusion lab HTML target (`glass_modal.html`).
pub const BUILTIN_GLASS_MODAL_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>VectorUX Glass Modal</title>
  <style>
    body { background-color: #f8fafc; color: #0f172a; font-size: 16px; padding: 14px; }
    main { display: flex; gap: 16px; padding: 12px; }
    section { background-color: #ffffff; border-color: #cbd5e1; border-width: 2px; padding: 14px; width: 200px; --vux-depth: 8px; }
    dialog { background-color: #ffffff; border-color: #2563eb; border-width: 2px; padding: 16px; --vux-depth: 24px; }
    button { background-color: #2563eb; color: #ffffff; padding: 6px; }
  </style>
</head>
<body>
  <main>
    <section><h2>Back Card A</h2><p>Layer 1 Opaque</p></section>
    <section><h2>Occluded B</h2><p>Hidden by Dialog</p></section>
    <section><h2>Back Card C</h2><p>Layer 1 Opaque</p></section>
  </main>
  <dialog open>
    <h2>Dialog Top-Layer</h2>
    <p>Obscures Card B in Occluded Wire</p>
    <button type="submit">Confirm</button>
  </dialog>
</body>
</html>"##;

/// Built-in KPI telemetry HTML target (`telemetry.html`).
pub const BUILTIN_TELEMETRY_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>VectorUX Telemetry</title>
  <style>
    body { background-color: #f8fafc; color: #0f172a; font-size: 16px; padding: 14px; }
    header { background-color: #ffffff; border-color: #e2e8f0; border-width: 1px; padding: 10px; }
    main { display: flex; gap: 16px; padding: 10px; }
    section { background-color: #ffffff; border-color: #cbd5e1; border-width: 1px; padding: 12px; width: 210px; }
  </style>
</head>
<body>
  <header><h1>VUX Telemetry Matrix</h1></header>
  <main>
    <section><h2>ARMv6-M ELF</h2><p>25,891 B</p></section>
    <section><h2>WASM Imports</h2><p>0 Host</p></section>
    <section><h2>Z-Buffer</h2><p>0 Bytes</p></section>
  </main>
</body>
</html>"##;

/// Target source served by `vux serve`.
#[derive(Debug, Clone)]
pub enum ServeTarget {
    Builtin,
    SingleFile(PathBuf),
    Directory(PathBuf),
}

/// Configuration for programmatic background server tests (`vux serve`).
#[cfg(test)]
#[derive(Debug, Clone)]
pub struct ServeConfig {
    pub host: String,
    pub port: u16,
    pub target: ServeTarget,
    pub studio_dir: PathBuf,
}

#[derive(Debug, Default)]
struct LiveWatchState {
    last_sha256: String,
    rev: u32,
}

struct ServerContext {
    bind_host: String,
    target: ServeTarget,
    studio_dir: PathBuf,
    watch: Mutex<LiveWatchState>,
}

/// Background server handle used by integration tests.
#[cfg(test)]
pub struct ServeHandle {
    pub addr: SocketAddr,
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}

#[cfg(test)]
impl ServeHandle {
    /// Signals shutdown and joins the background listener thread.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(150));
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[cfg(test)]
impl Drop for ServeHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(100));
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// Resolves a user-requested filename strictly within `root_dir`, blocking CWE-22 path
/// traversal (`..`, slashes, null bytes, drive prefixes) and CWE-59 symlink/junction escapes.
pub fn resolve_confined_html_file(root_dir: &Path, requested: &str) -> Result<PathBuf, &'static str> {
    if requested.is_empty()
        || requested.contains('\0')
        || requested.contains('/')
        || requested.contains('\\')
        || requested.contains("..")
    {
        return Err("path traversal or invalid filename rejected");
    }
    let rel = Path::new(requested);
    let mut comps = rel.components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => {}
        _ => return Err("filename must be a single normal path segment"),
    }
    let lower = requested.to_ascii_lowercase();
    if !lower.ends_with(".html") && !lower.ends_with(".htm") {
        return Err("only .html/.htm files may be served");
    }
    let canon_root = fs::canonicalize(root_dir).map_err(|_| "invalid serve root")?;
    let candidate = canon_root.join(rel);
    let canon_file = fs::canonicalize(&candidate).map_err(|_| "target html file not found")?;
    if !canon_file.starts_with(&canon_root) {
        return Err("symlink/junction escape outside serve root rejected");
    }
    if !canon_file.is_file() {
        return Err("target path is not a regular file");
    }
    Ok(canon_file)
}

/// Validates a requested `/vux/<filename>` segment (CWE-22): strictly a single normal
/// path segment with `.js` or `.vuxf` extension, rejecting traversal, slashes, NUL, and drive prefixes.
fn validate_vux_asset_name(requested: &str) -> Result<(String, &'static str), &'static str> {
    if requested.is_empty()
        || requested.contains('\0')
        || requested.contains('/')
        || requested.contains('\\')
        || requested.contains("..")
        || requested.contains(':')
    {
        return Err("path traversal or invalid vux asset filename rejected");
    }
    let decoded = percent_decode_simple(requested);
    if decoded.is_empty()
        || decoded.contains('\0')
        || decoded.contains('/')
        || decoded.contains('\\')
        || decoded.contains("..")
        || decoded.contains(':')
        || decoded.contains('%')
    {
        return Err("path traversal or invalid vux asset filename rejected");
    }
    let rel = Path::new(&decoded);
    let mut comps = rel.components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => {}
        _ => return Err("vux asset filename must be a single normal path segment"),
    }
    let lower = decoded.to_ascii_lowercase();
    let mime = if lower.ends_with(".js") {
        "application/javascript; charset=utf-8"
    } else if lower.ends_with(".vuxf") {
        "application/octet-stream"
    } else {
        return Err("only .js and .vuxf assets may be served from /vux/");
    };
    Ok((decoded, mime))
}

/// Resolves `docs/portal/vux/` relative to `studio_dir.parent()` using canonical paths.
pub fn resolve_vux_portal_dir(studio_dir: &Path) -> Option<PathBuf> {
    let canon_studio = fs::canonicalize(studio_dir).ok()?;
    let parent = canon_studio.parent()?;
    let candidate = parent.join("docs").join("portal").join("vux");
    fs::canonicalize(&candidate).ok().filter(|p| p.is_dir())
}

/// Resolves a `/vux/<filename>` asset strictly confined inside `vux_dir` (CWE-22 + CWE-59).
pub fn resolve_confined_vux_asset(
    vux_dir: &Path,
    requested: &str,
) -> Result<(PathBuf, &'static str), (u16, &'static str, &'static str)> {
    let (decoded, mime) =
        validate_vux_asset_name(requested).map_err(|msg| (403, "Forbidden", msg))?;
    let canon_root = fs::canonicalize(vux_dir)
        .map_err(|_| (404, "Not Found", "vux portal asset directory not found"))?;
    let candidate = canon_root.join(&decoded);
    let meta = fs::symlink_metadata(&candidate)
        .map_err(|_| (404, "Not Found", "vux asset not found"))?;
    if meta.file_type().is_symlink() {
        return Err((403, "Forbidden", "symlink rejected inside vux root"));
    }
    let canon_file = fs::canonicalize(&candidate)
        .map_err(|_| (403, "Forbidden", "vux asset canonicalization rejected"))?;
    if !canon_file.starts_with(&canon_root) {
        return Err((
            403,
            "Forbidden",
            "symlink/junction escape outside vux root rejected",
        ));
    }
    if !canon_file.is_file() {
        return Err((403, "Forbidden", "vux asset target is not a regular file"));
    }
    if meta.len() > MAX_VUX_ASSET_BYTES as u64 {
        return Err((413, "Payload Too Large", "vux asset exceeds 8 MiB cap"));
    }
    Ok((canon_file, mime))
}

/// Resolves the `studio/` directory containing `index.html` and `vux_wasm_shim.wasm`.
pub fn resolve_studio_dir(explicit: Option<&str>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        let pb = PathBuf::from(p);
        if pb.join("index.html").is_file() {
            return Ok(pb);
        }
        return Err(format!("studio directory '{}' missing index.html", pb.display()));
    }
    let candidates = [
        PathBuf::from("studio"),
        PathBuf::from("../studio"),
        PathBuf::from("../../studio"),
    ];
    for c in candidates {
        if c.join("index.html").is_file() {
            return Ok(c);
        }
    }
    Err("could not locate studio/index.html; pass --studio-dir <dir>".into())
}

/// Starts the live server in a background thread (returning its bound `SocketAddr`).
#[cfg(test)]
pub fn start_server_background(cfg: ServeConfig) -> Result<ServeHandle, String> {
    let bind_addr = format!("{}:{}", cfg.host, cfg.port);
    let listener = TcpListener::bind(&bind_addr)
        .map_err(|e| format!("failed to bind '{}': {}", bind_addr, e))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("set_nonblocking failed: {}", e))?;

    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let ctx = Arc::new(ServerContext {
        bind_host: cfg.host,
        target: cfg.target,
        studio_dir: cfg.studio_dir,
        watch: Mutex::new(LiveWatchState::default()),
    });

    let join = thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _peer)) => {
                    let ctx_c = Arc::clone(&ctx);
                    let _ = thread::spawn(move || {
                        handle_connection(stream, &ctx_c);
                    });
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(12));
                }
                Err(_) => {
                    thread::sleep(Duration::from_millis(25));
                }
            }
        }
    });

    Ok(ServeHandle {
        addr,
        stop,
        join: Some(join),
    })
}

/// Blocking foreground entry point for `vux serve`.
pub fn run_serve_cli(args: &[String]) -> Result<u8, String> {
    let mut host = String::from("127.0.0.1");
    let mut port: u16 = 8080;
    let mut studio_opt: Option<String> = None;
    let mut target_arg: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--host" if i + 1 < args.len() => {
                host = args[i + 1].clone();
                i += 2;
            }
            "--port" | "-p" if i + 1 < args.len() => {
                port = args[i + 1]
                    .parse::<u16>()
                    .map_err(|_| format!("invalid port '{}'", args[i + 1]))?;
                i += 2;
            }
            "--studio-dir" if i + 1 < args.len() => {
                studio_opt = Some(args[i + 1].clone());
                i += 2;
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "unknown serve flag '{}'; usage: vux serve [target.html|dir|showcase] [--port 8080] [--host 127.0.0.1] [--studio-dir studio]",
                    other
                ));
            }
            pos => {
                if target_arg.is_none() {
                    target_arg = Some(pos.to_string());
                }
                i += 1;
            }
        }
    }

    let studio_dir = resolve_studio_dir(studio_opt.as_deref())?;
    let target = match target_arg.as_deref() {
        None | Some("showcase") => ServeTarget::Builtin,
        Some(path_s) => {
            let p = PathBuf::from(path_s);
            if p.is_file() {
                ServeTarget::SingleFile(fs::canonicalize(&p).map_err(|e| e.to_string())?)
            } else if p.is_dir() {
                ServeTarget::Directory(fs::canonicalize(&p).map_err(|e| e.to_string())?)
            } else {
                return Err(format!("serve target '{}' not found", p.display()));
            }
        }
    };

    let bind_addr = format!("{}:{}", host, port);
    let listener = TcpListener::bind(&bind_addr)
        .map_err(|e| format!("failed to bind '{}': {}", bind_addr, e))?;
    let actual = listener.local_addr().map_err(|e| e.to_string())?;
    let ctx = Arc::new(ServerContext {
        bind_host: host.clone(),
        target: target.clone(),
        studio_dir: studio_dir.clone(),
        watch: Mutex::new(LiveWatchState::default()),
    });

    println!(
        "VectorUX Live HTML -> 3D Studio listening on http://{}/",
        actual
    );
    println!("  studio_dir : {}", studio_dir.display());
    println!("  target     : {:?}", target);
    println!("  endpoints  : GET / | GET /ide/ | GET /vux/<asset> | GET /api/live | GET /api/pages | POST /api/compile | GET /api/health");

    let active_conns = Arc::new(AtomicUsize::new(0));
    const MAX_CONCURRENT_CONNS: usize = 32;

    for mut stream in listener.incoming().flatten() {
        let cur = active_conns.fetch_add(1, Ordering::AcqRel);
        if cur >= MAX_CONCURRENT_CONNS {
            active_conns.fetch_sub(1, Ordering::AcqRel);
            let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
            write_json_error(&mut stream, 503, "Service Unavailable", "too many concurrent connections");
            continue;
        }
        let guard = ConnGuard {
            active: Arc::clone(&active_conns),
        };
        let ctx_c = Arc::clone(&ctx);
        if thread::Builder::new()
            .name("vux-serve-worker".into())
            .spawn(move || {
                let _guard = guard;
                handle_connection(stream, &ctx_c);
            })
            .is_err()
        {
            // `guard` drops immediately on spawn error, decrementing `active_conns`.
        }
    }
    Ok(0)
}

/// RAII connection slot guard ensuring `active_conns` is decremented even if a worker panics.
struct ConnGuard {
    active: Arc<AtomicUsize>,
}

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::AcqRel);
    }
}

fn handle_connection(mut stream: TcpStream, ctx: &ServerContext) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let (method, target_uri, body, origin, host_hdr) = match read_http_request(&mut stream) {
        Ok(req) => req,
        Err(HttpReadError::Closed) => return,
        Err(HttpReadError::BadRequest(msg)) => {
            write_json_error(&mut stream, 400, "Bad Request", msg);
            return;
        }
        Err(HttpReadError::PayloadTooLarge) => {
            write_json_error(&mut stream, 413, "Payload Too Large", "request exceeds size cap");
            return;
        }
    };
    // Defeat DNS rebinding attacks: HTTP/1.1 requires Host, and Host MUST match loopback or bind_host!
    let Some(ref h) = host_hdr else {
        write_json_error(&mut stream, 400, "Bad Request", "missing required Host header");
        return;
    };
    if !is_allowed_host(h, &ctx.bind_host) {
        write_json_error(&mut stream, 403, "Forbidden", "non-loopback Host header rejected (DNS rebinding guard)");
        return;
    }
    let cors_extra = origin
        .as_deref()
        .filter(|o| is_allowed_origin(o, &ctx.bind_host))
        .map(|o| format!("Vary: Origin\r\nAccess-Control-Allow-Origin: {o}\r\n"));
    let (path, query) = match target_uri.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target_uri.as_str(), ""),
    };

    match (method.as_str(), path) {
        ("GET", "/") | ("GET", "/index.html") => {
            let p = ctx.studio_dir.join("index.html");
            match fs::read(&p) {
                Ok(bytes) => write_http_response(
                    &mut stream,
                    200,
                    "OK",
                    "text/html; charset=utf-8",
                    &bytes,
                    // Intentionally JS-readable (NO HttpOnly): `studio/index.html` checks
                    // `document.cookie.includes("vux_live=1")` to enable live `/api/live` hot-reload polling.
                    Some("Set-Cookie: vux_live=1; Path=/; SameSite=Strict\r\n"),
                ),
                Err(_) => write_json_error(&mut stream, 404, "Not Found", "studio/index.html missing"),
            }
        }
        ("GET", "/dsl")
        | ("GET", "/dsl_ide.html")
        | ("GET", "/ide")
        | ("GET", "/ide/")
        | ("GET", "/ide/index.html") => {
            let p = ctx.studio_dir.join("dsl_ide.html");
            match fs::read(&p) {
                Ok(bytes) => write_http_response(
                    &mut stream,
                    200,
                    "OK",
                    "text/html; charset=utf-8",
                    &bytes,
                    // Intentionally JS-readable (NO HttpOnly): `studio/index.html` checks
                    // `document.cookie.includes("vux_live=1")` to enable live `/api/live` hot-reload polling.
                    Some("Set-Cookie: vux_live=1; Path=/; SameSite=Strict\r\n"),
                ),
                Err(_) => write_json_error(&mut stream, 404, "Not Found", "studio/dsl_ide.html missing"),
            }
        }
        ("GET", "/vux_wasm_shim.wasm") | ("GET", "/ide/vux_wasm_shim.wasm") => {
            let p = ctx.studio_dir.join("vux_wasm_shim.wasm");
            match fs::read(&p) {
                Ok(bytes) => write_http_response(
                    &mut stream,
                    200,
                    "OK",
                    "application/wasm",
                    &bytes,
                    None,
                ),
                Err(_) => write_json_error(&mut stream, 404, "Not Found", "vux_wasm_shim.wasm missing"),
            }
        }
        ("GET", p) if p.starts_with("/vux/") => {
            let req_name = &p["/vux/".len()..];
            if let Err(msg) = validate_vux_asset_name(req_name) {
                write_json_error(&mut stream, 403, "Forbidden", msg);
                return;
            }
            let Some(vux_dir) = resolve_vux_portal_dir(&ctx.studio_dir) else {
                write_json_error(&mut stream, 404, "Not Found", "docs/portal/vux directory missing");
                return;
            };
            match resolve_confined_vux_asset(&vux_dir, req_name) {
                Ok((resolved, mime)) => match fs::read(&resolved) {
                    Ok(bytes) => write_http_response(&mut stream, 200, "OK", mime, &bytes, None),
                    Err(_) => write_json_error(&mut stream, 404, "Not Found", "vux asset unreadable"),
                },
                Err((status, reason, msg)) => write_json_error(&mut stream, status, reason, msg),
            }
        }
        ("GET", "/workbench") | ("GET", "/vux_studio.html") | ("GET", "/studio") => {
            let p = ctx.studio_dir.join("vux_studio.html");
            match fs::read(&p) {
                Ok(bytes) => write_http_response(
                    &mut stream,
                    200,
                    "OK",
                    "text/html; charset=utf-8",
                    &bytes,
                    Some("Set-Cookie: vux_live=1; Path=/; SameSite=Strict\r\n"),
                ),
                Err(_) => write_json_error(&mut stream, 404, "Not Found", "studio/vux_studio.html missing"),
            }
        }
        ("GET", "/vux_studio_worker.js") => {
            let p = ctx.studio_dir.join("vux_studio_worker.js");
            match fs::read(&p) {
                Ok(bytes) => write_http_response(
                    &mut stream,
                    200,
                    "OK",
                    "application/javascript; charset=utf-8",
                    &bytes,
                    None,
                ),
                Err(_) => write_json_error(&mut stream, 404, "Not Found", "studio/vux_studio_worker.js missing"),
            }
        }
        ("GET", "/vux_studio_compat.wasm") => {
            let p = ctx.studio_dir.join("vux_studio_compat.wasm");
            match fs::read(&p) {
                Ok(bytes) => write_http_response(
                    &mut stream,
                    200,
                    "OK",
                    "application/wasm",
                    &bytes,
                    None,
                ),
                Err(_) => write_json_error(&mut stream, 404, "Not Found", "studio/vux_studio_compat.wasm missing"),
            }
        }
        ("GET", "/api/health") => {
            let mut obj = JsonVal::obj();
            obj.insert("status".into(), JsonVal::str_val("ok"));
            obj.insert("server".into(), JsonVal::str_val("vux-serve"));
            obj.insert("zero_deps".into(), JsonVal::Bool(true));
            obj.insert("unsafe_blocks".into(), JsonVal::Uint(0));
            obj.insert("z_buffer_bytes".into(), JsonVal::Uint(0));
            write_json_ok_with_headers(&mut stream, &JsonVal::from_obj(obj), cors_extra.as_deref());
        }
        ("GET", "/api/pages") => {
            let pages = list_available_pages(&ctx.target);
            let arr = pages.into_iter().map(JsonVal::str_val).collect();
            let mut obj = JsonVal::obj();
            obj.insert("pages".into(), JsonVal::Arr(arr));
            write_json_ok_with_headers(&mut stream, &JsonVal::from_obj(obj), cors_extra.as_deref());
        }
        ("GET", "/api/live") => {
            let file_param = extract_query_param(query, "file");
            match load_target_html(&ctx.target, file_param.as_deref()) {
                Ok((filename, html_src)) => {
                    let sha = sha256_hex(html_src.as_bytes());
                    let rev = {
                        let mut guard = ctx.watch.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.last_sha256 != sha {
                            guard.last_sha256 = sha.clone();
                            guard.rev = guard.rev.saturating_add(1).max(1);
                        }
                        guard.rev.max(1)
                    };
                    match compile_live_payload(&filename, &html_src, &sha, rev) {
                        Ok(val) => write_json_ok_with_headers(&mut stream, &val, cors_extra.as_deref()),
                        Err(e) => write_json_error(&mut stream, 422, "Unprocessable Entity", &e),
                    }
                }
                Err((status, reason, msg)) => write_json_error(&mut stream, status, reason, msg),
            }
        }
        ("POST", "/api/compile") => {
            if let Some(ref orig) = origin
                && !is_allowed_origin(orig, &ctx.bind_host)
            {
                write_json_error(&mut stream, 403, "Forbidden", "cross-origin POST rejected");
                return;
            }
            if body.len() > MAX_LIVE_HTML_BYTES {
                write_json_error(&mut stream, 413, "Payload Too Large", "HTML exceeds 256 KiB cap");
                return;
            }
            match String::from_utf8(body) {
                Ok(html_src) => {
                    let sha = sha256_hex(html_src.as_bytes());
                    match compile_live_payload("inline.html", &html_src, &sha, 1) {
                        Ok(val) => write_json_ok_with_headers(&mut stream, &val, cors_extra.as_deref()),
                        Err(e) => write_json_error(&mut stream, 422, "Unprocessable Entity", &e),
                    }
                }
                Err(_) => write_json_error(&mut stream, 400, "Bad Request", "request body must be valid UTF-8"),
            }
        }
        ("OPTIONS", _) => {
            let cors_hdr = match origin.as_deref().filter(|o| is_allowed_origin(o, &ctx.bind_host)) {
                Some(o) => format!(
                    "Vary: Origin\r\nAccess-Control-Allow-Origin: {o}\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\n"
                ),
                None => "Vary: Origin\r\n".to_string(),
            };
            write_http_response(&mut stream, 204, "No Content", "text/plain", &[], Some(&cors_hdr));
        }
        _ => {
            write_json_error(&mut stream, 404, "Not Found", "endpoint not found");
        }
    }
}

fn compile_live_payload(
    filename: &str,
    html_src: &str,
    sha256: &str,
    rev: u32,
) -> Result<JsonVal, String> {
    let vp = Viewport::new(720, 440, 1.0, 8);
    let scene = compile_html_to_scene(html_src, vp, 0.0)
        .map_err(|e| format!("HTML compilation failed: {:?}", e))?;
    let aria_json = scene.aria_tree.to_json();
    let aria_sha = sha256_hex(aria_json.as_bytes());

    let mut obj = JsonVal::obj();
    obj.insert("filename".into(), JsonVal::str_val(filename));
    obj.insert("rev".into(), JsonVal::Uint(rev as u64));
    obj.insert("sha256".into(), JsonVal::str_val(sha256));
    obj.insert("dom_nodes".into(), JsonVal::Uint(scene.dom.nodes.len() as u64));
    obj.insert("primitives".into(), JsonVal::Uint(scene.primitives.len() as u64));
    obj.insert("glyphs".into(), JsonVal::Uint(scene.positioned_glyphs.len() as u64));
    obj.insert("bsp_depth".into(), JsonVal::Uint(scene.bsp_static.max_depth as u64));
    obj.insert("aria_nodes".into(), JsonVal::Uint(scene.aria_tree.nodes.len() as u64));
    obj.insert("aria_sha256".into(), JsonVal::str_val(aria_sha));
    obj.insert("z_buffer_bytes".into(), JsonVal::Uint(0));
    obj.insert("html".into(), JsonVal::str_val(html_src));
    Ok(JsonVal::from_obj(obj))
}

fn list_available_pages(target: &ServeTarget) -> Vec<String> {
    match target {
        ServeTarget::Builtin => vec![
            "showcase.html".into(),
            "glass_modal.html".into(),
            "telemetry.html".into(),
        ],
        ServeTarget::SingleFile(p) => vec![
            p.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("index.html")
                .to_string(),
        ],
        ServeTarget::Directory(dir) => {
            let mut out = Vec::new();
            if let Ok(rd) = fs::read_dir(dir) {
                for entry in rd.flatten() {
                    let path = entry.path();
                    if path.is_file()
                        && let Some(name) = path.file_name().and_then(|s| s.to_str())
                    {
                        let lo = name.to_ascii_lowercase();
                        if lo.ends_with(".html") || lo.ends_with(".htm") {
                            out.push(name.to_string());
                        }
                    }
                }
            }
            out.sort();
            out
        }
    }
}

fn load_target_html(
    target: &ServeTarget,
    file_param: Option<&str>,
) -> Result<(String, String), (u16, &'static str, &'static str)> {
    match target {
        ServeTarget::Builtin => match file_param {
            None | Some("") | Some("showcase.html") => {
                Ok(("showcase.html".into(), BUILTIN_WEB_SHOWCASE_HTML.into()))
            }
            Some("glass_modal.html") => {
                Ok(("glass_modal.html".into(), BUILTIN_GLASS_MODAL_HTML.into()))
            }
            Some("telemetry.html") => {
                Ok(("telemetry.html".into(), BUILTIN_TELEMETRY_HTML.into()))
            }
            Some(_) => Err((403, "Forbidden", "unknown built-in page requested")),
        },
        ServeTarget::SingleFile(path) => {
            if let Some(req) = file_param
                && !req.is_empty()
            {
                let expected = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if req != expected {
                    return Err((403, "Forbidden", "file outside single-file serve target rejected"));
                }
            }
            let bytes = fs::read(path).map_err(|_| (404, "Not Found", "target HTML unreadable"))?;
            if bytes.len() > MAX_LIVE_HTML_BYTES {
                return Err((413, "Payload Too Large", "target HTML exceeds 256 KiB cap"));
            }
            let text = String::from_utf8(bytes)
                .map_err(|_| (422, "Unprocessable Entity", "target HTML is not valid UTF-8"))?;
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("live.html")
                .to_string();
            Ok((name, text))
        }
        ServeTarget::Directory(dir) => {
            let pages = list_available_pages(target);
            let chosen = match file_param {
                Some(f) if !f.is_empty() => f.to_string(),
                _ => pages
                    .first()
                    .cloned()
                    .ok_or((404, "Not Found", "no .html files in served directory"))?,
            };
            let resolved = resolve_confined_html_file(dir, &chosen)
                .map_err(|msg| (403, "Forbidden", msg))?;
            let bytes =
                fs::read(&resolved).map_err(|_| (404, "Not Found", "target HTML unreadable"))?;
            if bytes.len() > MAX_LIVE_HTML_BYTES {
                return Err((413, "Payload Too Large", "target HTML exceeds 256 KiB cap"));
            }
            let text = String::from_utf8(bytes)
                .map_err(|_| (422, "Unprocessable Entity", "target HTML is not valid UTF-8"))?;
            Ok((chosen, text))
        }
    }
}

fn percent_decode_simple(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex_val = |b: u8| -> Option<u8> {
                match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                }
            };
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == key
        {
            return Some(percent_decode_simple(v));
        }
    }
    None
}

enum HttpReadError {
    Closed,
    BadRequest(&'static str),
    PayloadTooLarge,
}

fn parse_validated_authority(authority: &str) -> Option<&str> {
    let a = authority.trim();
    if a.is_empty()
        || a.bytes()
            .any(|b| b <= 0x20 || b == 0x7F || matches!(b, b'@' | b'/' | b'\\' | b'?' | b'#'))
    {
        return None;
    }
    let (host, port_opt) = if let Some(after_lb) = a.strip_prefix('[') {
        let (ip6, rest) = after_lb.split_once(']')?;
        if rest.is_empty() {
            (ip6, None)
        } else {
            let port_s = rest.strip_prefix(':')?;
            (ip6, Some(port_s))
        }
    } else if let Some((h, port_s)) = a.split_once(':') {
        (h, Some(port_s))
    } else {
        (a, None)
    };
    if let Some(p) = port_opt {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let parsed = p.parse::<u16>().ok()?;
        if parsed == 0 {
            return None;
        }
    }
    Some(host)
}

/// Strictly validates an HTTP `Host` header (or Origin authority) against loopback hosts:
/// `127.0.0.1`, `localhost`, or `[::1]` with an optional numeric port (`:1..=65535`).
/// Rejects port `0`, userinfo (`@`), paths (`/`), whitespace, control characters, and non-loopback domains.
#[cfg(test)]
fn is_loopback_host(authority: &str) -> bool {
    let Some(host) = parse_validated_authority(authority) else {
        return false;
    };
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1"
}

fn is_allowed_host(authority: &str, bind_host: &str) -> bool {
    let Some(host) = parse_validated_authority(authority) else {
        return false;
    };
    if host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1" {
        return true;
    }
    let bh = bind_host.trim().trim_matches(|c| c == '[' || c == ']');
    !bh.is_empty() && bh != "0.0.0.0" && bh != "::" && host.eq_ignore_ascii_case(bh)
}

#[cfg(test)]
fn is_loopback_origin(origin: &str) -> bool {
    is_allowed_origin(origin, "127.0.0.1")
}

fn is_allowed_origin(origin: &str, bind_host: &str) -> bool {
    let o = origin.trim();
    if o.is_empty() || o.bytes().any(|b| b <= 0x20 || b == 0x7F) {
        return false;
    }
    let Some(rest) = o
        .strip_prefix("http://")
        .or_else(|| o.strip_prefix("https://"))
    else {
        return false;
    };
    is_allowed_host(rest, bind_host)
}

fn is_http_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_'
                | b'`' | b'|' | b'~'
        )
}

type ParsedHttpReq = (String, String, Vec<u8>, Option<String>, Option<String>);

fn read_http_request(stream: &mut TcpStream) -> Result<ParsedHttpReq, HttpReadError> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_len: usize = 0;
    let mut saw_content_len = false;
    let mut is_chunked = false;
    let mut origin: Option<String> = None;
    let mut host_hdr: Option<String> = None;
    let mut scan_from: usize = 0;
    const MAX_HEADER_BYTES: usize = 16 * 1024;
    // Total request wall-clock deadline defeats Slowloris trickle attacks.
    let deadline = Instant::now() + Duration::from_secs(5);

    loop {
        if buf.len() >= MAX_HTTP_REQUEST_BYTES {
            return Err(HttpReadError::PayloadTooLarge);
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(HttpReadError::BadRequest("HTTP request timed out"));
        }
        let rem = (deadline - now).min(Duration::from_secs(2));
        let _ = stream.set_read_timeout(Some(rem));

        let n = match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => n,
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let cap = (MAX_HTTP_REQUEST_BYTES - buf.len()).min(n);
        buf.extend_from_slice(&tmp[..cap]);

        if header_end.is_none() {
            // O(N) incremental scan for `\r\n\r\n` (eliminates O(N^2) 1-byte trickle CPU DoS)
            let window_start = scan_from.saturating_sub(3);
            if let Some(rel) = find_subslice(&buf[window_start..], b"\r\n\r\n") {
                let pos = window_start + rel;
                if pos > MAX_HEADER_BYTES {
                    return Err(HttpReadError::BadRequest("HTTP headers exceed 16 KiB cap"));
                }
                header_end = Some(pos + 4);
                let hdr_str = std::str::from_utf8(&buf[..pos])
                    .map_err(|_| HttpReadError::BadRequest("non-UTF8 HTTP headers"))?;
                // RFC 9112 strict CRLF splitting: reject bare `\n` / `\r`, missing `:`, and invalid header names
                for line in hdr_str.split("\r\n").skip(1) {
                    if line.contains('\n') || line.contains('\r') {
                        return Err(HttpReadError::BadRequest("bare CR/LF in HTTP header rejected"));
                    }
                    let Some((k, v)) = line.split_once(':') else {
                        return Err(HttpReadError::BadRequest("malformed HTTP header missing ':'"));
                    };
                    if k.is_empty() || !k.bytes().all(is_http_tchar) {
                        return Err(HttpReadError::BadRequest("invalid HTTP header field name"));
                    }
                    let key = k;
                    if key.eq_ignore_ascii_case("transfer-encoding") {
                        if is_chunked {
                            return Err(HttpReadError::BadRequest(
                                "duplicate Transfer-Encoding header rejected",
                            ));
                        }
                        if !v.trim().eq_ignore_ascii_case("chunked") {
                            return Err(HttpReadError::BadRequest(
                                "unsupported Transfer-Encoding value",
                            ));
                        }
                        is_chunked = true;
                    }
                    if key.eq_ignore_ascii_case("content-length") {
                        let cl_raw = v.trim();
                        if cl_raw.is_empty() || !cl_raw.bytes().all(|b| b.is_ascii_digit()) {
                            return Err(HttpReadError::BadRequest("malformed Content-Length header"));
                        }
                        let parsed = cl_raw.parse::<usize>().map_err(|_| {
                            HttpReadError::BadRequest("malformed Content-Length header")
                        })?;
                        if saw_content_len {
                            return Err(HttpReadError::BadRequest(
                                "duplicate Content-Length header rejected",
                            ));
                        }
                        if parsed > MAX_LIVE_HTML_BYTES {
                            return Err(HttpReadError::PayloadTooLarge);
                        }
                        saw_content_len = true;
                        content_len = parsed;
                    }
                    if key.eq_ignore_ascii_case("origin") {
                        if origin.is_some() {
                            return Err(HttpReadError::BadRequest(
                                "duplicate Origin header rejected",
                            ));
                        }
                        origin = Some(v.trim().to_string());
                    }
                    if key.eq_ignore_ascii_case("host") {
                        if host_hdr.is_some() {
                            return Err(HttpReadError::BadRequest(
                                "duplicate Host header rejected",
                            ));
                        }
                        host_hdr = Some(v.trim().to_string());
                    }
                }
                if is_chunked && saw_content_len {
                    // RFC 9112 §6.3: reject dual Content-Length + Transfer-Encoding to eliminate smuggling!
                    return Err(HttpReadError::BadRequest(
                        "CL/TE request smuggling rejected",
                    ));
                }
            } else {
                if buf.len() > MAX_HEADER_BYTES {
                    return Err(HttpReadError::BadRequest("HTTP headers exceed 16 KiB cap"));
                }
                scan_from = buf.len();
            }
        }
        if let Some(hend) = header_end {
            if is_chunked {
                if decode_chunked_complete(&buf[hend..], MAX_LIVE_HTML_BYTES)?.is_some() {
                    break;
                }
            } else if buf.len() >= hend.saturating_add(content_len) {
                break;
            }
        }
    }

    let hend = header_end.ok_or(HttpReadError::Closed)?;
    let hdr_str = std::str::from_utf8(&buf[..hend.saturating_sub(4)])
        .map_err(|_| HttpReadError::BadRequest("non-UTF8 HTTP headers"))?;
    let req_line = hdr_str.split("\r\n").next().ok_or(HttpReadError::Closed)?;
    if req_line.contains('\n') || req_line.contains('\r') {
        return Err(HttpReadError::BadRequest("bare CR/LF in request line rejected"));
    }
    let mut parts = req_line.split_whitespace();
    let method = parts
        .next()
        .ok_or(HttpReadError::BadRequest("missing HTTP method"))?
        .to_string();
    let uri = parts
        .next()
        .ok_or(HttpReadError::BadRequest("missing HTTP URI"))?
        .to_string();
    let body = if is_chunked {
        decode_chunked_complete(&buf[hend..], MAX_LIVE_HTML_BYTES)?
            .ok_or(HttpReadError::BadRequest("truncated chunked HTTP body"))?
    } else {
        if buf.len() < hend.saturating_add(content_len) {
            return Err(HttpReadError::BadRequest("truncated HTTP body"));
        }
        buf[hend..hend + content_len].to_vec()
    };
    Ok((method, uri, body, origin, host_hdr))
}

/// Strictly decodes an RFC 9112 `Transfer-Encoding: chunked` request body buffer up to `max_bytes`.
/// Returns `Ok(None)` if more bytes are still needed, `Ok(Some(body))` once terminated cleanly,
/// or `Err(PayloadTooLarge | BadRequest)` on overflow/malformed framing.
fn decode_chunked_complete(raw: &[u8], max_bytes: usize) -> Result<Option<Vec<u8>>, HttpReadError> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    loop {
        let Some(rel_crlf) = find_subslice(&raw[pos..], b"\r\n") else {
            return Ok(None);
        };
        let line_bytes = &raw[pos..pos + rel_crlf];
        if line_bytes.len() > 256 || line_bytes.contains(&b'\n') || line_bytes.contains(&b'\r') {
            return Err(HttpReadError::BadRequest("malformed chunk size line"));
        }
        let line_str = std::str::from_utf8(line_bytes)
            .map_err(|_| HttpReadError::BadRequest("non-UTF8 chunk size line"))?;
        let hex_str = line_str.split(';').next().unwrap_or("").trim();
        if hex_str.is_empty() || !hex_str.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(HttpReadError::BadRequest("invalid chunk size hex"));
        }
        let chunk_len = usize::from_str_radix(hex_str, 16)
            .map_err(|_| HttpReadError::BadRequest("chunk size overflow"))?;
        pos += rel_crlf + 2;
        if chunk_len == 0 {
            // Require terminating CRLF (or empty trailer ending in CRLF)
            if pos + 2 <= raw.len() && &raw[pos..pos + 2] == b"\r\n" {
                return Ok(Some(out));
            }
            if find_subslice(&raw[pos..], b"\r\n\r\n").is_some() {
                return Ok(Some(out));
            }
            return Ok(None);
        }
        if out.len().saturating_add(chunk_len) > max_bytes {
            return Err(HttpReadError::PayloadTooLarge);
        }
        if pos.saturating_add(chunk_len).saturating_add(2) > raw.len() {
            return Ok(None);
        }
        out.extend_from_slice(&raw[pos..pos + chunk_len]);
        pos += chunk_len;
        if &raw[pos..pos + 2] != b"\r\n" {
            return Err(HttpReadError::BadRequest("missing chunk CRLF terminator"));
        }
        pos += 2;
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn write_json_ok_with_headers(stream: &mut TcpStream, val: &JsonVal, extra_headers: Option<&str>) {
    let json = val.to_canonical_json().unwrap_or_else(|_| "{}".into());
    write_http_response(
        stream,
        200,
        "OK",
        "application/json; charset=utf-8",
        json.as_bytes(),
        extra_headers,
    );
}

fn write_json_error(stream: &mut TcpStream, status: u16, reason: &str, message: &str) {
    let mut obj = JsonVal::obj();
    obj.insert("error".into(), JsonVal::str_val(message));
    let json = JsonVal::from_obj(obj)
        .to_canonical_json()
        .unwrap_or_else(|_| "{\"error\":\"internal\"}".into());
    write_http_response(
        stream,
        status,
        reason,
        "application/json; charset=utf-8",
        json.as_bytes(),
        None,
    );
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    extra_headers: Option<&str>,
) {
    let extra = extra_headers.unwrap_or("");
    let header = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n{}\r\n",
        status,
        reason,
        content_type,
        body.len(),
        extra
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_raw(addr: SocketAddr, req: &str) -> String {
        let mut s = TcpStream::connect(addr).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(3))).ok();
        s.write_all(req.as_bytes()).expect("write");
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn cwe22_path_traversal_and_non_html_rejected() {
        let tmp = std::env::temp_dir().join("vux_serve_cwe22_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("mkdir");
        fs::write(tmp.join("ok.html"), "<html><body><h1>OK</h1></body></html>").expect("write");
        fs::write(tmp.join("secret.txt"), "nope").expect("write");

        assert!(resolve_confined_html_file(&tmp, "ok.html").is_ok());
        assert!(resolve_confined_html_file(&tmp, "../Cargo.toml").is_err());
        assert!(resolve_confined_html_file(&tmp, "..\\Cargo.toml").is_err());
        assert!(resolve_confined_html_file(&tmp, "sub/ok.html").is_err());
        assert!(resolve_confined_html_file(&tmp, "secret.txt").is_err());
        assert!(resolve_confined_html_file(&tmp, "ok.html\0.txt").is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn live_tcp_server_serves_studio_detects_hot_reload_edit_and_compiles_post() {
        let tmp = std::env::temp_dir().join("vux_serve_live_e2e_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("mkdir");
        let target_html = tmp.join("live_page.html");
        fs::write(
            &target_html,
            "<!DOCTYPE html><html><body><h1>Rev One</h1><button>Go</button></body></html>",
        )
        .expect("write v1");

        let studio_stub = tmp.join("studio_stub");
        fs::create_dir_all(&studio_stub).expect("mkdir studio");
        fs::write(studio_stub.join("index.html"), "<!DOCTYPE html><canvas id=\"vux\"></canvas>")
            .expect("write stub");

        let handle = start_server_background(ServeConfig {
            host: "127.0.0.1".into(),
            port: 0,
            target: ServeTarget::SingleFile(target_html.clone()),
            studio_dir: studio_stub,
        })
        .expect("start server");

        // 1. Health check
        let h_resp = http_raw(handle.addr, "GET /api/health HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(h_resp.starts_with("HTTP/1.1 200 OK"), "health failed: {}", h_resp);
        assert!(h_resp.contains("\"zero_deps\":true"));

        // 2. Root Studio page sets JS-readable vux_live=1 cookie (must NOT be HttpOnly so document.cookie detects live mode)
        let r_resp = http_raw(handle.addr, "GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(r_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(r_resp.contains("Set-Cookie: vux_live=1; Path=/; SameSite=Strict"));
        assert!(!r_resp.contains("HttpOnly"), "vux_live=1 must remain readable by studio/index.html document.cookie");

        // 3. Initial GET /api/live -> rev == 1
        let l1 = http_raw(handle.addr, "GET /api/live HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(l1.starts_with("HTTP/1.1 200 OK"));
        assert!(l1.contains("\"rev\":1"), "expected rev 1: {}", l1);
        assert!(l1.contains("Rev One"));

        // 4. Modify target HTML on disk -> GET /api/live MUST bump rev == 2!
        fs::write(
            &target_html,
            "<!DOCTYPE html><html><body><h1>Rev Two Edited</h1><p>Live reload</p></body></html>",
        )
        .expect("write v2");
        let l2 = http_raw(handle.addr, "GET /api/live HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(l2.starts_with("HTTP/1.1 200 OK"));
        assert!(l2.contains("\"rev\":2"), "expected rev 2 after edit: {}", l2);
        assert!(l2.contains("Rev Two Edited"));

        // 5. Path traversal blocked with 403
        let bad = http_raw(
            handle.addr,
            "GET /api/live?file=%2e%2e%2fCargo.toml HTTP/1.1\r\nHost: localhost\r\n\r\n",
        );
        assert!(bad.starts_with("HTTP/1.1 403 Forbidden"), "expected 403: {}", bad);

        // 6. POST /api/compile compiles raw HTML body live
        let post_body = "<!DOCTYPE html><html><body><h2>POST Compiled</h2></body></html>";
        let post_req = format!(
            "POST /api/compile HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{}",
            post_body.len(),
            post_body
        );
        let p_resp = http_raw(handle.addr, &post_req);
        assert!(p_resp.starts_with("HTTP/1.1 200 OK"), "POST failed: {}", p_resp);
        assert!(p_resp.contains("\"z_buffer_bytes\":0"));

        handle.stop();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn adv_round1_serve_dns_rebinding_ipv6_origin_userinfo_and_conn_guard() {
        // 1. Unit checks for IPv6 loopback, userinfo bypass, path injection
        assert!(is_loopback_origin("http://127.0.0.1:8080"));
        assert!(is_loopback_origin("https://localhost:3000"));
        assert!(is_loopback_origin("http://[::1]:8080"));
        assert!(is_loopback_origin("http://[::1]"));
        assert!(!is_loopback_origin("http://127.0.0.1@evil.com"));
        assert!(!is_loopback_origin("http://localhost/evil"));
        assert!(!is_loopback_origin("http://evil.com"));
        assert!(!is_loopback_host("evil.com:8080"));
        assert!(is_loopback_host("[::1]:8080"));

        // 2. ConnGuard panic-safety
        let counter = Arc::new(AtomicUsize::new(1));
        let c2 = Arc::clone(&counter);
        let _ = std::panic::catch_unwind(move || {
            let _g = ConnGuard { active: c2 };
            panic!("simulated worker panic");
        });
        assert_eq!(counter.load(Ordering::Acquire), 0, "ConnGuard MUST decrement on panic");

        // 3. Live TCP test: DNS rebinding Host, duplicate Origin, bare LF, and OPTIONS Vary: Origin
        let tmp = std::env::temp_dir().join("vux_serve_adv_round1_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("mkdir");
        fs::write(tmp.join("index.html"), "<html></html>").expect("write");

        let handle = start_server_background(ServeConfig {
            host: "127.0.0.1".into(),
            port: 0,
            target: ServeTarget::Builtin,
            studio_dir: tmp.clone(),
        })
        .expect("start server");

        let rebind = http_raw(handle.addr, "GET /api/health HTTP/1.1\r\nHost: attacker.evil\r\n\r\n");
        assert!(rebind.starts_with("HTTP/1.1 403 Forbidden"), "DNS rebinding Host must 403: {rebind}");

        let dup_orig = http_raw(
            handle.addr,
            "POST /api/compile HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost\r\nOrigin: http://evil.com\r\nContent-Length: 2\r\n\r\n{}",
        );
        assert!(dup_orig.starts_with("HTTP/1.1 400 Bad Request"), "Duplicate Origin must 400: {dup_orig}");

        let userinfo = http_raw(
            handle.addr,
            "POST /api/compile HTTP/1.1\r\nHost: localhost\r\nOrigin: http://127.0.0.1@evil.com\r\nContent-Length: 2\r\n\r\n{}",
        );
        assert!(userinfo.starts_with("HTTP/1.1 403 Forbidden"), "Userinfo Origin bypass must 403: {userinfo}");

        let opt_ipv6 = http_raw(
            handle.addr,
            "OPTIONS /api/compile HTTP/1.1\r\nHost: [::1]:8080\r\nOrigin: http://[::1]:8080\r\n\r\n",
        );
        assert!(opt_ipv6.starts_with("HTTP/1.1 204 No Content"), "IPv6 OPTIONS must 204: {opt_ipv6}");
        assert!(opt_ipv6.contains("Vary: Origin"), "OPTIONS must emit Vary: Origin: {opt_ipv6}");
        assert!(
            opt_ipv6.contains("Access-Control-Allow-Origin: http://[::1]:8080"),
            "IPv6 loopback Origin must be accepted: {opt_ipv6}"
        );

        // 4. Round 2: Missing Host -> 400; malformed header / +10 Content-Length -> 400; port 0 -> 403;
        //    GET/POST /api/* emit Vary: Origin + ACAO for valid loopback Origin!
        let no_host = http_raw(handle.addr, "GET /api/health HTTP/1.1\r\n\r\n");
        assert!(no_host.starts_with("HTTP/1.1 400 Bad Request"), "Missing Host must 400: {no_host}");

        let bad_hdr = http_raw(handle.addr, "GET /api/health HTTP/1.1\r\nHost: localhost\r\nNotAHeader\r\n\r\n");
        assert!(bad_hdr.starts_with("HTTP/1.1 400 Bad Request"), "Malformed header must 400: {bad_hdr}");

        let plus_cl = http_raw(
            handle.addr,
            "POST /api/compile HTTP/1.1\r\nHost: localhost\r\nContent-Length: +2\r\n\r\n{}",
        );
        assert!(plus_cl.starts_with("HTTP/1.1 400 Bad Request"), "+2 Content-Length must 400: {plus_cl}");

        let port0 = http_raw(handle.addr, "GET /api/health HTTP/1.1\r\nHost: localhost:0\r\n\r\n");
        assert!(port0.starts_with("HTTP/1.1 403 Forbidden"), "Host port 0 must 403: {port0}");

        let cors_get = http_raw(
            handle.addr,
            "GET /api/health HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost:3000\r\n\r\n",
        );
        assert!(cors_get.starts_with("HTTP/1.1 200 OK"), "CORS GET failed: {cors_get}");
        assert!(
            cors_get.contains("Access-Control-Allow-Origin: http://localhost:3000")
                && cors_get.contains("Vary: Origin"),
            "GET /api/health must emit CORS headers for loopback Origin: {cors_get}"
        );

        // 5. P0 / VUX-STRESS-04: Bounded chunked POST /api/compile succeeds, while CL+TE smuggling rejects 400!
        let chunk_a = "<div style=\"width:80px;height:40px\">";
        let chunk_b = "Chunked OK</div>";
        let chunked_req = format!(
            "POST /api/compile HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
            chunk_a.len(),
            chunk_a,
            chunk_b.len(),
            chunk_b
        );
        let chunked_resp = http_raw(handle.addr, &chunked_req);
        assert!(
            chunked_resp.starts_with("HTTP/1.1 200 OK"),
            "Valid bounded chunked POST /api/compile must return 200 OK: {chunked_resp}"
        );
        assert!(
            chunked_resp.contains("\"z_buffer_bytes\":0") && chunked_resp.contains("Chunked OK"),
            "Chunked POST /api/compile must return compiled payload with reconstructed body: {chunked_resp}"
        );

        let bad_hex_req = "POST /api/compile HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\nZZ\r\nabc\r\n0\r\n\r\n";
        let bad_hex_resp = http_raw(handle.addr, bad_hex_req);
        assert!(
            bad_hex_resp.starts_with("HTTP/1.1 400 Bad Request"),
            "Invalid chunk hex size must be rejected with 400: {bad_hex_resp}"
        );

        let oversized_chunk_req = format!(
            "POST /api/compile HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n0\r\n\r\n",
            MAX_LIVE_HTML_BYTES + 64
        );
        let oversized_chunk_resp = http_raw(handle.addr, &oversized_chunk_req);
        assert!(
            oversized_chunk_resp.starts_with("HTTP/1.1 413 Payload Too Large"),
            "Oversized chunked POST must be rejected with 413: {oversized_chunk_resp}"
        );

        let smuggle_req = "POST /api/compile HTTP/1.1\r\nHost: localhost\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n";
        let smuggle_resp = http_raw(handle.addr, smuggle_req);
        assert!(
            smuggle_resp.starts_with("HTTP/1.1 400 Bad Request"),
            "Dual CL+TE smuggling must be rejected with 400: {smuggle_resp}"
        );

        handle.stop();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn cwe22_cwe59_confined_vux_assets_and_symlink_rejection() {
        let tmp = std::env::temp_dir().join("vux_serve_vux_cwe22_cwe59_test");
        let _ = fs::remove_dir_all(&tmp);
        let vux_dir = tmp.join("docs").join("portal").join("vux");
        let outside_dir = tmp.join("outside");
        fs::create_dir_all(&vux_dir).expect("mkdir vux");
        fs::create_dir_all(&outside_dir).expect("mkdir outside");

        fs::write(vux_dir.join("vux-ide.js"), "export const ok = 1;").expect("write js");
        fs::write(vux_dir.join("vux-slug-fonts.vuxf"), b"VUXF\x01\x00\x00\x00").expect("write vuxf");
        fs::write(vux_dir.join("secret.txt"), "blocked").expect("write txt");
        fs::write(vux_dir.join("page.html"), "<html></html>").expect("write html");
        let outside_js = outside_dir.join("escape.js");
        fs::write(&outside_js, "export const leaked = true;").expect("write outside js");

        let (js_path, js_mime) =
            resolve_confined_vux_asset(&vux_dir, "vux-ide.js").expect("vux-ide.js allowed");
        assert_eq!(js_mime, "application/javascript; charset=utf-8");
        assert!(js_path.ends_with("vux-ide.js"));

        let (vuxf_path, vuxf_mime) =
            resolve_confined_vux_asset(&vux_dir, "vux-slug-fonts.vuxf").expect("vuxf allowed");
        assert_eq!(vuxf_mime, "application/octet-stream");
        assert!(vuxf_path.ends_with("vux-slug-fonts.vuxf"));

        // Path traversal, bad extensions, null bytes, multi-segment, and drive prefixes -> 403
        for bad in [
            "",
            "../outside/escape.js",
            "..\\outside\\escape.js",
            "%2e%2e%2foutside%2fescape.js",
            "sub/vux-ide.js",
            "vux-ide.js\0.txt",
            "secret.txt",
            "page.html",
            "vux_wasm_shim.wasm",
            "C:vux-ide.js",
        ] {
            let err = resolve_confined_vux_asset(&vux_dir, bad).expect_err(bad);
            assert_eq!(err.0, 403, "expected 403 for '{bad}', got {err:?}");
        }

        // Valid extension but missing file -> 404
        let miss = resolve_confined_vux_asset(&vux_dir, "does-not-exist.js").expect_err("missing");
        assert_eq!(miss.0, 404, "expected 404 for missing js, got {miss:?}");

        // CWE-59 symlink / junction escape rejection -> 403
        #[cfg(unix)]
        {
            let sym = vux_dir.join("sym_escape.js");
            std::os::unix::fs::symlink(&outside_js, &sym).expect("unix symlink");
            let sym_err = resolve_confined_vux_asset(&vux_dir, "sym_escape.js")
                .expect_err("unix symlink must be rejected");
            assert_eq!(sym_err.0, 403, "expected 403 for symlink, got {sym_err:?}");
            let _ = fs::remove_file(&sym);
        }
        #[cfg(windows)]
        {
            let sym = vux_dir.join("sym_escape.js");
            if std::os::windows::fs::symlink_file(&outside_js, &sym).is_ok() {
                let sym_err = resolve_confined_vux_asset(&vux_dir, "sym_escape.js")
                    .expect_err("windows file symlink must be rejected");
                assert_eq!(sym_err.0, 403, "expected 403 for file symlink, got {sym_err:?}");
                let _ = fs::remove_file(&sym);
            }
            // Directory junction works unprivileged on Windows and must also be rejected with 403.
            let junc = vux_dir.join("junc_escape.js");
            let status = std::process::Command::new("cmd")
                .args([
                    "/C",
                    "mklink",
                    "/J",
                    &junc.to_string_lossy(),
                    &outside_dir.to_string_lossy(),
                ])
                .status();
            if let Ok(st) = status
                && st.success()
            {
                let junc_err = resolve_confined_vux_asset(&vux_dir, "junc_escape.js")
                    .expect_err("windows junction must be rejected");
                assert_eq!(junc_err.0, 403, "expected 403 for junction, got {junc_err:?}");
                let _ = fs::remove_dir(&junc);
            }
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn live_tcp_server_serves_ide_routes_and_confined_vux_portal_assets() {
        let tmp = std::env::temp_dir().join("vux_serve_ide_routes_test");
        let _ = fs::remove_dir_all(&tmp);
        let studio_dir = tmp.join("studio");
        let vux_dir = tmp.join("docs").join("portal").join("vux");
        fs::create_dir_all(&studio_dir).expect("mkdir studio");
        fs::create_dir_all(&vux_dir).expect("mkdir vux");

        fs::write(studio_dir.join("index.html"), "<!DOCTYPE html><canvas id=\"vux\"></canvas>")
            .expect("write index");
        fs::write(
            studio_dir.join("dsl_ide.html"),
            "<!DOCTYPE html><body><canvas id=\"vux\"></canvas><script type=\"module\" src=\"../vux/vux-ide.js\"></script></body>",
        )
        .expect("write dsl_ide");
        fs::write(studio_dir.join("vux_wasm_shim.wasm"), b"\x00asm\x01\x00\x00\x00")
            .expect("write wasm");
        fs::write(vux_dir.join("vux-ide.js"), "export function bootIde() { return 42; }")
            .expect("write vux-ide.js");
        fs::write(vux_dir.join("vux-slug-fonts.vuxf"), b"VUXF_FONT_BANK")
            .expect("write vuxf");
        fs::write(vux_dir.join("secret.txt"), "not allowed").expect("write secret");

        let handle = start_server_background(ServeConfig {
            host: "127.0.0.1".into(),
            port: 0,
            target: ServeTarget::Builtin,
            studio_dir,
        })
        .expect("start server");

        // 1. /ide, /ide/, /ide/index.html all serve dsl_ide.html
        for route in ["/ide", "/ide/", "/ide/index.html"] {
            let req = format!("GET {route} HTTP/1.1\r\nHost: localhost\r\n\r\n");
            let resp = http_raw(handle.addr, &req);
            assert!(
                resp.starts_with("HTTP/1.1 200 OK"),
                "{route} expected 200 OK: {resp}"
            );
            assert!(
                resp.contains("Content-Type: text/html; charset=utf-8"),
                "{route} wrong content-type: {resp}"
            );
            assert!(
                resp.contains("vux-ide.js"),
                "{route} missing dsl_ide.html payload: {resp}"
            );
        }

        // 2. /ide/vux_wasm_shim.wasm serves application/wasm
        let wasm_resp = http_raw(
            handle.addr,
            "GET /ide/vux_wasm_shim.wasm HTTP/1.1\r\nHost: localhost\r\n\r\n",
        );
        assert!(wasm_resp.starts_with("HTTP/1.1 200 OK"), "wasm failed: {wasm_resp}");
        assert!(wasm_resp.contains("Content-Type: application/wasm"));
        assert!(wasm_resp.contains("\x00asm"));

        // 3. /vux/vux-ide.js serves application/javascript; charset=utf-8
        let js_resp = http_raw(
            handle.addr,
            "GET /vux/vux-ide.js HTTP/1.1\r\nHost: localhost\r\n\r\n",
        );
        assert!(js_resp.starts_with("HTTP/1.1 200 OK"), "vux-ide.js failed: {js_resp}");
        assert!(js_resp.contains("Content-Type: application/javascript; charset=utf-8"));
        assert!(js_resp.contains("bootIde"));

        // 4. /vux/vux-slug-fonts.vuxf serves application/octet-stream
        let vuxf_resp = http_raw(
            handle.addr,
            "GET /vux/vux-slug-fonts.vuxf HTTP/1.1\r\nHost: localhost\r\n\r\n",
        );
        assert!(vuxf_resp.starts_with("HTTP/1.1 200 OK"), "vuxf failed: {vuxf_resp}");
        assert!(vuxf_resp.contains("Content-Type: application/octet-stream"));
        assert!(vuxf_resp.contains("VUXF_FONT_BANK"));

        // 5. Traversal & disallowed extensions rejected with 403; missing valid ext returns 404
        for bad_route in [
            "/vux/../studio/dsl_ide.html",
            "/vux/%2e%2e%2fstudio%2fdsl_ide.html",
            "/vux/secret.txt",
            "/vux/sub/vux-ide.js",
        ] {
            let req = format!("GET {bad_route} HTTP/1.1\r\nHost: localhost\r\n\r\n");
            let resp = http_raw(handle.addr, &req);
            assert!(
                resp.starts_with("HTTP/1.1 403 Forbidden"),
                "{bad_route} must return 403 Forbidden: {resp}"
            );
        }

        let miss_resp = http_raw(
            handle.addr,
            "GET /vux/not-here.js HTTP/1.1\r\nHost: localhost\r\n\r\n",
        );
        assert!(
            miss_resp.starts_with("HTTP/1.1 404 Not Found"),
            "missing /vux/not-here.js must return 404: {miss_resp}"
        );

        handle.stop();
        let _ = fs::remove_dir_all(&tmp);
    }
}
