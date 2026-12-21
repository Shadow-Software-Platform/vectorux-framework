//! Local Platform Daemon (`127.0.0.1`) Serving Converged `VUX-Studio`, `.vuxproj/` WAL,
//! `.vuxbundle` Export/Import, and CSWSH-Protected Loopback WebSocket Sync (`VUX-SPEC-12` P4.1).

use std::fs;
use std::io::Write;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::PlatformError;
use crate::bundle::{export_bundle, import_bundle};
use crate::http_codec::{
    HttpReadError, compute_ws_accept, is_allowed_host, is_allowed_origin, read_http_request_stream,
    read_ws_frame, write_ws_frame,
};
use crate::project_store::{PROJECT_SCHEMA_VERSION, ProjectStore};

const MAX_CONCURRENT_CONNS: usize = 32;

/// Configuration for the local loopback `vux platform` daemon.
#[derive(Debug, Clone)]
pub struct DaemonConfig {
    pub bind_host: String,
    pub port: u16,
    pub project_dir: PathBuf,
    pub studio_dir: PathBuf,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            bind_host: String::from("127.0.0.1"),
            port: 8787,
            project_dir: PathBuf::from("."),
            studio_dir: PathBuf::from("studio"),
        }
    }
}

struct DaemonState {
    bind_host: String,
    project_dir: PathBuf,
    studio_dir: PathBuf,
    store_lock: Mutex<()>,
    active_conns: Arc<AtomicUsize>,
    active_ws_conns: Arc<AtomicUsize>,
    ws_upgrades_total: Arc<AtomicUsize>,
    shutdown: Arc<AtomicBool>,
}

/// Handle to a background-spawned local platform daemon (for tests & embedded tooling).
pub struct PlatformDaemonHandle {
    pub addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    ws_upgrades_total: Arc<AtomicUsize>,
    join: Option<JoinHandle<()>>,
}

impl PlatformDaemonHandle {
    pub fn ws_upgrades_total(&self) -> usize {
        self.ws_upgrades_total.load(Ordering::Acquire)
    }

    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.addr);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for PlatformDaemonHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Spawns the local platform daemon on a background thread (use `port = 0` for ephemeral port).
pub fn spawn_platform_daemon(cfg: DaemonConfig) -> Result<PlatformDaemonHandle, PlatformError> {
    if !cfg.project_dir.join(".vuxproj").join("manifest.json").is_file() {
        ProjectStore::init(&cfg.project_dir, "local_project", "VectorUX Local Project")?;
    } else {
        let store = ProjectStore::open(&cfg.project_dir)?;
        let _ = store.recover_from_crash()?;
    }

    let listener = TcpListener::bind((cfg.bind_host.as_str(), cfg.port))
        .map_err(|e| PlatformError::Io(format!("bind {}:{}: {e}", cfg.bind_host, cfg.port)))?;
    let addr = listener
        .local_addr()
        .map_err(|e| PlatformError::Io(format!("local_addr: {e}")))?;
    let _ = listener.set_nonblocking(true);

    let shutdown = Arc::new(AtomicBool::new(false));
    let ws_upgrades_total = Arc::new(AtomicUsize::new(0));
    let state = Arc::new(DaemonState {
        bind_host: cfg.bind_host,
        project_dir: cfg.project_dir,
        studio_dir: cfg.studio_dir,
        store_lock: Mutex::new(()),
        active_conns: Arc::new(AtomicUsize::new(0)),
        active_ws_conns: Arc::new(AtomicUsize::new(0)),
        ws_upgrades_total: Arc::clone(&ws_upgrades_total),
        shutdown: Arc::clone(&shutdown),
    });

    let st_loop = Arc::clone(&state);
    let join = thread::Builder::new()
        .name("vux-platform-daemon".into())
        .spawn(move || accept_loop(listener, st_loop))
        .map_err(|e| PlatformError::Io(format!("spawn daemon thread: {e}")))?;

    Ok(PlatformDaemonHandle {
        addr,
        shutdown,
        ws_upgrades_total,
        join: Some(join),
    })
}

/// Blocking entry point used by `vux platform` CLI.
pub fn run_platform_daemon(cfg: DaemonConfig) -> Result<(), PlatformError> {
    let mut handle = spawn_platform_daemon(cfg)?;
    println!(
        "vux-platform listening on http://{} (Studio: http://{}/workbench | Health: http://{}/api/health)",
        handle.addr, handle.addr, handle.addr
    );
    if let Some(j) = handle.join.take() {
        let _ = j.join();
    }
    Ok(())
}

struct SlotGuard {
    ctr: Arc<AtomicUsize>,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        self.ctr.fetch_sub(1, Ordering::AcqRel);
    }
}

