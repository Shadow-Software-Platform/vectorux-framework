//! Empirical & Adversarial Verification Suite for `VUX-SPEC-12` Phase `P4` (`vux-platform`).
//!
//! Verifies:
//! 1. `.vuxproj/` SHA-256 hash-chained WAL + crash recovery (`SIGKILL` `.vuxtmp` + truncated tail
//!    record recovered in `< 50 ms` with `0` data corruption).
//! 2. `.vuxbundle` export -> import round-trip matching `100%` of file SHA-256 digests + `diff_bundles`.
//! 3. Mandatory Negative Control #1: crafted zip-slip (`../../etc/passwd`) `.vuxbundle` AND
//!    `100 MiB` gzip decompression bomb (`> 64 MiB` cap) rejected (`400`/`422`) writing `0` bytes to disk.
//! 4. Mandatory Negative Control #2: live `vux-platform` loopback daemon rejects `Host: evil.example`
//!    (`403`), duplicate `Content-Length` (`400`), and CSWSH `Upgrade: websocket` with mismatched
//!    `Origin: https://evil.example` (`403`, `0` WS upgrades), while accepting legitimate loopback
//!    chunked HTTP & RFC 6455 WebSocket sync.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use vux_math::sha256;
use vux_platform::project_store::sha256_hex;
use vux_platform::{
    BUNDLE_MAGIC, BUNDLE_SCHEMA_VERSION, DaemonConfig, PROJECT_SCHEMA_VERSION, PlatformError,
    ProjectStore, diff_bundles, export_bundle, import_bundle, read_ws_frame, spawn_platform_daemon,
    write_ws_frame,
};
use vux_splat::gzip::compress_gzip;

fn temp_test_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("vux_p4_{tag}_{}_{}", std::process::id(), nanos));
    fs::create_dir_all(&dir).expect("mkdir temp");
    dir
}

fn send_raw_http(addr: std::net::SocketAddr, raw: &[u8]) -> String {
    let mut s = TcpStream::connect(addr).expect("connect daemon");
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(3)));
    s.write_all(raw).expect("write http");
    let _ = s.flush();
    let mut resp = Vec::new();
    let _ = s.read_to_end(&mut resp);
    String::from_utf8_lossy(&resp).to_string()
}

fn build_crafted_zip_slip_bundle() -> Vec<u8> {
    let bad_path = "../../etc/passwd";
    let data = b"root:x:0:0:pwned";
    let file_sha = sha256(data);

    let mut raw = Vec::new();
    raw.extend_from_slice(BUNDLE_MAGIC);
    raw.extend_from_slice(&BUNDLE_SCHEMA_VERSION.to_le_bytes());
    raw.extend_from_slice(&0u16.to_le_bytes());
    raw.extend_from_slice(&1u32.to_le_bytes());
    raw.extend_from_slice(&(bad_path.len() as u32).to_le_bytes());
    raw.extend_from_slice(bad_path.as_bytes());
    raw.extend_from_slice(&(data.len() as u64).to_le_bytes());
    raw.extend_from_slice(&file_sha);
    raw.extend_from_slice(data);

    let mut root_in = Vec::new();
    root_in.extend_from_slice(&(bad_path.len() as u32).to_le_bytes());
    root_in.extend_from_slice(bad_path.as_bytes());
    root_in.extend_from_slice(&(data.len() as u64).to_le_bytes());
    root_in.extend_from_slice(&file_sha);
    raw.extend_from_slice(&sha256(&root_in));

    compress_gzip(&raw).expect("compress crafted zip-slip bundle")
}

fn build_100mib_gzip_bomb() -> Vec<u8> {
    // 100 MiB of zeros compresses to ~100 KiB via RFC 1951 deflate, well above MAX_BUNDLE_UNCOMPRESSED_BYTES (64 MiB)!
    let zeros = vec![0u8; 100 * 1024 * 1024];
    compress_gzip(&zeros).expect("compress 100 MiB gzip bomb")
}

