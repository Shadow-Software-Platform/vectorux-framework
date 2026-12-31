#![forbid(unsafe_code)]
//! CLI Exit-Code & End-to-End Subprocess Verification for `vux dsl codegen` (`VUX-SPEC-13` §5.1.4).

use std::fs;
use std::process::Command;

const V1_DSL: &str = r##"tokens design {
    surface: oklch(0.21, 0.025, 255, 1.0)
    primary: oklch(0.62, 0.19, 250, 1.0)
    ink: oklch(0.96, 0.01, 255, 1.0)
}
screen cli_screen title: "CLI Codegen v1" viewport: 640x480 target: app_ui {
    panel #root x: 10 y: 10 w: 620 h: 200 fill: $surface radius: 8 {
        button #btn_apply "Apply" x: 20 y: 40 w: 140 h: 40 fill: $primary radius: 6
    }
}
"##;

const V2_DSL: &str = r##"tokens design {
    surface: oklch(0.21, 0.025, 255, 1.0)
    primary: oklch(0.62, 0.19, 250, 1.0)
    ink: oklch(0.96, 0.01, 255, 1.0)
}
screen cli_screen title: "CLI Codegen v2" viewport: 640x480 target: app_ui {
    panel #root x: 10 y: 10 w: 620 h: 200 fill: $surface radius: 8 {
        button #btn_apply "Apply" x: 20 y: 40 w: 140 h: 40 fill: $primary radius: 6
        button #btn_reset "Reset" x: 180 y: 40 w: 140 h: 40 fill: $primary radius: 6
    }
}
"##;

const V3_CONFLICT_DSL: &str = r##"tokens design {
    surface: oklch(0.21, 0.025, 255, 1.0)
    primary: oklch(0.62, 0.19, 250, 1.0)
    ink: oklch(0.96, 0.01, 255, 1.0)
}
screen cli_screen title: "CLI Codegen v3" viewport: 640x480 target: app_ui {
    panel #root x: 10 y: 10 w: 620 h: 200 fill: $surface radius: 8 {
        button #btn_apply "Apply" x: 20 y: 40 w: 140 h: 40 fill: $primary radius: 6
        button #btn_purge "Purge" x: 180 y: 40 w: 140 h: 40 fill: $primary radius: 6
    }
}
"##;

#[test]
fn vux_dsl_codegen_cli_exit_codes_0_2_and_1() {
    let bin = env!("CARGO_BIN_EXE_vux");
    let root = std::env::temp_dir().join("vux_cli_p3_codegen_e2e");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let v1_path = root.join("v1.vuxdsl");
    let v2_path = root.join("v2.vuxdsl");
    let v3_path = root.join("v3.vuxdsl");
    let out_dir = root.join("app_gen");
    fs::write(&v1_path, V1_DSL).unwrap();
    fs::write(&v2_path, V2_DSL).unwrap();
    fs::write(&v3_path, V3_CONFLICT_DSL).unwrap();

    // 1. Initial generation -> exit 0
    let o1 = Command::new(bin)
        .args([
            "dsl",
            "codegen",
            v1_path.to_str().unwrap(),
            "--out-dir",
            out_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run vux dsl codegen v1");
    assert_eq!(o1.status.code(), Some(0), "stderr={}", String::from_utf8_lossy(&o1.stderr));
    let s1 = String::from_utf8_lossy(&o1.stdout);
    assert!(s1.contains("\"schema_version\": \"vux-codegen-3way/v1\""));

    // 2. Edit user handler cleanly + run v2 -> exit 0, custom edit preserved, btn_reset merged
    let handlers_file = out_dir.join("src/handlers.rs");
    let h1 = fs::read_to_string(&handlers_file).unwrap();
    let h1_edited = h1.replace(
        "state.last_action = String::from(\"btn_apply\");",
        "state.last_action = String::from(\"btn_apply::cli_custom\");",
    );
    fs::write(&handlers_file, h1_edited).unwrap();

    let o2 = Command::new(bin)
        .args([
            "dsl",
            "codegen",
            v2_path.to_str().unwrap(),
            "--out-dir",
            out_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run vux dsl codegen v2");
    assert_eq!(o2.status.code(), Some(0), "stderr={}", String::from_utf8_lossy(&o2.stderr));
    let h2 = fs::read_to_string(&handlers_file).unwrap();
    assert!(h2.contains("btn_apply::cli_custom"));
    assert!(h2.contains("handle_btn_reset"));

    // 3. Create overlapping edit on btn_reset + run v3 (replaces btn_reset with btn_purge) -> exit 2!
    let h2_conflict = h2.replace(
        "state.last_action = String::from(\"btn_reset\");",
        "state.last_action = String::from(\"btn_reset::conflicting_user_edit\");",
    );
    fs::write(&handlers_file, h2_conflict).unwrap();

    let o3 = Command::new(bin)
        .args([
            "dsl",
            "codegen",
            v3_path.to_str().unwrap(),
            "--out-dir",
            out_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run vux dsl codegen v3");
    assert_eq!(
        o3.status.code(),
        Some(2),
        "expected exit code 2 on conflict, got {:?}, stdout={}, stderr={}",
        o3.status.code(),
        String::from_utf8_lossy(&o3.stdout),
        String::from_utf8_lossy(&o3.stderr)
    );
    let h3 = fs::read_to_string(&handlers_file).unwrap();
    assert!(h3.contains("<<<<<<< USER"));
    assert!(h3.contains("======="));
    assert!(h3.contains(">>>>>>> GENERATED"));

    // 4. Path traversal negative control -> exit 1
    let o_bad = Command::new(bin)
        .args([
            "dsl",
            "codegen",
            v1_path.to_str().unwrap(),
            "--out-dir",
            "../unsafe_escape",
        ])
        .output()
        .expect("run vux dsl codegen traversal");
    assert_eq!(o_bad.status.code(), Some(1));

    let _ = fs::remove_dir_all(&root);
}