fn accept_loop(listener: TcpListener, state: Arc<DaemonState>) {
    while !state.shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                let prev = state.active_conns.fetch_add(1, Ordering::AcqRel);
                if prev >= MAX_CONCURRENT_CONNS {
                    state.active_conns.fetch_sub(1, Ordering::AcqRel);
                    let mut s = stream;
                    write_json_error(&mut s, 503, "Service Unavailable", "connection cap reached");
                    continue;
                }
                let guard = SlotGuard {
                    ctr: Arc::clone(&state.active_conns),
                };
                let st = Arc::clone(&state);
                let _ = thread::Builder::new()
                    .name("vux-platform-conn".into())
                    .spawn(move || {
                        let _g = guard;
                        handle_conn(stream, &st);
                    });
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(8));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(16));
            }
        }
    }
}

fn handle_conn(mut stream: TcpStream, st: &DaemonState) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let req = match read_http_request_stream(&mut stream) {
        Ok(r) => r,
        Err(HttpReadError::Closed) => return,
        Err(HttpReadError::BadRequest(msg)) => {
            write_json_error(&mut stream, 400, "Bad Request", msg);
            return;
        }
        Err(HttpReadError::PayloadTooLarge(msg)) => {
            write_json_error(&mut stream, 413, "Payload Too Large", msg);
            return;
        }
    };

    // Mandatory DNS-rebinding Host guard (403 on non-loopback Host!)
    if !is_allowed_host(&req.host, &st.bind_host) {
        write_json_error(
            &mut stream,
            403,
            "Forbidden",
            "non-loopback Host header rejected (DNS rebinding guard)",
        );
        return;
    }

    // Strict CSWSH WebSocket upgrade check BEFORE accepting ANY WebSocket session!
    let is_ws_upgrade = req
        .headers
        .get("upgrade")
        .is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
    if is_ws_upgrade || req.path == "/ws/sync" {
        let Some(ref orig) = req.origin else {
            write_json_error(
                &mut stream,
                403,
                "Forbidden",
                "missing Origin header on WebSocket upgrade (CSWSH guard)",
            );
            return;
        };
        if !is_allowed_origin(orig, &st.bind_host) {
            write_json_error(
                &mut stream,
                403,
                "Forbidden",
                "mismatched Origin header on WebSocket upgrade (CSWSH guard)",
            );
            return;
        }
        let Some(ws_key) = req.headers.get("sec-websocket-key") else {
            write_json_error(&mut stream, 400, "Bad Request", "missing Sec-WebSocket-Key");
            return;
        };
        let accept = compute_ws_accept(ws_key);
        let resp = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        if stream.write_all(resp.as_bytes()).is_err() {
            return;
        }
        st.ws_upgrades_total.fetch_add(1, Ordering::AcqRel);
        st.active_ws_conns.fetch_add(1, Ordering::AcqRel);
        let _ws_guard = SlotGuard {
            ctr: Arc::clone(&st.active_ws_conns),
        };
        handle_ws_loop(&mut stream, st);
        return;
    }

    // Reject cross-origin mutating requests
    if matches!(req.method.as_str(), "POST" | "PUT" | "DELETE")
        && let Some(ref orig) = req.origin
        && !is_allowed_origin(orig, &st.bind_host)
    {
        write_json_error(&mut stream, 403, "Forbidden", "cross-origin mutation rejected");
        return;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") | ("GET", "/workbench") | ("GET", "/vux_studio.html") => {
            serve_static_file(&mut stream, &st.studio_dir.join("vux_studio.html"), "text/html; charset=utf-8");
        }
        ("GET", "/vux_studio_worker.js") => {
            serve_static_file(&mut stream, &st.studio_dir.join("vux_studio_worker.js"), "application/javascript; charset=utf-8");
        }
        ("GET", "/vux_wasm_shim.wasm") => {
            serve_static_file(&mut stream, &st.studio_dir.join("vux_wasm_shim.wasm"), "application/wasm");
        }
        ("GET", "/vux_studio_compat.wasm") => {
            serve_static_file(&mut stream, &st.studio_dir.join("vux_studio_compat.wasm"), "application/wasm");
        }
        ("GET", "/api/health") | ("GET", "/api/ready") => {
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            let wal = ProjectStore::open(&st.project_dir)
                .and_then(|s| s.verify_wal_chain())
                .ok();
            let (wal_seq, wal_head) = wal
                .map(|w| (w.last_seq, w.head_sha256))
                .unwrap_or((0, String::new()));
            let body = format!(
                "{{\"status\":\"ok\",\"server\":\"vux-platform\",\"schema_version\":{},\"wal_seq\":{},\"wal_head_sha256\":\"{}\",\"active_ws_conns\":{},\"z_buffer_bytes\":0,\"unsafe_blocks\":0}}",
                PROJECT_SCHEMA_VERSION,
                wal_seq,
                wal_head,
                st.active_ws_conns.load(Ordering::Acquire),
            );
            write_http(&mut stream, 200, "OK", "application/json", body.as_bytes());
        }
        ("GET", "/api/project") => {
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            match ProjectStore::open(&st.project_dir).and_then(|s| {
                let m = s.read_manifest()?;
                let w = s.verify_wal_chain()?;
                let files = s.collect_all_files()?;
                Ok((m, w, files.len()))
            }) {
                Ok((m, w, file_count)) => {
                    let body = format!(
                        "{{\"project_id\":\"{}\",\"name\":\"{}\",\"schema_version\":{},\"wal_seq\":{},\"wal_head_sha256\":\"{}\",\"file_count\":{}}}",
                        m.project_id, m.name, m.schema_version, w.last_seq, w.head_sha256, file_count
                    );
                    write_http(&mut stream, 200, "OK", "application/json", body.as_bytes());
                }
                Err(e) => write_json_error(&mut stream, 500, "Internal Server Error", &e.to_string()),
            }
        }
        ("POST", "/api/bundle/export") => {
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            match export_bundle(&st.project_dir, false) {
                Ok((bytes, _rep)) => {
                    write_http(&mut stream, 200, "OK", "application/octet-stream", &bytes);
                }
                Err(e) => write_json_error(&mut stream, 500, "Internal Server Error", &e.to_string()),
            }
        }
        ("POST", "/api/bundle/import") => {
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            match import_bundle(&req.body, &st.project_dir, PROJECT_SCHEMA_VERSION, false) {
                Ok(rep) => {
                    let body = format!(
                        "{{\"status\":\"imported\",\"schema_version\":{},\"imported_files\":{},\"total_bytes_written\":{},\"root_sha256\":\"{}\"}}",
                        rep.schema_version, rep.imported_files, rep.total_bytes_written, rep.root_sha256
                    );
                    write_http(&mut stream, 200, "OK", "application/json", body.as_bytes());
                }
                Err(PlatformError::PayloadTooLarge(m)) => {
                    write_json_error(&mut stream, 422, "Unprocessable Entity", &m);
                }
                Err(PlatformError::InvalidPath(m)) | Err(PlatformError::InvalidFormat(m)) => {
                    write_json_error(&mut stream, 400, "Bad Request", &m);
                }
                Err(e) => write_json_error(&mut stream, 422, "Unprocessable Entity", &e.to_string()),
            }
        }
        ("PUT", p) if p.starts_with("/api/files/") => {
            let rel = &p["/api/files/".len()..];
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            match ProjectStore::open(&st.project_dir)
                .and_then(|s| s.write_project_file("local_client", rel, &req.body))
            {
                Ok(rec) => {
                    let body = format!(
                        "{{\"status\":\"ok\",\"seq\":{},\"hash\":\"{}\",\"path\":\"{}\"}}",
                        rec.seq, rec.hash, rec.path
                    );
                    write_http(&mut stream, 200, "OK", "application/json", body.as_bytes());
                }
                Err(PlatformError::InvalidPath(m)) => {
                    write_json_error(&mut stream, 400, "Bad Request", &m);
                }
                Err(e) => write_json_error(&mut stream, 500, "Internal Server Error", &e.to_string()),
            }
        }
        _ => write_json_error(&mut stream, 404, "Not Found", "route not found"),
    }
}

