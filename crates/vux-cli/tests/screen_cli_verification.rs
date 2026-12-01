#![forbid(unsafe_code)]
//! Comprehensive opaque-box CLI integration tests for `vux screen` (`Feature F4`).
//!
//! Zero external crates (`std` only). Invokes the compiled `vux` binary via
//! `env!("CARGO_BIN_EXE_vux")` and isolates every test inside a unique temporary
//! directory cleaned up on drop.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(tag: &str) -> Self {
        let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "vux_screen_cli_test_{}_{}_{}",
            tag,
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_vux(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vux"))
        .args(args)
        .output()
        .expect("execute vux binary")
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn extract_json_string_field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{}\"", key);
    let idx = json.find(&needle)?;
    let after_key = &json[idx + needle.len()..];
    let colon_idx = after_key.find(':')?;
    let after_colon = after_key[colon_idx + 1..].trim_start();
    let rest = after_colon.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[test]
fn cli_screen_list_and_inspect_all_presets() {
    let list_out = run_vux(&["screen", "list"]);
    assert!(
        list_out.status.success(),
        "vux screen list failed: {}",
        stderr_str(&list_out)
    );
    let list_txt = stdout_str(&list_out);
    for preset in ["app-inspector", "mech-hud", "cinema-pulse", "physical-gauge"] {
        assert!(
            list_txt.contains(preset),
            "list missing preset '{}': {}",
            preset,
            list_txt
        );
    }

    for preset in ["app-inspector", "mech-hud", "cinema-pulse", "physical-gauge"] {
        let out = run_vux(&["screen", "inspect", preset]);
        assert!(
            out.status.success(),
            "inspect {} failed: {}",
            preset,
            stderr_str(&out)
        );
        let txt = stdout_str(&out);
        let sha = extract_json_string_field(&txt, "sha256")
            .unwrap_or_else(|| panic!("missing sha256 in inspect {}: {}", preset, txt));
        assert!(is_hex64(sha), "invalid sha256 '{}' in {}", sha, preset);
        let proj_sha = extract_json_string_field(&txt, "projection_sha256")
            .unwrap_or_else(|| panic!("missing projection_sha256 in {}", preset));
        assert!(is_hex64(proj_sha), "invalid projection_sha256 '{}'", proj_sha);
        assert!(
            txt.contains("\"z_buffer_bytes\": 0"),
            "missing z_buffer_bytes: 0 in {}",
            preset
        );
        assert!(
            txt.contains("\"dq_in_bounds\": true"),
            "preset {} should stay within D_Q bounds: {}",
            preset,
            txt
        );
    }

    let app_txt = stdout_str(&run_vux(&["screen", "inspect", "app-inspector"]));
    assert!(
        app_txt.contains("\"wcag_aa_failures\": 0"),
        "app-inspector WCAG AA failures != 0: {}",
        app_txt
    );
}

#[test]
fn cli_screen_project_gaming_and_cinematic_keyframes() {
    let gaming_out = run_vux(&["screen", "project", "mech-hud", "--target", "gaming"]);
    assert!(
        gaming_out.status.success(),
        "project mech-hud failed: {}",
        stderr_str(&gaming_out)
    );
    let g_txt = stdout_str(&gaming_out);
    assert!(g_txt.contains("\"target\": \"gaming_hud\""));
    assert!(g_txt.contains("\"has_bsp\": true"));
    assert!(g_txt.contains("\"bsp_depth_ok\": true"));
    assert!(g_txt.contains("\"z_buffer_bytes\": 0"));

    let t0 = run_vux(&[
        "screen",
        "project",
        "cinema-pulse",
        "--target",
        "cinematic",
        "--time",
        "0.0",
    ]);
    let t05_a = run_vux(&[
        "screen",
        "project",
        "cinema-pulse",
        "--target",
        "cinematic",
        "--time",
        "0.5",
    ]);
    let t05_b = run_vux(&[
        "screen",
        "project",
        "cinema-pulse",
        "--target",
        "cinematic",
        "--time",
        "0.5",
    ]);
    let t1 = run_vux(&[
        "screen",
        "project",
        "cinema-pulse",
        "--target",
        "cinematic",
        "--time",
        "1.0",
    ]);
    assert!(t0.status.success() && t05_a.status.success() && t05_b.status.success() && t1.status.success());

    let s0 = stdout_str(&t0);
    let s05a = stdout_str(&t05_a);
    let s05b = stdout_str(&t05_b);
    let s1 = stdout_str(&t1);
    assert_eq!(s05a, s05b, "projection at t=0.5 must be bit-identical");
    assert_ne!(s0, s05a);
    assert_ne!(s05a, s1);
    assert_ne!(s0, s1);
}

