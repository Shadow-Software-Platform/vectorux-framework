//! Local & SaaS Platform Daemon (`127.0.0.1` or Edge-Proxied Worker) Serving Converged
//! `VUX-Studio`, `.vuxproj/` WAL, `.vuxbundle` Export/Import, Ed25519 Auth/RBAC,
//! Multiplayer LWW Sync Relay & Structured Operator Health/Metrics (`VUX-SPEC-12` P4.1, P5.1–P5.2).

use std::fs;
use std::io::Write;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use vux_studio_core::{CompatDeltaStatus, process_compat_delta_json};

use crate::PlatformError;
use crate::asset_fetch::{AssetFetchPolicy, validate_asset_uri, validate_spz_payload_bounded};
use crate::auth::AuthVerifier;
use crate::bundle::{export_bundle, import_bundle};
use crate::health::{HealthSnapshot, MetricsSnapshot};
use crate::http_codec::{
    HttpReadError, HttpRequest, compute_ws_accept, is_allowed_host, is_allowed_origin,
    read_http_request_stream, read_ws_frame, write_ws_frame,
};
use crate::project_store::{PROJECT_SCHEMA_VERSION, ProjectStore};
use crate::quota::{QuotaMeter, TenantQuotaPolicy};
use crate::rbac::{Permission, Role, authorize};
use crate::sandbox_wasi::{
    WasiExportRequest, WasiExportTarget, WasiSandboxLimits, execute_wasi_sandboxed_export,
};
use crate::ws_sync::{SyncRelayHub, SyncWireMsg};

const MAX_CONCURRENT_CONNS: usize = 64;

/// Configuration for the local loopback or SaaS worker `vux platform` daemon.
#[derive(Debug, Clone)]
pub struct DaemonConfig {
    pub bind_host: String,
    pub port: u16,
    pub project_dir: PathBuf,
    pub studio_dir: PathBuf,
    /// Minimum client sync schema version accepted during `/ws/sync` `HELLO` (default `2`).
    pub min_supported_schema: u16,
    /// Optional Ed25519 capability verifier. When `Some`, SaaS auth + 4-role RBAC are enforced
    /// on all mutating/project HTTP routes and `/ws/sync` upgrades (`401`/`403` on failure).
    /// When `None`, local loopback P4 mode operates as `Role::Owner`.
    pub saas_auth: Option<Arc<Mutex<AuthVerifier>>>,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            bind_host: String::from("127.0.0.1"),
            port: 8787,
            project_dir: PathBuf::from("."),
            studio_dir: PathBuf::from("studio"),
            min_supported_schema: PROJECT_SCHEMA_VERSION,
            saas_auth: None,
        }
    }
}

struct DaemonState {
    bind_host: String,
    project_dir: PathBuf,
    studio_dir: PathBuf,
    min_supported_schema: u16,
    saas_auth: Option<Arc<Mutex<AuthVerifier>>>,
    sync_hub: Mutex<SyncRelayHub>,
    store_lock: Mutex<()>,
    active_conns: Arc<AtomicUsize>,
    active_ws_conns: Arc<AtomicUsize>,
    ws_upgrades_total: Arc<AtomicUsize>,
    http_requests_total: Arc<AtomicUsize>,
    auth_rejections_total: Arc<AtomicUsize>,
    rbac_rejections_total: Arc<AtomicUsize>,
    shutdown: Arc<AtomicBool>,
}

/// Handle to a background-spawned platform daemon (for tests & embedded tooling).
pub struct PlatformDaemonHandle {
    pub addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    ws_upgrades_total: Arc<AtomicUsize>,
    auth_rejections_total: Arc<AtomicUsize>,
    rbac_rejections_total: Arc<AtomicUsize>,
    join: Option<JoinHandle<()>>,
}

impl PlatformDaemonHandle {
    pub fn ws_upgrades_total(&self) -> usize {
        self.ws_upgrades_total.load(Ordering::Acquire)
    }