fn handle_ws_loop(stream: &mut TcpStream, st: &DaemonState) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    while !st.shutdown.load(Ordering::Acquire) {
        match read_ws_frame(stream, true) {
            Ok(frame) => {
                match frame.opcode {
                    0x8 => {
                        // Close frame
                        let _ = write_ws_frame(stream, 0x8, &[], None);
                        break;
                    }
                    0x9 => {
                        // Ping -> Pong
                        let _ = write_ws_frame(stream, 0xA, &frame.payload, None);
                    }
                    0x1 => {
                        // Text sync envelope -> echo ack with current WAL sequence
                        let wal_seq = {
                            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
                            ProjectStore::open(&st.project_dir)
                                .and_then(|s| s.verify_wal_chain())
                                .map(|w| w.last_seq)
                                .unwrap_or(0)
                        };
                        let ack = format!(
                            "{{\"type\":\"SYNC_ACK\",\"schema_version\":{},\"wal_seq\":{},\"bytes\":{}}}",
                            PROJECT_SCHEMA_VERSION,
                            wal_seq,
                            frame.payload.len()
                        );
                        if write_ws_frame(stream, 0x1, ack.as_bytes(), None).is_err() {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            Err(_) => break,
        }
    }
}

fn serve_static_file(stream: &mut TcpStream, path: &PathBuf, mime: &str) {
    match fs::read(path) {
        Ok(bytes) => write_http(stream, 200, "OK", mime, &bytes),
        Err(_) => write_json_error(stream, 404, "Not Found", "studio asset missing"),
    }
}

fn write_http(stream: &mut TcpStream, status: u16, reason: &str, content_type: &str, body: &[u8]) {
    let hdr = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(hdr.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn write_json_error(stream: &mut TcpStream, status: u16, reason: &str, msg: &str) {
    let esc = msg.replace('\\', "\\\\").replace('"', "\\\"");
    let body = format!("{{\"error\":\"{esc}\",\"status\":{status}}}");
    write_http(stream, status, reason, "application/json", body.as_bytes());
}