#[test]
fn cli_screen_render_physical_gauge_3_targets() {
    let td = TempDirGuard::new("phys3");
    let pbm_p = td.path().join("gauge.pbm");
    let txt_p = td.path().join("gauge.txt");
    let hpgl_p = td.path().join("gauge.hpgl");

    for (be, path) in [
        ("mono1bit", &pbm_p),
        ("braille", &txt_p),
        ("hpgl", &hpgl_p),
    ] {
        let p_str = path.to_string_lossy().into_owned();
        let out = run_vux(&["screen", "render", "physical-gauge", "--backend", be, "-o", &p_str]);
        assert!(
            out.status.success(),
            "render physical-gauge {} failed: {}",
            be,
            stderr_str(&out)
        );
    }

    let pbm = fs::read(&pbm_p).expect("read pbm");
    assert!(pbm.starts_with(b"P4\n128 64\n"));
    assert_eq!(pbm.len(), 1034);

    let braille = fs::read(&txt_p).expect("read braille");
    assert!(!braille.is_empty() && braille.len() <= 8192);

    let hpgl = fs::read_to_string(&hpgl_p).expect("read hpgl");
    assert!(hpgl.contains("IN;"));
    assert!(hpgl.contains("PU"));
    assert!(hpgl.contains("PD"));
}

