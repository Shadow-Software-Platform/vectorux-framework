//! `VUX-SPEC-12` Phase `P6` Automated Red-Team Security, Sandbox & Quota Verification Suite.
//!
//! Verifies all mandatory `P6` gates & negative controls (`R-04`..`R-07`):
//! - Worker lease expiry simulation (mid-job worker death) -> reaper re-queues up to `3` attempts
//!   and transitions poisoned job to `DeadLetter` within `<= 2 * lease_ttl_ms` with `0` orphaned sandboxes.
//! - Per-tenant quota accounting (`concurrent`, `daily`, `storage`, `2DGS iters <= 256`, `w/h <= 1024`,
//!   `viz3d <= 50,000`).
//! - WASI Preview 2 zero-capability export (`Svg`, `Png`, `DslVmJunit`, `z_buffer_bytes == 0`,
//!   `host_fs_reads == 0`, `host_net_conns == 0`) & Firecracker zero-NIC immutable SquashFS validation.
//! - Mandatory Negative Controls (ALL 4 MUST fail deterministically `400`/`422`/`413` within `< 100 ms`
//!   with `0` host file/network leakage):
//!   (a) `.spz` gzip decompression bomb (`> 64 MiB` expansion)
//!   (b) cyclic `.vuxdsl` `import "a.vuxdsl"` <-> `import "b.vuxdsl"`
//!   (c) `50,001`-splat A2UI payload
//!   (d) `file:///etc/passwd` & `http://169.254.169.254/latest/meta-data/` SSRF URLs in `vux-platform` & `vux-genui::a2ui`.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use vux_genui::a2ui::validate_splat_source_uri;
use vux_platform::{
    AssetFetchPolicy, DaemonConfig, ExportJobKind, JobState, MAX_JOB_ATTEMPTS, MicroVmConfig,
    MicroVmWarmPool, PlatformError, QuotaMeter, TenantQuotaPolicy, WasiExportRequest,
    WasiExportTarget, WasiSandboxLimits, WorkerPool, execute_wasi_sandboxed_export,
    now_epoch_secs, spawn_platform_daemon, validate_asset_uri, validate_spz_payload_bounded,
};
use vux_splat::gzip::compress_gzip;

fn temp_test_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "vux_p6_{tag}_{}_{}",
        std::process::id(),
        now_epoch_secs()
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).expect("create temp test dir");
    p
}

fn send_http(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    body: &[u8],
) -> (u16, String, Duration) {
    let t0 = Instant::now();
    let mut s = TcpStream::connect(addr).expect("connect daemon");
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let hdr = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        addr.port(),
        body.len()
    );
    s.write_all(hdr.as_bytes()).expect("write hdr");
    s.write_all(body).expect("write body");
    s.flush().expect("flush");
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let elapsed = t0.elapsed();
    let txt = String::from_utf8_lossy(&out).into_owned();
    let status = txt
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    (status, txt, elapsed)
}