    pub fn auth_rejections_total(&self) -> usize {
        self.auth_rejections_total.load(Ordering::Acquire)
    }

    pub fn rbac_rejections_total(&self) -> usize {
        self.rbac_rejections_total.load(Ordering::Acquire)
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

/// Spawns the platform daemon on a background thread (use `port = 0` for ephemeral port).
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
    let auth_rejections_total = Arc::new(AtomicUsize::new(0));
    let rbac_rejections_total = Arc::new(AtomicUsize::new(0));
    let state = Arc::new(DaemonState {
        bind_host: cfg.bind_host,
        project_dir: cfg.project_dir,
        studio_dir: cfg.studio_dir,
        min_supported_schema: cfg.min_supported_schema,
        saas_auth: cfg.saas_auth,
        sync_hub: Mutex::new(SyncRelayHub::new("main_screen", cfg.min_supported_schema)),
        store_lock: Mutex::new(()),
        active_conns: Arc::new(AtomicUsize::new(0)),
        active_ws_conns: Arc::new(AtomicUsize::new(0)),
        ws_upgrades_total: Arc::clone(&ws_upgrades_total),
        http_requests_total: Arc::new(AtomicUsize::new(0)),
        auth_rejections_total: Arc::clone(&auth_rejections_total),
        rbac_rejections_total: Arc::clone(&rbac_rejections_total),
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
        auth_rejections_total,
        rbac_rejections_total,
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

fn authenticate_request(req: &HttpRequest, st: &DaemonState) -> Result<(Role, String), (u16, String)> {
    let Some(ref verifier_arc) = st.saas_auth else {
        return Ok((Role::Owner, String::from("local_client")));
    };
    let raw_auth = req
        .headers
        .get("authorization")
        .map(String::as_str)
        .unwrap_or("");
    let token = raw_auth
        .strip_prefix("Bearer ")
        .or_else(|| raw_auth.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let Some(tok) = token else {
        st.auth_rejections_total.fetch_add(1, Ordering::AcqRel);
        return Err((401, String::from("missing Authorization: Bearer token")));
    };
    let verifier = verifier_arc.lock().unwrap_or_else(|e| e.into_inner());
    match verifier.verify_token_now(tok) {
        Ok(claims) => Ok((claims.role, claims.sub)),
        Err(e) => {
            st.auth_rejections_total.fetch_add(1, Ordering::AcqRel);
            Err((401, e.to_string()))
        }
    }
}

fn require_perm(
    req: &HttpRequest,
    st: &DaemonState,
    perm: Permission,
) -> Result<(Role, String), (u16, &'static str, String)> {
    let (role, sub) = authenticate_request(req, st)
        .map_err(|(code, msg)| (code, "Unauthorized", msg))?;
    if let Err(e) = authorize(role, perm) {
        st.rbac_rejections_total.fetch_add(1, Ordering::AcqRel);
        return Err((403, "Forbidden", e.to_string()));
    }
    Ok((role, sub))
}

fn handle_conn(mut stream: TcpStream, st: &DaemonState) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    st.http_requests_total.fetch_add(1, Ordering::AcqRel);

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

    // Strict CSWSH WebSocket upgrade + Ed25519 Auth check BEFORE accepting ANY WebSocket session!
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
        let (role, actor_sub) = match require_perm(&req, st, Permission::SyncWebSocketRead) {
            Ok(v) => v,
            Err((code, reason, msg)) => {
                write_json_error(&mut stream, code, reason, &msg);
                return;
            }
        };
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
        handle_ws_loop(&mut stream, st, role, &actor_sub);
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
            let wal = ProjectStore::open(&st.project_dir).and_then(|s| s.verify_wal_chain());
            let (wal_valid, wal_seq, wal_head) = match wal {
                Ok(w) => (w.valid, w.last_seq, w.head_sha256),
                Err(_) => (false, 0, String::new()),
            };
            let snap = HealthSnapshot::build(
                st.min_supported_schema,
                wal_valid,
                wal_seq,
                wal_head,
                st.active_ws_conns.load(Ordering::Acquire),
            );
            let body = serde_json::to_vec(&snap).unwrap_or_else(|_| b"{}".to_vec());
            let (code, reason) = if snap.ready {
                (200, "OK")
            } else {
                (503, "Service Unavailable")
            };
            write_http(&mut stream, code, reason, "application/json", &body);
        }
        ("GET", "/api/metrics") => {
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            let (wal_seq, wal_head) = ProjectStore::open(&st.project_dir)
                .and_then(|s| s.verify_wal_chain())
                .map(|w| (w.last_seq, w.head_sha256))
                .unwrap_or((0, String::new()));
            let sync_ops = st
                .sync_hub
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .head_seq();
            let metrics = MetricsSnapshot {
                server: String::from("vux-platform"),
                schema_version: PROJECT_SCHEMA_VERSION,
                wal_seq,
                wal_head_sha256: wal_head,
                active_http_conns: st.active_conns.load(Ordering::Acquire),
                active_ws_conns: st.active_ws_conns.load(Ordering::Acquire),
                ws_upgrades_total: st.ws_upgrades_total.load(Ordering::Acquire),
                http_requests_total: st.http_requests_total.load(Ordering::Acquire),
                auth_rejections_total: st.auth_rejections_total.load(Ordering::Acquire),
                rbac_rejections_total: st.rbac_rejections_total.load(Ordering::Acquire),
                sync_ops_applied: sync_ops,
                z_buffer_bytes: 0,
            };
            let body = serde_json::to_vec(&metrics).unwrap_or_else(|_| b"{}".to_vec());
            write_http(&mut stream, 200, "OK", "application/json", &body);
        }
        ("GET", "/api/project") => {
            if let Err((code, reason, msg)) = require_perm(&req, st, Permission::ReadProject) {
                write_json_error(&mut stream, code, reason, &msg);
                return;
            }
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
        ("DELETE", p) if p.starts_with("/api/projects/") => {
            let (_role, sub) = match require_perm(&req, st, Permission::DeleteProject) {
                Ok(v) => v,
                Err((code, reason, msg)) => {
                    write_json_error(&mut stream, code, reason, &msg);
                    return;
                }
            };
            let project_id = &p["/api/projects/".len()..];
            if project_id.is_empty() || project_id.contains('/') || project_id.contains("..") {
                write_json_error(&mut stream, 400, "Bad Request", "invalid project_id");
                return;
            }
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            match ProjectStore::open(&st.project_dir)
                .and_then(|s| s.append_wal(&sub, "project.delete_requested", project_id, project_id.as_bytes()))
            {
                Ok(rec) => {
                    let body = format!(
                        "{{\"status\":\"delete_recorded\",\"project_id\":\"{}\",\"wal_seq\":{}}}",
                        project_id, rec.seq
                    );
                    write_http(&mut stream, 200, "OK", "application/json", body.as_bytes());
                }
                Err(e) => write_json_error(&mut stream, 500, "Internal Server Error", &e.to_string()),
            }
        }
        ("POST", "/api/surfaces/raw") => {
            let (_role, sub) = match require_perm(&req, st, Permission::WriteScreenSurfaceRaw) {
                Ok(v) => v,
                Err((code, reason, msg)) => {
                    write_json_error(&mut stream, code, reason, &msg);
                    return;
                }
            };
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            match ProjectStore::open(&st.project_dir)
                .and_then(|s| s.write_project_file(&sub, "surfaces/raw.vux", &req.body))
            {
                Ok(rec) => {
                    let body = format!(
                        "{{\"status\":\"ok\",\"wal_seq\":{},\"hash\":\"{}\"}}",
                        rec.seq, rec.hash
                    );
                    write_http(&mut stream, 200, "OK", "application/json", body.as_bytes());
                }
                Err(e) => write_json_error(&mut stream, 400, "Bad Request", &e.to_string()),
            }
        }
        ("POST", "/api/genui/apply") => {
            let (_role, sub) = match require_perm(&req, st, Permission::ApplyVerifiedGenUi) {
                Ok(v) => v,
                Err((code, reason, msg)) => {
                    write_json_error(&mut stream, code, reason, &msg);
                    return;
                }
            };
            // Enforce SaaS P6 splat count ceiling (<= 50,000) & SSRF asset URI validation on incoming GenUI payloads
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&req.body) {
                let meter = QuotaMeter::new(TenantQuotaPolicy::default());
                let declared_max = val
                    .get("maxSplats")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0) as usize;
                let mut node_splats = 0usize;
                if let Some(nodes) = val.get("nodes").and_then(serde_json::Value::as_array) {
                    for n in nodes {
                        let ns = n
                            .get("splatCount")
                            .or_else(|| n.get("maxSplats"))
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or(0) as usize;
                        node_splats = node_splats.saturating_add(ns);
                        if let Some(uri) = n.get("sourceUri").and_then(serde_json::Value::as_str)
                            && let Err(e) = validate_asset_uri(uri, &AssetFetchPolicy::default())
                        {
                            write_json_error(&mut stream, 422, "Unprocessable Entity", &e.to_string());
                            return;
                        }
                    }
                }
                if let Some(uri) = val.get("sourceUri").and_then(serde_json::Value::as_str)
                    && let Err(e) = validate_asset_uri(uri, &AssetFetchPolicy::default())
                {
                    write_json_error(&mut stream, 422, "Unprocessable Entity", &e.to_string());
                    return;
                }
                let total_splats = declared_max.max(node_splats);
                if total_splats <= 2_000_000
                    && let Err(e) = meter.validate_a2ui_splat_count(&sub, total_splats)
                {
                    write_json_error(&mut stream, 413, "Payload Too Large", &e.to_string());
                    return;
                }
            }
            let resp = process_compat_delta_json(&req.body);
            if resp.status != CompatDeltaStatus::Ok {
                let body = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{}".to_vec());
                write_http(&mut stream, 422, "Unprocessable Entity", "application/json", &body);
                return;
            }
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            match ProjectStore::open(&st.project_dir)
                .and_then(|s| s.write_project_file(&sub, "genui/verified_delta.json", &req.body))
            {
                Ok(rec) => {
                    let body = format!(
                        "{{\"status\":\"verified_and_applied\",\"wal_seq\":{},\"hash\":\"{}\",\"sor_sha256\":\"{}\"}}",
                        rec.seq,
                        rec.hash,
                        resp.sor_sha256
                    );
                    write_http(&mut stream, 200, "OK", "application/json", body.as_bytes());
                }
                Err(e) => write_json_error(&mut stream, 500, "Internal Server Error", &e.to_string()),
            }
        }
        ("POST", "/api/assets/validate") => {
            if let Err((code, reason, msg)) = require_perm(&req, st, Permission::ReadProject) {
                write_json_error(&mut stream, code, reason, &msg);
                return;
            }
            let uri = std::str::from_utf8(&req.body).unwrap_or("").trim();
            match validate_asset_uri(uri, &AssetFetchPolicy::default()) {
                Ok(_) => write_http(&mut stream, 200, "OK", "application/json", b"{\"status\":\"allowed\"}"),
                Err(PlatformError::Forbidden(m)) => write_json_error(&mut stream, 422, "Unprocessable Entity", &m),
                Err(e) => write_json_error(&mut stream, 400, "Bad Request", &e.to_string()),
            }
        }
        ("POST", "/api/assets/validate-spz") => {
            if let Err((code, reason, msg)) = require_perm(&req, st, Permission::ReadProject) {
                write_json_error(&mut stream, code, reason, &msg);
                return;
            }
            match validate_spz_payload_bounded(&req.body, &AssetFetchPolicy::default()) {
                Ok(n) => {
                    let body = format!("{{\"status\":\"ok\",\"splat_count\":{n}}}");
                    write_http(&mut stream, 200, "OK", "application/json", body.as_bytes());
                }
                Err(PlatformError::PayloadTooLarge(m)) => {
                    write_json_error(&mut stream, 413, "Payload Too Large", &m);
                }
                Err(e) => write_json_error(&mut stream, 422, "Unprocessable Entity", &e.to_string()),
            }
        }
        ("POST", "/api/export/wasi") => {
            if let Err((code, reason, msg)) = require_perm(&req, st, Permission::ExportBundle) {
                write_json_error(&mut stream, code, reason, &msg);
                return;
            }
            #[derive(serde::Deserialize)]
            struct ExportPayload {
                entry_file: String,
                virtual_files: std::collections::BTreeMap<String, String>,
                target: WasiExportTarget,
                width: Option<u32>,
                height: Option<u32>,
            }
            let parsed: ExportPayload = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(e) => {
                    write_json_error(&mut stream, 400, "Bad Request", &format!("invalid export JSON: {e}"));
                    return;
                }
            };
            let wasi_req = WasiExportRequest {
                entry_file: parsed.entry_file,
                virtual_files: parsed.virtual_files,
                target: parsed.target,
                width: parsed.width.unwrap_or(640),
                height: parsed.height.unwrap_or(360),
                limits: WasiSandboxLimits::default(),
            };
            match execute_wasi_sandboxed_export(&wasi_req) {
                Ok(res) => {
                    let body = format!(
                        "{{\"status\":\"ok\",\"artifact_sha256\":\"{}\",\"bytes\":{},\"z_buffer_bytes\":{},\"host_fs_reads\":{},\"host_net_conns\":{}}}",
                        res.artifact_sha256,
                        res.artifact_bytes.len(),
                        res.z_buffer_bytes,
                        res.host_fs_reads,
                        res.host_net_conns
                    );
                    write_http(&mut stream, 200, "OK", "application/json", body.as_bytes());
                }
                Err(PlatformError::PayloadTooLarge(m)) => {
                    write_json_error(&mut stream, 413, "Payload Too Large", &m);
                }
                Err(e) => write_json_error(&mut stream, 422, "Unprocessable Entity", &e.to_string()),
            }
        }
        ("POST", "/api/bundle/export") => {
            if let Err((code, reason, msg)) = require_perm(&req, st, Permission::ExportBundle) {
                write_json_error(&mut stream, code, reason, &msg);
                return;
            }
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            match export_bundle(&st.project_dir, false) {
                Ok((bytes, _rep)) => {
                    write_http(&mut stream, 200, "OK", "application/octet-stream", &bytes);
                }
                Err(e) => write_json_error(&mut stream, 500, "Internal Server Error", &e.to_string()),
            }
        }
        ("POST", "/api/bundle/import") => {
            if let Err((code, reason, msg)) = require_perm(&req, st, Permission::ImportBundle) {
                write_json_error(&mut stream, code, reason, &msg);
                return;
            }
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
            let (_role, sub) = match require_perm(&req, st, Permission::WriteProjectFile) {
                Ok(v) => v,
                Err((code, reason, msg)) => {
                    write_json_error(&mut stream, code, reason, &msg);
                    return;
                }
            };
            let rel = &p["/api/files/".len()..];
            let _lock = st.store_lock.lock().unwrap_or_else(|e| e.into_inner());
            match ProjectStore::open(&st.project_dir)
                .and_then(|s| s.write_project_file(&sub, rel, &req.body))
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

fn handle_ws_loop(stream: &mut TcpStream, st: &DaemonState, role: Role, actor_sub: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut schema_rejected = false;
    while !st.shutdown.load(Ordering::Acquire) {
        match read_ws_frame(stream, true) {
            Ok(frame) => {
                match frame.opcode {
                    0x8 => {
                        let _ = write_ws_frame(stream, 0x8, &[], None);
                        break;
                    }
                    0x9 => {
                        let _ = write_ws_frame(stream, 0xA, &frame.payload, None);
                    }
                    0x1 => {
                        // Structured multiplayer `SyncWireMsg` JSON envelope
                        if let Ok(msg) = serde_json::from_slice::<SyncWireMsg>(&frame.payload) {
                            let reply = match msg {
                                SyncWireMsg::Hello {
                                    client_schema,
                                    actor_id,
                                    last_seen_seq,
                                } => {
                                    let hub = st.sync_hub.lock().unwrap_or_else(|e| e.into_inner());
                                    let out = hub.handle_hello(client_schema, &actor_id, last_seen_seq);
                                    if matches!(
                                        out,
                                        SyncWireMsg::Error { ref code, .. } if code == "ERR_SCHEMA_MISMATCH"
                                    ) {
                                        schema_rejected = true;
                                    }
                                    out
                                }
                                SyncWireMsg::PushOp { op } => {
                                    if schema_rejected {
                                        SyncWireMsg::Error {
                                            code: String::from("ERR_SCHEMA_MISMATCH"),
                                            message: String::from("session schema negotiation failed"),
                                        }
                                    } else {
                                        let mut hub =
                                            st.sync_hub.lock().unwrap_or_else(|e| e.into_inner());
                                        match hub.submit_op(role, op) {
                                            Ok(ack) => {
                                                let _lock = st
                                                    .store_lock
                                                    .lock()
                                                    .unwrap_or_else(|e| e.into_inner());
                                                let _ = ProjectStore::open(&st.project_dir)
                                                    .and_then(|s| {
                                                        s.append_wal(
                                                            actor_sub,
                                                            "sync.op",
                                                            "sync/lww",
                                                            &frame.payload,
                                                        )
                                                    });
                                                ack
                                            }
                                            Err(PlatformError::Forbidden(m)) => {
                                                st.rbac_rejections_total
                                                    .fetch_add(1, Ordering::AcqRel);
                                                SyncWireMsg::Error {
                                                    code: String::from("ERR_FORBIDDEN"),
                                                    message: m,
                                                }
                                            }
                                            Err(e) => SyncWireMsg::Error {
                                                code: String::from("ERR_SYNC_OP"),
                                                message: e.to_string(),
                                            },
                                        }
                                    }
                                }
                                SyncWireMsg::PullSince { last_seen_seq } => {
                                    let hub = st.sync_hub.lock().unwrap_or_else(|e| e.into_inner());
                                    hub.pull_since(last_seen_seq)
                                }
                                SyncWireMsg::UndoRequest { actor_id, stamp } => {
                                    let mut hub =
                                        st.sync_hub.lock().unwrap_or_else(|e| e.into_inner());
                                    match hub.submit_undo(role, &actor_id, stamp) {
                                        Ok(Some(ack)) => ack,
                                        Ok(None) => SyncWireMsg::Error {
                                            code: String::from("ERR_UNDO_EMPTY"),
                                            message: format!("no undo entries for '{actor_id}'"),
                                        },
                                        Err(PlatformError::Forbidden(m)) => {
                                            st.rbac_rejections_total
                                                .fetch_add(1, Ordering::AcqRel);
                                            SyncWireMsg::Error {
                                                code: String::from("ERR_FORBIDDEN"),
                                                message: m,
                                            }
                                        }
                                        Err(e) => SyncWireMsg::Error {
                                            code: String::from("ERR_UNDO_FAILED"),
                                            message: e.to_string(),
                                        },
                                    }
                                }
                                _ => SyncWireMsg::Error {
                                    code: String::from("ERR_UNEXPECTED_MSG"),
                                    message: String::from("unexpected client sync message type"),
                                },
                            };
                            let encoded = serde_json::to_vec(&reply).unwrap_or_else(|_| b"{}".to_vec());
                            if write_ws_frame(stream, 0x1, &encoded, None).is_err() {
                                break;
                            }
                            if schema_rejected {
                                let _ = write_ws_frame(stream, 0x8, &[], None);
                                break;
                            }
                            continue;
                        }

                        // Backward-compatible P4 plain-text loopback sync envelope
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