#[test]
fn cli_screen_render_all_7_backends_and_manifest() {
    let td = TempDirGuard::new("all7");
    for preset in ["app-inspector", "mech-hud", "cinema-pulse", "physical-gauge"] {
        let out_dir = td.path().join(preset);
        let dir_str = out_dir.to_string_lossy().into_owned();
        let out = run_vux(&[
            "screen",
            "render",
            preset,
            "--backend",
            "all",
            "--out-dir",
            &dir_str,
        ]);
        assert!(
            out.status.success(),
            "render {} --backend all failed: {}",
            preset,
            stderr_str(&out)
        );

        let files: Vec<String> = fs::read_dir(&out_dir)
            .expect("read out_dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        // Strictly 7 backend files + manifest.json (no extra .json files that could confuse E2E discovery)
        assert_eq!(
            files.len(),
            8,
            "expected exactly 7 backend files + manifest.json for {}, got {:?}",
            preset,
            files
        );

        let prefix = preset;
        let expected_names = [
            format!("{}_class0_braille.txt", prefix),
            format!("{}_class1a_mono1bit.pbm", prefix),
            format!("{}_class1b_rgb_raster.png", prefix),
            format!("{}_class2_svg_path.svg", prefix),
            format!("{}_class2_plotter_hpgl.hpgl", prefix),
            format!("{}_class2_canvas2d.js", prefix),
            format!("{}_class3_webgl2_sdf.json", prefix),
            "manifest.json".to_string(),
        ];
        for name in &expected_names {
            let fp = out_dir.join(name);
            assert!(fp.is_file(), "missing {} in {}", name, out_dir.display());
            assert!(fs::metadata(&fp).unwrap().len() > 0, "empty file {}", name);
        }

        let png = fs::read(out_dir.join(format!("{}_class1b_rgb_raster.png", prefix))).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

        let svg = fs::read_to_string(out_dir.join(format!("{}_class2_svg_path.svg", prefix))).unwrap();
        assert!(svg.contains("<svg"));
        assert!(!svg.to_ascii_lowercase().contains("<text"));

        let js = fs::read_to_string(out_dir.join(format!("{}_class2_canvas2d.js", prefix))).unwrap();
        for banned in ["fillText", "strokeText", "measureText", "drawImage", "putImageData"] {
            assert!(!js.contains(banned), "DIR-01 banned token {} in {}", banned, prefix);
        }

        let manifest = fs::read_to_string(out_dir.join("manifest.json")).unwrap();
        assert!(manifest.contains("\"z_buffer_bytes\": 0"));
        assert!(!manifest.contains("render_ms"));
    }
}

#[test]
fn cli_screen_deterministic_repeatability_and_aria_wcag() {
    let td = TempDirGuard::new("repeat_aria");
    let run1_dir = td.path().join("run1");
    let run2_dir = td.path().join("run2");
    let aria_p = td.path().join("aria.json");
    let diag_p = td.path().join("aria_wcag_diagnostics.json");
    let receipt_p = td.path().join("receipt.json");

    let r1 = run_vux(&[
        "screen",
        "render",
        "app-inspector",
        "--backend",
        "all",
        "--out-dir",
        &run1_dir.to_string_lossy(),
        "--receipt",
        &receipt_p.to_string_lossy(),
    ]);
    let r2 = run_vux(&[
        "screen",
        "render",
        "app-inspector",
        "--backend",
        "all",
        "--out-dir",
        &run2_dir.to_string_lossy(),
    ]);
    assert!(r1.status.success() && r2.status.success());

    assert_eq!(
        fs::read(run1_dir.join("manifest.json")).unwrap(),
        fs::read(run2_dir.join("manifest.json")).unwrap(),
        "manifest.json must be bit-identical across runs"
    );
    assert_eq!(
        fs::read(run1_dir.join("app-inspector_class2_svg_path.svg")).unwrap(),
        fs::read(run2_dir.join("app-inspector_class2_svg_path.svg")).unwrap(),
    );
    assert_eq!(
        fs::read(run1_dir.join("app-inspector_class1b_rgb_raster.png")).unwrap(),
        fs::read(run2_dir.join("app-inspector_class1b_rgb_raster.png")).unwrap(),
    );
    assert!(receipt_p.is_file());

    let insp = run_vux(&[
        "screen",
        "inspect",
        "app-inspector",
        "--aria",
        &aria_p.to_string_lossy(),
        "--diagnostics-out",
        &diag_p.to_string_lossy(),
    ]);
    assert!(insp.status.success(), "inspect --aria failed: {}", stderr_str(&insp));
    let aria_txt = fs::read_to_string(&aria_p).unwrap();
    assert!(aria_txt.contains("\"schema_version\":\"vux-aria/1.0\""));
    assert!(aria_txt.contains("\"focus_order\":[2,3,5]"));

    let diag_txt = fs::read_to_string(&diag_p).unwrap();
    assert!(diag_txt.contains("\"wcag_aa_passed\": true"));
    assert!(diag_txt.contains("\"z_buffer_bytes\": 0"));
}

#[test]
fn cli_screen_export_validate_hash_round_trip() {
    let td = TempDirGuard::new("roundtrip");
    let vux_p = td.path().join("app.vux.json");
    let vux2_p = td.path().join("app_alias.vux.json");

    let insp_preset = run_vux(&["screen", "inspect", "app-inspector"]);
    assert!(insp_preset.status.success());
    let preset_txt = stdout_str(&insp_preset);
    let preset_sha = extract_json_string_field(&preset_txt, "sha256").unwrap().to_string();

    let exp = run_vux(&[
        "screen",
        "export",
        "app-inspector",
        "-o",
        &vux_p.to_string_lossy(),
    ]);
    assert!(exp.status.success(), "export failed: {}", stderr_str(&exp));

    let exp_alias = run_vux(&[
        "screen",
        "export-preset",
        "app-inspector",
        "-o",
        &vux2_p.to_string_lossy(),
    ]);
    assert!(exp_alias.status.success(), "export-preset alias failed: {}", stderr_str(&exp_alias));
    assert_eq!(fs::read(&vux_p).unwrap(), fs::read(&vux2_p).unwrap());

    let val = run_vux(&["screen", "validate", &vux_p.to_string_lossy()]);
    assert!(val.status.success(), "validate failed: {}", stderr_str(&val));
    let val_txt = stdout_str(&val);
    assert!(val_txt.contains("\"valid\": true"));
    assert_eq!(extract_json_string_field(&val_txt, "sha256").unwrap(), preset_sha);

    let insp_file = run_vux(&["screen", "inspect", &vux_p.to_string_lossy()]);
    assert!(insp_file.status.success());
    let file_txt = stdout_str(&insp_file);
    assert_eq!(extract_json_string_field(&file_txt, "sha256").unwrap(), preset_sha);

    let hash_out = run_vux(&["screen", "hash", &vux_p.to_string_lossy()]);
    assert!(hash_out.status.success());
    let hash_txt = stdout_str(&hash_out);
    assert_eq!(extract_json_string_field(&hash_txt, "sha256").unwrap(), preset_sha);

    for sub in [
        "list",
        "inspect",
        "validate",
        "hash",
        "project",
        "render",
        "export",
        "export-preset",
    ] {
        let help = run_vux(&["screen", sub, "--help"]);
        assert!(help.status.success(), "vux screen {} --help failed", sub);
    }
    let top_help = run_vux(&["screen", "--help"]);
    assert!(top_help.status.success());
}

#[test]
fn cli_screen_negative_controls_reject_invalid_inputs() {
    let td = TempDirGuard::new("neg");
    let bad_json_p = td.path().join("malformed.vux");
    fs::write(&bad_json_p, "{not valid json").unwrap();

    let nan_json_p = td.path().join("nan.vux");
    let mut valid_json = stdout_str(&run_vux(&["screen", "export", "app-inspector"]));
    valid_json = valid_json.replacen("\"zoom\":1", "\"zoom\":NaN", 1);
    fs::write(&nan_json_p, valid_json).unwrap();

    let bad_cases: &[&[&str]] = &[
        &["screen", "unknown-subcmd"],
        &["screen", "inspect", "does_not_exist_999.vux"],
        &["screen", "inspect", "--preset", "nonexistent-preset"],
        &["screen", "validate", &bad_json_p.to_string_lossy()],
        &["screen", "validate", &nan_json_p.to_string_lossy()],
        &["screen", "inspect", "app-inspector", "--unknown-flag"],
        &["screen", "inspect", "app-inspector", "--target"],
        &["screen", "inspect", "app-inspector", "--target", "bogus-target"],
        &["screen", "inspect", "app-inspector", "--preset", "app-inspector"],
        &["screen", "render", "app-inspector", "--backend", "invalid_backend_xyz"],
        &["screen", "render", "app-inspector", "--backend", "svg", "--width", "0"],
        &["screen", "render", "app-inspector", "--backend", "svg", "--width", "1"],
        &["screen", "render", "app-inspector", "--backend", "svg", "--height", "1"],
        &["screen", "render", "app-inspector", "--backend", "svg", "--zoom", "NaN"],
        &["screen", "render", "app-inspector", "--backend", "svg", "--zoom", "0"],
        &["screen", "render", "app-inspector", "--backend", "svg", "--zoom", "-1.5"],
        &["screen", "render", "app-inspector", "--backend", "svg", "--zoom", "Inf"],
        &["screen", "render", "app-inspector", "--backend", "svg", "--tilt", "NaN"],
        &["screen", "render", "app-inspector", "--backend", "svg", "--time", "Inf"],
        &["screen", "project", "app-inspector", "--state", "not_a_number"],
    ];

    for args in bad_cases {
        let out = run_vux(args);
        assert!(
            !out.status.success(),
            "expected failure for {:?}, got success with stdout: {}",
            args,
            stdout_str(&out)
        );
        assert!(
            !stderr_str(&out).trim().is_empty(),
            "expected clear stderr diagnostic for {:?}",
            args
        );
    }
}

#[test]
fn cli_screen_remediation_bounds_state_and_out_conflicts() {
    let td = TempDirGuard::new("remed");

    // 1. Negative OOM / Bound Rejections (clean exit 1, stderr non-empty, no output created)
    let oom_png = td.path().join("oom.png");
    let wide_16k_svg = td.path().join("wide16k.svg");
    let big_png = td.path().join("big_png.png");
    let big_mono = td.path().join("big_mono.pbm");
    let big_braille = td.path().join("big_braille.txt");
    let vp_oom_png = td.path().join("vp_oom.png");
    let atomic_all_dir = td.path().join("atomic_all_dir");
    let atomic_override_dir = td.path().join("atomic_override_dir");

    let app_json = stdout_str(&run_vux(&["screen", "export", "app-inspector"]));
    assert!(
        app_json.contains("\"design_viewport\":{\"width\":1280,\"height\":720"),
        "expected canonical design_viewport in app-inspector JSON"
    );
    let huge_vp_json = app_json.replacen(
        "\"design_viewport\":{\"width\":1280,\"height\":720",
        "\"design_viewport\":{\"width\":99999,\"height\":99999",
        1,
    );
    let huge_vp_path = td.path().join("huge_vp.vux");
    fs::write(&huge_vp_path, huge_vp_json).unwrap();

    let neg_bound_cases: &[(&[&str], &Path)] = &[
        (
            &[
                "screen",
                "render",
                "app-inspector",
                "--backend",
                "png",
                "--width",
                "9999999",
                "--height",
                "9999999",
                "-o",
                &oom_png.to_string_lossy(),
            ],
            &oom_png,
        ),
        (
            &[
                "screen",
                "render",
                "app-inspector",
                "--backend",
                "svg",
                "--width",
                "16385",
                "-o",
                &wide_16k_svg.to_string_lossy(),
            ],
            &wide_16k_svg,
        ),
        (
            &[
                "screen",
                "render",
                "app-inspector",
                "--backend",
                "png",
                "--width",
                "8192",
                "--height",
                "8192",
                "-o",
                &big_png.to_string_lossy(),
            ],
            &big_png,
        ),
        (
            &[
                "screen",
                "render",
                "physical-gauge",
                "--backend",
                "mono1bit",
                "--width",
                "8192",
                "--height",
                "8192",
                "-o",
                &big_mono.to_string_lossy(),
            ],
            &big_mono,
        ),
        (
            &[
                "screen",
                "render",
                "physical-gauge",
                "--backend",
                "braille",
                "--width",
                "4096",
                "--height",
                "4096",
                "-o",
                &big_braille.to_string_lossy(),
            ],
            &big_braille,
        ),
        (
            &[
                "screen",
                "render",
                &huge_vp_path.to_string_lossy(),
                "--target",
                "app",
                "--backend",
                "png",
                "-o",
                &vp_oom_png.to_string_lossy(),
            ],
            &vp_oom_png,
        ),
        (
            &[
                "screen",
                "render",
                &huge_vp_path.to_string_lossy(),
                "--target",
                "app",
                "--backend",
                "all",
                "--out-dir",
                &atomic_all_dir.to_string_lossy(),
            ],
            &atomic_all_dir,
        ),
        (
            &[
                "screen",
                "render",
                "app-inspector",
                "--backend",
                "all",
                "--width",
                "8192",
                "--height",
                "8192",
                "--out-dir",
                &atomic_override_dir.to_string_lossy(),
            ],
            &atomic_override_dir,
        ),
    ];

    for (args, expected_absent) in neg_bound_cases {
        let out = run_vux(args);
        assert_eq!(
            out.status.code(),
            Some(1),
            "expected clean exit(1) for {:?}, got {:?}, stdout: {}, stderr: {}",
            args,
            out.status.code(),
            stdout_str(&out),
            stderr_str(&out)
        );
        assert!(
            !stderr_str(&out).trim().is_empty(),
            "expected non-empty stderr for {:?}",
            args
        );
        assert!(
            !expected_absent.exists(),
            "output '{}' must not be created on bound rejection for {:?}",
            expected_absent.display(),
            args
        );
    }

    // 2. Negative Undefined --state Rejections (clean exit 1, non-empty stderr)
    let bad_state_svg = td.path().join("bad_state.svg");
    let bad_state_cases: &[&[&str]] = &[
        &["screen", "project", "app-inspector", "--state", "99"],
        &["screen", "inspect", "app-inspector", "--state", "99"],
        &["screen", "hash", "app-inspector", "--state", "99"],
        &[
            "screen",
            "render",
            "app-inspector",
            "--backend",
            "svg",
            "--state",
            "99",
            "-o",
            &bad_state_svg.to_string_lossy(),
        ],
    ];
    for args in bad_state_cases {
        let out = run_vux(args);
        assert_eq!(
            out.status.code(),
            Some(1),
            "expected exit(1) for {:?}, got {:?}",
            args,
            out.status.code()
        );
        assert!(
            !stderr_str(&out).trim().is_empty(),
            "expected stderr for {:?}",
            args
        );
    }
    assert!(!bad_state_svg.exists());

    // 3. Negative Conflicting --out-dir + -o/--out Rejections
    let d1 = td.path().join("d1");
    let d2 = td.path().join("d2");
    let d3 = td.path().join("d3");
    let out_conflict_svg = td.path().join("out_conflict.svg");

    let c1 = run_vux(&[
        "screen",
        "render",
        "app-inspector",
        "--backend",
        "all",
        "--out-dir",
        &d1.to_string_lossy(),
        "-o",
        &d2.to_string_lossy(),
    ]);
    assert_eq!(c1.status.code(), Some(1));
    assert!(!stderr_str(&c1).trim().is_empty());
    assert!(!d1.exists() && !d2.exists());

    let c2 = run_vux(&[
        "screen",
        "render",
        "app-inspector",
        "--backend",
        "svg",
        "--out-dir",
        &d3.to_string_lossy(),
        "-o",
        &out_conflict_svg.to_string_lossy(),
    ]);
    assert_eq!(c2.status.code(), Some(1));
    assert!(!stderr_str(&c2).trim().is_empty());
    assert!(!d3.exists() && !out_conflict_svg.exists());

    // 4. Positive Boundary Regressions
    let plotter10k = td.path().join("plotter10k.hpgl");
    let braille500 = td.path().join("braille500.txt");
    let wide10k = td.path().join("wide10k.svg");

    let ok_plotter = run_vux(&[
        "screen",
        "render",
        "physical-gauge",
        "--backend",
        "hpgl",
        "--width",
        "10000",
        "--height",
        "7500",
        "-o",
        &plotter10k.to_string_lossy(),
    ]);
    assert!(
        ok_plotter.status.success(),
        "10000x7500 hpgl failed: {}",
        stderr_str(&ok_plotter)
    );
    assert!(plotter10k.is_file());

    let ok_braille = run_vux(&[
        "screen",
        "render",
        "physical-gauge",
        "--backend",
        "braille",
        "--width",
        "500",
        "--height",
        "500",
        "-o",
        &braille500.to_string_lossy(),
    ]);
    assert!(
        ok_braille.status.success(),
        "500x500 braille failed: {}",
        stderr_str(&ok_braille)
    );
    assert!(braille500.is_file());

    let ok_wide_svg = run_vux(&[
        "screen",
        "render",
        "app-inspector",
        "--backend",
        "svg",
        "--width",
        "10000",
        "--height",
        "2",
        "-o",
        &wide10k.to_string_lossy(),
    ]);
    assert!(
        ok_wide_svg.status.success(),
        "10000x2 svg failed: {}",
        stderr_str(&ok_wide_svg)
    );
    assert!(wide10k.is_file());

    let ok_state1 = run_vux(&["screen", "project", "app-inspector", "--state", "1"]);
    assert!(
        ok_state1.status.success(),
        "project --state 1 failed: {}",
        stderr_str(&ok_state1)
    );
    assert!(stdout_str(&ok_state1).contains("\"state_id\": 1"));

    // Custom .vux with empty states: [] and transitions: [] succeeds with --state 0
    let cinema_json = stdout_str(&run_vux(&["screen", "export", "cinema-pulse"]));
    let sm_start = cinema_json
        .find("\"state_machine\":{")
        .expect("missing state_machine in cinema-pulse");
    let kf_start = cinema_json
        .find(",\"keyframes\":[")
        .expect("missing keyframes in cinema-pulse");
    let empty_states_json = format!(
        "{}\"state_machine\":{{\"initial_state\":0,\"states\":[],\"transitions\":[],\"vars\":[]}}{}",
        &cinema_json[..sm_start],
        &cinema_json[kf_start..]
    );
    let empty_states_path = td.path().join("empty_states.vux");
    fs::write(&empty_states_path, empty_states_json).unwrap();

    let ok_empty_states = run_vux(&[
        "screen",
        "project",
        &empty_states_path.to_string_lossy(),
        "--state",
        "0",
    ]);
    assert!(
        ok_empty_states.status.success(),
        "project with empty states failed: {}",
        stderr_str(&ok_empty_states)
    );
    assert!(stdout_str(&ok_empty_states).contains("\"state_count\": 0"));
}