#[test]
fn p4_wal_crash_recovery_under_50ms_and_zero_data_corruption() {
    let dir = temp_test_dir("wal_crash");
    let store = ProjectStore::init(&dir, "crash_proj", "Crash Recovery Test").expect("init");
    let r2 = store
        .write_project_file("alice", "screens/main.vuxdsl", b"screen main { button ok \"Go\" }")
        .expect("write 1");
    let r3 = store
        .write_project_file("alice", "tokens/theme.json", b"{\"primary\":\"oklch(0.7 0.15 240)\"}")
        .expect("write 2");
    assert_eq!(r2.seq, 2);
    assert_eq!(r3.seq, 3);

    // Simulate SIGKILL mid-write: drop orphaned .vuxtmp file + append truncated partial JSON tail to WAL!
    let orphan_tmp = store.files_dir().join("screens").join("main.vuxdsl.vuxtmp");
    fs::write(&orphan_tmp, b"PARTIAL_UNFLUSHED_CRASH_BYTES").expect("write orphan tmp");
    {
        let mut wf = OpenOptions::new()
            .append(true)
            .open(store.wal_path())
            .expect("open wal");
        wf.write_all(b"{\"seq\":4,\"prev_hash\":\"partial_trunc_no_newline")
            .expect("append truncated tail");
    }

    // Strict verify_wal_chain MUST detect the truncated tail before recovery
    assert!(store.verify_wal_chain().is_err());

    // Recover from crash and assert < 50 ms & exact seq #3 restoration
    let t0 = Instant::now();
    let rec = store.recover_from_crash().expect("recover from crash");
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(
        elapsed_ms < 50.0,
        "WAL crash recovery took {elapsed_ms:.2} ms (limit < 50.0 ms)"
    );
    assert_eq!(rec.recovered_seq, 3);
    assert_eq!(rec.head_sha256, r3.hash);
    assert_eq!(rec.cleaned_tmp_files, 1);
    assert!(rec.truncated_tail_bytes > 0);
    assert!(!orphan_tmp.exists());

    // Post-recovery WAL chain and persisted project files must be 100% intact
    let ver = store.verify_wal_chain().expect("verify after recovery");
    assert!(ver.valid);
    assert_eq!(ver.last_seq, 3);
    assert_eq!(
        store.read_project_file("screens/main.vuxdsl").expect("read intact"),
        b"screen main { button ok \"Go\" }"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p4_vuxbundle_roundtrip_100pct_sha256_and_diff() {
    let src_dir = temp_test_dir("bundle_src");
    let dst_dir = temp_test_dir("bundle_dst");

    let store = ProjectStore::init(&src_dir, "roundtrip", "Bundle Roundtrip").expect("init");
    store
        .write_project_file("bob", "app.vuxdsl", b"screen home { text h1 \"Hello VectorUX\" }")
        .expect("w1");
    store
        .write_project_file("bob", "screens/sub.vux", b"{\"schema_version\":2}")
        .expect("w2");

    let (bundle1, rep1) = export_bundle(&src_dir, false).expect("export bundle 1");
    let (bundle1_repeat, rep1_repeat) = export_bundle(&src_dir, false).expect("export repeat");
    assert_eq!(rep1.root_sha256, rep1_repeat.root_sha256);
    assert_eq!(bundle1, bundle1_repeat, ".vuxbundle export MUST be deterministic");

    let imp = import_bundle(&bundle1, &dst_dir, PROJECT_SCHEMA_VERSION, false).expect("import");
    assert_eq!(imp.imported_files, 2);
    assert_eq!(imp.root_sha256, rep1.root_sha256);

    let dst_store = ProjectStore::open(&dst_dir).expect("open dst");
    let src_files = store.collect_all_files().expect("src files");
    let dst_files = dst_store.collect_all_files().expect("dst files");
    assert_eq!(src_files.len(), dst_files.len());
    for (k, v) in &src_files {
        assert_eq!(
            sha256_hex(v),
            sha256_hex(dst_files.get(k).expect("file present")),
            "SHA-256 mismatch on '{k}'"
        );
    }

    // Mutate one file and verify deterministic diff_bundles
    store
        .write_project_file("bob", "app.vuxdsl", b"screen home { text h1 \"Updated\" }")
        .expect("modify");
    store
        .write_project_file("bob", "extra.json", b"{}")
        .expect("add");
    let (bundle2, _) = export_bundle(&src_dir, false).expect("export bundle 2");
    let diff = diff_bundles(&bundle1, &bundle2).expect("diff");
    assert_eq!(diff.added, vec![String::from("extra.json")]);
    assert_eq!(diff.modified, vec![String::from("app.vuxdsl")]);
    assert_eq!(diff.unchanged, vec![String::from("screens/sub.vux")]);
    assert!(diff.removed.is_empty());

    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}

#[test]
fn p4_negative_control_zip_slip_and_100mib_bomb_rejected_zero_bytes_written() {
    let dest_zip = temp_test_dir("neg_zipslip");
    let dest_bomb = temp_test_dir("neg_bomb");

    // 1. Crafted ../../etc/passwd zip-slip bundle -> rejected, 0 bytes written
    let zip_slip_bytes = build_crafted_zip_slip_bundle();
    let err_zip = import_bundle(&zip_slip_bytes, &dest_zip, PROJECT_SCHEMA_VERSION, false)
        .expect_err("zip-slip bundle MUST be rejected");
    assert!(
        matches!(err_zip, PlatformError::InvalidPath(_)),
        "expected InvalidPath, got {err_zip:?}"
    );
    assert!(
        fs::read_dir(&dest_zip).expect("read_dir").next().is_none(),
        "zip-slip rejection MUST write 0 bytes to disk"
    );

    // 2. Crafted 100 MiB gzip bomb -> rejected, 0 bytes written
    let bomb_bytes = build_100mib_gzip_bomb();
    let err_bomb = import_bundle(&bomb_bytes, &dest_bomb, PROJECT_SCHEMA_VERSION, false)
        .expect_err("100 MiB decompression bomb MUST be rejected");
    assert!(
        matches!(
            err_bomb,
            PlatformError::PayloadTooLarge(_) | PlatformError::InvalidFormat(_)
        ),
        "expected PayloadTooLarge/InvalidFormat, got {err_bomb:?}"
    );
    assert!(
        fs::read_dir(&dest_bomb).expect("read_dir").next().is_none(),
        "bomb rejection MUST write 0 bytes to disk"
    );

    let _ = fs::remove_dir_all(&dest_zip);
    let _ = fs::remove_dir_all(&dest_bomb);
}

#[test]
fn p4_negative_control_http_host_duplicate_cl_cswsh_and_live_daemon_parity() {
    let proj_dir = temp_test_dir("daemon_live");
    let mut handle = spawn_platform_daemon(DaemonConfig {
        bind_host: String::from("127.0.0.1"),
        port: 0,
        project_dir: proj_dir.clone(),
        studio_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("studio"),
        ..DaemonConfig::default()
    })
    .expect("spawn daemon");
    let addr = handle.addr;

    // 1. Negative Control: Non-loopback Host: evil.example -> 403 Forbidden
    let resp_host = send_raw_http(
        addr,
        b"GET /api/health HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n",
    );
    assert!(
        resp_host.starts_with("HTTP/1.1 403"),
        "expected 403 for Host: evil.example, got: {resp_host}"
    );

    // 2. Negative Control: Duplicate Content-Length -> 400 Bad Request
    let resp_dup_cl = send_raw_http(
        addr,
        format!(
            "POST /api/bundle/import HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 4\r\nContent-Length: 4\r\n\r\ntest",
            addr.port()
        )
        .as_bytes(),
    );
    assert!(
        resp_dup_cl.starts_with("HTTP/1.1 400"),
        "expected 400 for duplicate Content-Length, got: {resp_dup_cl}"
    );

    // 3. Negative Control: CSWSH WebSocket Upgrade with mismatched Origin: https://evil.example -> 403 & 0 WS upgrades!
    let resp_cswsh = send_raw_http(
        addr,
        format!(
            "GET /ws/sync HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nOrigin: https://evil.example\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
            addr.port()
        )
        .as_bytes(),
    );
    assert!(
        resp_cswsh.starts_with("HTTP/1.1 403"),
        "expected 403 for CSWSH Origin, got: {resp_cswsh}"
    );
    assert_eq!(
        handle.ws_upgrades_total(),
        0,
        "CSWSH MUST result in 0 WS upgrades"
    );

    // 4. Negative Control over HTTP: Zip-slip .vuxbundle POST -> 400 Bad Request & 0 files imported
    let zip_slip = build_crafted_zip_slip_bundle();
    let mut zip_req = format!(
        "POST /api/bundle/import HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: {}\r\n\r\n",
        addr.port(),
        zip_slip.len()
    )
    .into_bytes();
    zip_req.extend_from_slice(&zip_slip);
    let resp_zip = send_raw_http(addr, &zip_req);
    assert!(
        resp_zip.starts_with("HTTP/1.1 400") || resp_zip.starts_with("HTTP/1.1 422"),
        "expected 400/422 for zip-slip HTTP import, got: {resp_zip}"
    );

    // 5. Positive control: Chunked HTTP PUT file + /api/health + legitimate loopback WebSocket sync!
    let chunk_body = "1b\r\nscreen s { text t \"chunk\" }\r\n0\r\n\r\n";
    let resp_chunk = send_raw_http(
        addr,
        format!(
            "PUT /api/files/chunked.vuxdsl HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nTransfer-Encoding: chunked\r\n\r\n{chunk_body}",
            addr.port()
        )
        .as_bytes(),
    );
    assert!(
        resp_chunk.starts_with("HTTP/1.1 200"),
        "chunked PUT failed: {resp_chunk}"
    );

    let resp_health = send_raw_http(
        addr,
        format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", addr.port()).as_bytes(),
    );
    assert!(resp_health.starts_with("HTTP/1.1 200") && resp_health.contains("\"wal_seq\":2"));

    // Legitimate loopback RFC 6455 WebSocket upgrade + masked frame exchange
    let mut ws = TcpStream::connect(addr).expect("ws connect");
    let _ = ws.set_read_timeout(Some(Duration::from_secs(3)));
    let ws_req = format!(
        "GET /ws/sync HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nOrigin: http://127.0.0.1:{}\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        addr.port(),
        addr.port()
    );
    ws.write_all(ws_req.as_bytes()).expect("ws req");
    let mut hdr_buf = [0u8; 512];
    let n = ws.read(&mut hdr_buf).expect("ws handshake resp");
    let hdr_txt = String::from_utf8_lossy(&hdr_buf[..n]);
    assert!(
        hdr_txt.starts_with("HTTP/1.1 101")
            && hdr_txt.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
        "RFC 6455 accept mismatch: {hdr_txt}"
    );
    write_ws_frame(&mut ws, 0x1, b"{\"type\":\"HELLO\",\"schema\":2}", Some([1, 2, 3, 4]))
        .expect("send ws frame");
    let ack = read_ws_frame(&mut ws, false).expect("read ws ack");
    let ack_txt = String::from_utf8_lossy(&ack.payload);
    assert!(ack_txt.contains("SYNC_ACK") && ack_txt.contains("\"wal_seq\":2"));
    let _ = write_ws_frame(&mut ws, 0x8, &[], Some([5, 6, 7, 8]));
    assert_eq!(handle.ws_upgrades_total(), 1);

    handle.stop();
    let _ = fs::remove_dir_all(&proj_dir);
}