#[test]
fn p6_lease_expiry_simulation_requeues_3_attempts_and_dead_letters_with_zero_orphaned_sandboxes() {
    let lease_ttl_ms = 500u64;
    let meter = QuotaMeter::new(TenantQuotaPolicy::default());
    let mut pool = WorkerPool::new(32, lease_ttl_ms, meter);

    let job_id = pool
        .enqueue("tenant_a", ExportJobKind::WasiPng, 2048, 1_000)
        .expect("enqueue job");
    assert_eq!(pool.quota().usage_for("tenant_a").active_jobs, 1);

    // Attempt 1: Worker 1 leases job and crashes mid-job (never calls complete_job)
    let j1 = pool.lease_next("worker_1", 1_010).expect("lease 1");
    assert_eq!(j1.attempts, 1);
    assert_eq!(pool.active_sandbox_count(), 1);

    // Reap at t = 1_010 + lease_ttl_ms (within <= 2 * lease_ttl_ms) -> re-queued!
    let r1 = pool.reap_expired_leases(1_010 + lease_ttl_ms);
    assert_eq!(r1.requeued_jobs, vec![job_id]);
    assert!(r1.dead_lettered_jobs.is_empty());
    assert_eq!(r1.sandboxes_reaped, 1);
    assert_eq!(r1.remaining_orphaned_sandboxes, 0);
    assert_eq!(pool.active_sandbox_count(), 0);

    // Attempt 2: Worker 2 leases job and crashes mid-job
    let j2 = pool.lease_next("worker_2", 1_520).expect("lease 2");
    assert_eq!(j2.attempts, 2);
    let r2 = pool.reap_expired_leases(1_520 + lease_ttl_ms);
    assert_eq!(r2.requeued_jobs, vec![job_id]);
    assert_eq!(r2.remaining_orphaned_sandboxes, 0);
    assert_eq!(pool.active_sandbox_count(), 0);

    // Attempt 3 (MAX_JOB_ATTEMPTS = 3): Worker 3 crashes -> transitions to DeadLetter within <= 2 * lease_ttl_ms!
    let j3 = pool.lease_next("worker_3", 2_030).expect("lease 3");
    assert_eq!(j3.attempts, MAX_JOB_ATTEMPTS);
    let reap_ts = 2_030 + lease_ttl_ms + 50; // strictly <= 2 * lease_ttl_ms after lease start
    assert!(reap_ts - 2_030 <= 2 * lease_ttl_ms);
    let r3 = pool.reap_expired_leases(reap_ts);
    assert!(r3.requeued_jobs.is_empty());
    assert_eq!(r3.dead_lettered_jobs, vec![job_id]);
    assert_eq!(r3.sandboxes_reaped, 1);
    assert_eq!(r3.remaining_orphaned_sandboxes, 0);
    assert_eq!(pool.active_sandbox_count(), 0);
    assert_eq!(pool.queued_len(), 0);
    // Tenant's concurrent job slot MUST be released on DeadLetter!
    assert_eq!(pool.quota().usage_for("tenant_a").active_jobs, 0);

    let final_job = pool.get_job(job_id).expect("job exists");
    assert!(
        matches!(
            final_job.state,
            JobState::DeadLetter { attempts: 3, .. }
        ),
        "expected DeadLetter after 3 failed leases, got {:?}",
        final_job.state
    );
}

