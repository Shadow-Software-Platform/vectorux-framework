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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use vux_html::compile_html_to_scene;
use vux_math::Viewport;

use crate::codec_io::{JsonVal, sha256_hex};

/// Maximum accepted HTTP request size (512 KiB) to prevent memory exhaustion.
const MAX_HTTP_REQUEST_BYTES: usize = 512 * 1024;
/// Maximum served `.html` file size (256 KiB, matching WASM32 `.bss` staging buffer).
const MAX_LIVE_HTML_BYTES: usize = 256 * 1024;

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
    println!("  endpoints  : GET / | GET /api/live | GET /api/pages | POST /api/compile | GET /api/health");

    let active_conns = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    const MAX_CONCURRENT_CONNS: usize = 32;

    for mut stream in listener.incoming().flatten() {
        let cur = active_conns.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        if cur >= MAX_CONCURRENT_CONNS {
            active_conns.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
            write_json_error(&mut stream, 503, "Service Unavailable", "too many concurrent connections");
            continue;
        }
        let ctx_c = Arc::clone(&ctx);
        let conns_c = Arc::clone(&active_conns);
        if thread::Builder::new()
            .name("vux-serve-worker".into())
            .spawn(move || {
                handle_connection(stream, &ctx_c);
                conns_c.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
            })
            .is_err()
        {
            active_conns.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
        }
    }
    Ok(0)
}

fn handle_connection(mut stream: TcpStream, ctx: &ServerContext) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let (method, target_uri, body, origin) = match read_http_request(&mut stream) {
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
                    Some("Set-Cookie: vux_live=1; Path=/; HttpOnly; SameSite=Strict\r\n"),
                ),
                Err(_) => write_json_error(&mut stream, 404, "Not Found", "studio/index.html missing"),
            }
        }
        ("GET", "/dsl") | ("GET", "/dsl_ide.html") => {
            let p = ctx.studio_dir.join("dsl_ide.html");
            match fs::read(&p) {
                Ok(bytes) => write_http_response(
                    &mut stream,
                    200,
                    "OK",
                    "text/html; charset=utf-8",
                    &bytes,
                    Some("Set-Cookie: vux_live=1; Path=/; HttpOnly; SameSite=Strict\r\n"),
                ),
                Err(_) => write_json_error(&mut stream, 404, "Not Found", "studio/dsl_ide.html missing"),
            }
        }
        ("GET", "/vux_wasm_shim.wasm") => {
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
        ("GET", "/api/health") => {
            let mut obj = JsonVal::obj();
            obj.insert("status".into(), JsonVal::str_val("ok"));
            obj.insert("server".into(), JsonVal::str_val("vux-serve"));
            obj.insert("zero_deps".into(), JsonVal::Bool(true));
            obj.insert("unsafe_blocks".into(), JsonVal::Uint(0));
            obj.insert("z_buffer_bytes".into(), JsonVal::Uint(0));
            write_json_ok(&mut stream, &JsonVal::from_obj(obj));
        }
        ("GET", "/api/pages") => {
            let pages = list_available_pages(&ctx.target);
            let arr = pages.into_iter().map(JsonVal::str_val).collect();
            let mut obj = JsonVal::obj();
            obj.insert("pages".into(), JsonVal::Arr(arr));
            write_json_ok(&mut stream, &JsonVal::from_obj(obj));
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
                        Ok(val) => write_json_ok(&mut stream, &val),
                        Err(e) => write_json_error(&mut stream, 422, "Unprocessable Entity", &e),
                    }
                }
                Err((status, reason, msg)) => write_json_error(&mut stream, status, reason, msg),
            }
        }
        ("POST", "/api/compile") => {
            if let Some(ref orig) = origin
                && !is_loopback_origin(orig)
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
                        Ok(val) => write_json_ok(&mut stream, &val),
                        Err(e) => write_json_error(&mut stream, 422, "Unprocessable Entity", &e),
                    }
                }
                Err(_) => write_json_error(&mut stream, 400, "Bad Request", "request body must be valid UTF-8"),
            }
        }
        ("OPTIONS", _) => {
            let cors_hdr = origin
                .as_deref()
                .filter(|o| is_loopback_origin(o))
                .map(|o| {
                    format!(
                        "Access-Control-Allow-Origin: {o}\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\n"
                    )
                });
            write_http_response(&mut stream, 204, "No Content", "text/plain", &[], cors_hdr.as_deref());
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

fn is_loopback_origin(origin: &str) -> bool {
    let o = origin.trim();
    if o.contains('\r') || o.contains('\n') {
        return false;
    }
    let rest = o
        .strip_prefix("http://")
        .or_else(|| o.strip_prefix("https://"))
        .unwrap_or("");
    let host = rest.split([':', '/']).next().unwrap_or("");
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

fn read_http_request(
    stream: &mut TcpStream,
) -> Result<(String, String, Vec<u8>, Option<String>), HttpReadError> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_len: usize = 0;
    let mut saw_content_len = false;
    let mut origin: Option<String> = None;
    let mut scan_from: usize = 0;
    const MAX_HEADER_BYTES: usize = 16 * 1024;

    loop {
        if buf.len() >= MAX_HTTP_REQUEST_BYTES {
            return Err(HttpReadError::PayloadTooLarge);
        }
        let n = match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => n,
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
                for line in hdr_str.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim();
                        if key.eq_ignore_ascii_case("transfer-encoding") {
                            // Reject Transfer-Encoding to eliminate CL/TE request smuggling
                            return Err(HttpReadError::BadRequest(
                                "Transfer-Encoding is not supported",
                            ));
                        }
                        if key.eq_ignore_ascii_case("content-length") {
                            let parsed = v.trim().parse::<usize>().map_err(|_| {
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
                            origin = Some(v.trim().to_string());
                        }
                    }
                }
            } else {
                if buf.len() > MAX_HEADER_BYTES {
                    return Err(HttpReadError::BadRequest("HTTP headers exceed 16 KiB cap"));
                }
                scan_from = buf.len();
            }
        }
        if let Some(hend) = header_end
            && buf.len() >= hend.saturating_add(content_len)
        {
            break;
        }
    }

    let hend = header_end.ok_or(HttpReadError::Closed)?;
    let hdr_str = std::str::from_utf8(&buf[..hend.saturating_sub(4)])
        .map_err(|_| HttpReadError::BadRequest("non-UTF8 HTTP headers"))?;
    let req_line = hdr_str.lines().next().ok_or(HttpReadError::Closed)?;
    let mut parts = req_line.split_whitespace();
    let method = parts
        .next()
        .ok_or(HttpReadError::BadRequest("missing HTTP method"))?
        .to_string();
    let uri = parts
        .next()
        .ok_or(HttpReadError::BadRequest("missing HTTP URI"))?
        .to_string();
    if buf.len() < hend.saturating_add(content_len) {
        return Err(HttpReadError::BadRequest("truncated HTTP body"));
    }
    let body = buf[hend..hend + content_len].to_vec();
    Ok((method, uri, body, origin))
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn write_json_ok(stream: &mut TcpStream, val: &JsonVal) {
    let json = val.to_canonical_json().unwrap_or_else(|_| "{}".into());
    write_http_response(
        stream,
        200,
        "OK",
        "application/json; charset=utf-8",
        json.as_bytes(),
        None,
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

        // 2. Root Studio page sets vux_live=1 cookie
        let r_resp = http_raw(handle.addr, "GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(r_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(r_resp.contains("Set-Cookie: vux_live=1"));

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
}
