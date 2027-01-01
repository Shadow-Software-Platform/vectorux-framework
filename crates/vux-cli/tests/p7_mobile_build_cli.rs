//! Phase P7 CLI Verification — `vux build --platform <android|ios>` Sanitized Mobile Scaffolding
//! & Negative Controls (`VUX-SPEC-14` §4.1.1, `R-09`).

#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn vux_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_vux"))
}

#[test]
fn p7_mobile_build_cli_generates_sanitized_android_and_ios_scaffolds_and_blocks_injection() {
    let base = std::env::temp_dir().join("vux_p7_mobile_build_cli_test");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();

    let app_dsl = base.join("mission_mobile.vuxdsl");
    fs::write(
        &app_dsl,
        r##"tokens design {
    surface: oklch(0.21, 0.025, 255, 1.0)
    primary: oklch(0.62, 0.19, 250, 1.0)
}
screen mobile_main title: "Mission Mobile" viewport: 390x844 target: app_ui {
    panel #root x: 0 y: 59 w: 390 h: 751 fill: $surface radius: 8 {
        button #btn_go "Launch" x: 24 y: 80 w: 180 h: 44 fill: $primary radius: 6
    }
}
"##,
    )
    .unwrap();

    // 1. Android scaffold generation + JSON output
    let android_out = base.join("android_out");
    let out_a = Command::new(vux_bin())
        .args([
            "build",
            "--platform",
            "android",
            "--app",
            app_dsl.to_str().unwrap(),
            "--out-dir",
            android_out.to_str().unwrap(),
            "--bundle-id",
            "io.vectorux.missionmobile",
            "--json",
        ])
        .output()
        .expect("run vux build android");
    assert!(
        out_a.status.success(),
        "android build failed: {}",
        String::from_utf8_lossy(&out_a.stderr)
    );
    let stdout_a = String::from_utf8_lossy(&out_a.stdout);
    assert!(stdout_a.contains("\"aarch64-linux-android\""));
    assert!(stdout_a.contains("\"passed\": true"));

    let manifest = fs::read_to_string(android_out.join("AndroidManifest.xml")).unwrap();
    assert!(manifest.contains("package=\"io.vectorux.missionmobile\""));
    assert!(manifest.contains("android:windowSoftInputMode=\"adjustResize\""));
    let gradle = fs::read_to_string(android_out.join("build.gradle.kts")).unwrap();
    assert!(gradle.contains("applicationId = \"io.vectorux.missionmobile\""));
    let cargo_a = fs::read_to_string(android_out.join("Cargo.toml")).unwrap();
    assert!(cargo_a.contains("crate-type = [\"cdylib\"]"));
    assert!(cargo_a.contains("features = [\"mobile-runtime\"]"));

    // 2. iOS scaffold generation + JSON output
    let ios_out = base.join("ios_out");
    let out_i = Command::new(vux_bin())
        .args([
            "build",
            "--platform",
            "ios",
            "--app",
            app_dsl.to_str().unwrap(),
            "--out-dir",
            ios_out.to_str().unwrap(),
            "--bundle-id",
            "io.vectorux.missionmobile",
            "--json",
        ])
        .output()
        .expect("run vux build ios");
    assert!(
        out_i.status.success(),
        "ios build failed: {}",
        String::from_utf8_lossy(&out_i.stderr)
    );
    let stdout_i = String::from_utf8_lossy(&out_i.stdout);
    assert!(stdout_i.contains("\"aarch64-apple-ios\""));

    let plist = fs::read_to_string(ios_out.join("Info.plist")).unwrap();
    assert!(plist.contains("<string>io.vectorux.missionmobile</string>"));
    assert!(plist.contains("<string>metal</string>"));
    let swift = fs::read_to_string(ios_out.join("ios/VuxMetalHostView.swift")).unwrap();
    assert!(swift.contains("CAMetalLayer"));
    let cargo_i = fs::read_to_string(ios_out.join("Cargo.toml")).unwrap();
    assert!(cargo_i.contains("crate-type = [\"staticlib\"]"));

    // 3. Negative control: reject XML/Gradle injection in --bundle-id
    let bad_bundle = Command::new(vux_bin())
        .args([
            "build",
            "--platform",
            "android",
            "--app",
            app_dsl.to_str().unwrap(),
            "--out-dir",
            base.join("bad1").to_str().unwrap(),
            "--bundle-id",
            "com.evil.\"><script>alert(1)</script>",
        ])
        .output()
        .expect("run bad bundle id");
    assert!(!bad_bundle.status.success(), "XML injection bundle-id must fail");

    // 4. Negative control: reject `..` path traversal in --out-dir
    let bad_dir = Command::new(vux_bin())
        .args([
            "build",
            "--platform",
            "ios",
            "--app",
            app_dsl.to_str().unwrap(),
            "--out-dir",
            "../escaped_dir",
        ])
        .output()
        .expect("run traversal out-dir");
    assert!(!bad_dir.status.success(), "parent traversal --out-dir must fail");

    // 5. Negative control: reject unknown platform
    let bad_plat = Command::new(vux_bin())
        .args([
            "build",
            "--platform",
            "symbian",
            "--app",
            app_dsl.to_str().unwrap(),
            "--out-dir",
            base.join("bad2").to_str().unwrap(),
        ])
        .output()
        .expect("run unknown platform");
    assert!(!bad_plat.status.success(), "unknown platform must fail");

    let _ = fs::remove_dir_all(&base);
}