#[test]
fn p6_quota_accounting_wasi_sandbox_and_firecracker_zero_nic_invariants() {
    // 1. Per-tenant quota & R-05 compute caps
    let mut meter = QuotaMeter::new(TenantQuotaPolicy {
        max_concurrent_jobs: 2,
        max_daily_exports: 3,
        max_storage_bytes: 1024,
        ..TenantQuotaPolicy::default()
    });
    meter.try_acquire_export_slot("t1").unwrap();
    meter.try_acquire_export_slot("t1").unwrap();
    assert!(matches!(
        meter.try_acquire_export_slot("t1"),
        Err(PlatformError::QuotaExceeded(_))
    ));
    meter.release_export_slot("t1");
    meter.try_acquire_export_slot("t1").unwrap(); // daily=3
    meter.release_export_slot("t1");
    assert!(matches!(
        meter.try_acquire_export_slot("t1"),
        Err(PlatformError::QuotaExceeded(_))
    )); // daily budget exhausted
    assert!(matches!(
        meter.try_reserve_storage("t1", 2048),
        Err(PlatformError::QuotaExceeded(_))
    ));
    assert!(meter.validate_2dgs_params("t1", 256, 1024, 1024).is_ok());
    assert!(matches!(
        meter.validate_2dgs_params("t1", 257, 512, 512),
        Err(PlatformError::PayloadTooLarge(_))
    ));
    assert!(matches!(
        meter.validate_2dgs_params("t1", 64, 2048, 512),
        Err(PlatformError::PayloadTooLarge(_))
    ));
    assert!(meter.validate_viz3d_dataset("t1", 50_000).is_ok());
    assert!(matches!(
        meter.validate_viz3d_dataset("t1", 50_001),
        Err(PlatformError::PayloadTooLarge(_))
    ));

    // 2. WASI sandboxed export positive test (SVG, PNG, JUnit -> 0 B Z-buf, 0 host FS/net)
    let mut vfiles = BTreeMap::new();
    vfiles.insert(
        String::from("main.vuxdsl"),
        String::from(
            "screen p6_ok title: \"P6 WASI\" viewport: 640x360 target: app_ui {\n\
               panel #root x: 16 y: 16 w: 608 h: 328 radius: 8 fill: #0f172a {\n\
                 text #lbl \"WASI SANDBOX OK\" font_size: 16 text_color: #f8fafc\n\
               }\n\
             }\n",
        ),
    );
    for target in [
        WasiExportTarget::Svg,
        WasiExportTarget::Png,
        WasiExportTarget::DslVmJunit,
    ] {
        let res = execute_wasi_sandboxed_export(&WasiExportRequest {
            entry_file: String::from("main.vuxdsl"),
            virtual_files: vfiles.clone(),
            target,
            width: 320,
            height: 180,
            limits: WasiSandboxLimits::default(),
        })
        .expect("WASI export ok");
        assert!(!res.artifact_bytes.is_empty());
        assert_eq!(res.z_buffer_bytes, 0);
        assert_eq!(res.host_fs_reads, 0);
        assert_eq!(res.host_net_conns, 0);
    }
    // WASI capability escalation MUST be refused!
    let esc_err = execute_wasi_sandboxed_export(&WasiExportRequest {
        entry_file: String::from("main.vuxdsl"),
        virtual_files: vfiles,
        target: WasiExportTarget::Svg,
        width: 320,
        height: 180,
        limits: WasiSandboxLimits {
            allow_host_fs: true,
            ..WasiSandboxLimits::default()
        },
    })
    .expect_err("host FS capability MUST be denied");
    assert!(matches!(esc_err, PlatformError::Forbidden(_)));

    // 3. Firecracker microVM immutable zero-NIC rootfs manifest + warm pool <= 125 ms SLA
    let manifest_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("deploy")
        .join("microvm")
        .join("firecracker_rootfs.json");
    let manifest_txt = fs::read_to_string(&manifest_path).expect("read firecracker_rootfs.json");
    let fc_cfg: MicroVmConfig =
        serde_json::from_str(&manifest_txt).expect("parse firecracker_rootfs.json");
    fc_cfg.validate().expect("default firecracker config valid");
    assert!(fc_cfg.rootfs_read_only);
    assert_eq!(fc_cfg.network_interfaces, 0);

    let mut bad_nic = fc_cfg.clone();
    bad_nic.network_interfaces = 1;
    assert!(matches!(bad_nic.validate(), Err(PlatformError::Forbidden(_))));

    let mut bad_rw = fc_cfg.clone();
    bad_rw.rootfs_read_only = false;
    assert!(matches!(bad_rw.validate(), Err(PlatformError::Forbidden(_))));

    let mut warm = MicroVmWarmPool::new(fc_cfg, 2).expect("warm pool");
    let slot = warm.acquire_warm_slot(95).expect("restore within 125ms SLA");
    assert_eq!(slot.network_interfaces, 0);
    assert!(matches!(
        warm.acquire_warm_slot(180),
        Err(PlatformError::QuotaExceeded(_))
    ));
    assert!(warm.destroy_slot(&slot.slot_id));
    assert_eq!(warm.active_slot_count(), 0);
}

#[test]
fn p6_mandatory_negative_controls_all_4_exploits_blocked_under_100ms_zero_leak() {
    let dir = temp_test_dir("adv_4");
    let mut handle = spawn_platform_daemon(DaemonConfig {
        bind_host: String::from("127.0.0.1"),
        port: 0,
        project_dir: dir.clone(),
        studio_dir: PathBuf::from("studio"),
        ..DaemonConfig::default()
    })
    .expect("spawn daemon");
    let addr = handle.addr;

    // -------------------------------------------------------------------------
    // (a) .spz gzip decompression bomb (> 64 MiB expansion -> 72 MiB zeros!)
    // Pre-build bomb bytes once outside timing window, then time the rejection!
    // -------------------------------------------------------------------------
    let spz_bomb_zeros = vec![0u8; 72 * 1024 * 1024];
    let spz_bomb_gz = compress_gzip(&spz_bomb_zeros).expect("compress 72 MiB spz bomb");
    assert!(
        spz_bomb_gz.len() < 1024 * 1024,
        "compressed 72 MiB bomb should be < 1 MiB, got {} B",
        spz_bomb_gz.len()
    );

    let t_a = Instant::now();
    let err_a = validate_spz_payload_bounded(&spz_bomb_gz, &AssetFetchPolicy::default())
        .expect_err("72 MiB .spz bomb MUST be rejected");
    let ms_a = t_a.elapsed().as_secs_f64() * 1000.0;
    assert!(
        matches!(err_a, PlatformError::PayloadTooLarge(_)),
        "expected PayloadTooLarge for .spz bomb, got {err_a:?}"
    );
    assert!(ms_a < 100.0, "(a) .spz bomb rejection took {ms_a:.2} ms (>= 100 ms)");

    let (st_a, body_a, dur_a) = send_http(addr, "POST", "/api/assets/validate-spz", &spz_bomb_gz);
    assert_eq!(st_a, 413, "(a) HTTP /api/assets/validate-spz must return 413: {body_a}");
    assert!(
        dur_a.as_secs_f64() * 1000.0 < 100.0,
        "(a) HTTP .spz bomb rejection took {:.2} ms",
        dur_a.as_secs_f64() * 1000.0
    );

    // (a2) Adversarial anti-spoof check: tamper RFC 1952 ISIZE trailer to 16 bytes so inflate runs;
    // streaming cap MUST STILL reject with 413 PayloadTooLarge in < 100 ms!
    let mut spoofed_bomb = spz_bomb_gz.clone();
    let n = spoofed_bomb.len();
    spoofed_bomb[n - 4..n].copy_from_slice(&16u32.to_le_bytes());
    let t_a2 = Instant::now();
    let err_a2 = validate_spz_payload_bounded(&spoofed_bomb, &AssetFetchPolicy::default())
        .expect_err("spoofed-ISIZE 72 MiB .spz bomb MUST be rejected");
    let ms_a2 = t_a2.elapsed().as_secs_f64() * 1000.0;
    assert!(
        matches!(err_a2, PlatformError::PayloadTooLarge(_)),
        "expected PayloadTooLarge for spoofed-ISIZE bomb, got {err_a2:?}"
    );
    assert!(ms_a2 < 100.0, "(a2) spoofed-ISIZE .spz bomb rejection took {ms_a2:.2} ms (>= 100 ms)");

    // -------------------------------------------------------------------------
    // (b) Cyclic .vuxdsl import "a.vuxdsl" <-> import "b.vuxdsl"
    // -------------------------------------------------------------------------
    let mut cyc_files = BTreeMap::new();
    cyc_files.insert(
        String::from("a.vuxdsl"),
        String::from("import \"b.vuxdsl\"\nscreen sa title: \"A\" viewport: 320x200 target: app_ui {}\n"),
    );
    cyc_files.insert(
        String::from("b.vuxdsl"),
        String::from("import \"a.vuxdsl\"\nscreen sb title: \"B\" viewport: 320x200 target: app_ui {}\n"),
    );
    let cyc_json = serde_json::json!({
        "entry_file": "a.vuxdsl",
        "virtual_files": cyc_files,
        "target": "svg",
        "width": 320,
        "height": 200
    })
    .to_string();

    let (st_b, body_b, dur_b) = send_http(addr, "POST", "/api/export/wasi", cyc_json.as_bytes());
    assert_eq!(st_b, 422, "(b) cyclic .vuxdsl import must return 422: {body_b}");
    assert!(
        body_b.contains("ImportCycle") || body_b.contains("cycle") || body_b.contains("Cyclic"),
        "expected cycle diagnostic in body: {body_b}"
    );
    assert!(
        dur_b.as_secs_f64() * 1000.0 < 100.0,
        "(b) cyclic .vuxdsl rejection took {:.2} ms",
        dur_b.as_secs_f64() * 1000.0
    );

    // -------------------------------------------------------------------------
    // (c) 50,001-splat A2UI payload -> 413 Payload Too Large (< 100 ms)
    // -------------------------------------------------------------------------
    let splat_50001 = r#"{"kind":"genui_delta","surfaceId":"dos_splat","title":"DoS","maxSplats":50001,"nodes":[{"id":"sp1","label":"Huge","x":16,"y":16,"w":180,"h":48,"splatCount":50001}]}"#;
    let (st_c, body_c, dur_c) = send_http(addr, "POST", "/api/genui/apply", splat_50001.as_bytes());
    assert!(
        st_c == 413 || st_c == 422,
        "(c) 50,001-splat A2UI payload must return 413/422, got {st_c}: {body_c}"
    );
    assert!(
        dur_c.as_secs_f64() * 1000.0 < 100.0,
        "(c) 50,001-splat rejection took {:.2} ms",
        dur_c.as_secs_f64() * 100.0
    );

    // -------------------------------------------------------------------------
    // (d) file:// & 169.254.169.254 SSRF URLs (and private IPv4/IPv6/obfuscated)
    //     verified in BOTH vux-platform AND vux-genui::a2ui AND live HTTP daemon!
    // -------------------------------------------------------------------------
    let ssrf_vectors = [
        "file:///etc/passwd",
        "file:///C:/Windows/System32/drivers/etc/hosts",
        "http://169.254.169.254/latest/meta-data/",
        "https://169.254.169.254/latest/meta-data/",
        "https://127.0.0.1/admin",
        "https://10.0.0.1/internal",
        "https://192.168.1.1/router",
        "https://[::1]/loopback",
        "https://[::ffff:169.254.169.254]/meta",
        "https://metadata.google.internal/computeMetadata/v1/",
        "https://2130706433/decimal-loopback",
        "https://0x7f000001/hex-loopback",
        "asset://../../etc/shadow",
    ];
    let policy = AssetFetchPolicy::default();
    for url in ssrf_vectors {
        let t_u = Instant::now();
        assert!(
            validate_asset_uri(url, &policy).is_err(),
            "vux-platform asset_fetch MUST block SSRF vector '{url}'"
        );
        assert!(
            validate_splat_source_uri(url).is_err(),
            "vux-genui a2ui MUST block SSRF vector '{url}'"
        );
        assert!(t_u.elapsed().as_secs_f64() * 1000.0 < 100.0);

        let (st_d, body_d, dur_d) = send_http(addr, "POST", "/api/assets/validate", url.as_bytes());
        assert!(
            st_d == 400 || st_d == 422,
            "(d) HTTP /api/assets/validate must return 400/422 for '{url}', got {st_d}: {body_d}"
        );
        assert!(
            dur_d.as_secs_f64() * 1000.0 < 100.0,
            "(d) SSRF HTTP check for '{url}' took {:.2} ms",
            dur_d.as_secs_f64() * 1000.0
        );
    }

    // Positive control: valid public https://, asset://, and vuxs:// URIs succeed!
    for ok_url in [
        "asset://splats/kyoto_garden.vuxs",
        "vuxs://scene_07.vuxs",
        "https://assets.vectorux.example/models/scene.spz",
    ] {
        assert!(validate_asset_uri(ok_url, &policy).is_ok(), "expected allowed '{ok_url}'");
        assert!(validate_splat_source_uri(ok_url).is_ok(), "expected allowed in a2ui '{ok_url}'");
        let (st_ok, _, _) = send_http(addr, "POST", "/api/assets/validate", ok_url.as_bytes());
        assert_eq!(st_ok, 200, "expected 200 for allowed URI '{ok_url}'");
    }

    handle.stop();
    let _ = fs::remove_dir_all(&dir);
}
