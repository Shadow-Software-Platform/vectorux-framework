#![forbid(unsafe_code)]
//! P3 Empirical Verification: VAF-Style Deterministic 3-Way-Merge Regenerable Codegen
//! (`VUX-SPEC-13` §5.1.4).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;
use vux_math::Sha256Hasher;
use vux_studio_core::{CODEGEN_SCHEMA_VERSION, MergeOutcome, run_3way_codegen, three_way_merge_lines};

const DSL_V1: &str = r##"tokens design {
    surface: oklch(0.21, 0.025, 255, 1.0)
    primary: oklch(0.62, 0.19, 250, 1.0)
    ink: oklch(0.96, 0.01, 255, 1.0)
}

screen ops_console title: "Ops Console v1" viewport: 800x520 target: app_ui {
    panel #card x: 16 y: 16 w: 760 h: 200 fill: $surface radius: 8 {
        text #hdr "OPS CONSOLE" font_size: 16 text_color: $ink
        button #btn_save "Save Snapshot" x: 24 y: 80 w: 180 h: 40 fill: $primary radius: 8
    }
}
"##;

const DSL_V2: &str = r##"tokens design {
    surface: oklch(0.21, 0.025, 255, 1.0)
    primary: oklch(0.62, 0.19, 250, 1.0)
    ink: oklch(0.96, 0.01, 255, 1.0)
}

screen ops_console title: "Ops Console v2" viewport: 800x520 target: app_ui {
    panel #card x: 16 y: 16 w: 760 h: 240 fill: $surface radius: 8 {
        text #hdr "OPS CONSOLE V2" font_size: 16 text_color: $ink
        button #btn_save "Save Snapshot" x: 24 y: 80 w: 180 h: 40 fill: $primary radius: 8
        button #btn_export "Export Telemetry" x: 224 y: 80 w: 200 h: 40 fill: $primary radius: 8
    }
}
"##;

const DSL_V3_CONFLICT: &str = r##"tokens design {
    surface: oklch(0.21, 0.025, 255, 1.0)
    primary: oklch(0.62, 0.19, 250, 1.0)
    ink: oklch(0.96, 0.01, 255, 1.0)
}

screen ops_console title: "Ops Console v3" viewport: 800x520 target: app_ui {
    panel #card x: 16 y: 16 w: 760 h: 240 fill: $surface radius: 8 {
        text #hdr "OPS CONSOLE V3" font_size: 16 text_color: $ink
        button #btn_save "Save Snapshot" x: 24 y: 80 w: 180 h: 40 fill: $primary radius: 8
        button #btn_archive "Archive Ledger" x: 224 y: 80 w: 200 h: 40 fill: $primary radius: 8
    }
}
"##;

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256Hasher::new();
    h.update(bytes);
    let d = h.finalize();
    let mut out = String::with_capacity(64);
    for b in d {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn fresh_temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vux_p3_codegen_{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn p3_three_way_codegen_lifecycle_clean_merge_conflict_and_receipt() {
    let work = fresh_temp_dir("lifecycle");

    // Step 1: Initial v1 generation
    let r1 = run_3way_codegen(DSL_V1, &work, false).expect("v1 codegen");
    assert_eq!(r1.schema_version, CODEGEN_SCHEMA_VERSION);
    assert!(r1.conflicts.is_empty());
    assert_eq!(r1.clean_merges, 0);
    assert!(work.join("src-gen/mod.rs").is_file());
    assert!(work.join("src-gen/ops_console_generated.rs").is_file());
    assert!(work.join("src/state.rs").is_file());
    assert!(work.join("src/handlers.rs").is_file());
    assert!(work.join("tests/ops_console_generated_tests.rs").is_file());
    assert!(work.join(".vux-codegen-base/manifest.json").is_file());

    // Determinism check: identical v1 run in a separate fresh folder produces exact same payload SHA
    let work_det = fresh_temp_dir("determinism");
    let r1_det = run_3way_codegen(DSL_V1, &work_det, false).expect("v1 det codegen");
    assert_eq!(
        r1.deterministic_payload_sha256,
        r1_det.deterministic_payload_sha256
    );
    let _ = fs::remove_dir_all(&work_det);

    // Step 2: Developer customizes `handle_btn_save` body in `src/handlers.rs` AND adds a custom
    // field in `src/state.rs` (disjoint from new v2 `btn_export` additions)
    let handlers_path = work.join("src/handlers.rs");
    let orig_handlers = fs::read_to_string(&handlers_path).expect("read v1 handlers");
    let custom_handlers = orig_handlers.replace(
        "    state.last_action = String::from(\"btn_save\");",
        "    state.last_action = String::from(\"btn_save::persisted_custom\");\n    // CUSTOM_USER_BUSINESS_LOGIC_KEEP",
    );
    assert_ne!(orig_handlers, custom_handlers);
    fs::write(&handlers_path, &custom_handlers).expect("write custom handlers");

    let state_path = work.join("src/state.rs");
    let orig_state = fs::read_to_string(&state_path).expect("read v1 state");
    let custom_state = orig_state.replace(
        "    pub last_action: String,",
        "    pub last_action: String,\n    pub custom_operator_id: String,",
    );
    fs::write(&state_path, &custom_state).expect("write custom state");

    // Dry-run check (`check_only = true`) must NOT touch disk
    let r2_check = run_3way_codegen(DSL_V2, &work, true).expect("v2 check_only");
    assert!(r2_check.conflicts.is_empty());
    assert_eq!(r2_check.clean_merges, 3);
    assert_eq!(
        fs::read_to_string(&handlers_path).expect("read post-check"),
        custom_handlers,
        "check_only must not mutate disk"
    );

    // Real v2 regeneration -> 100% clean 3-way merge!
    let r2 = run_3way_codegen(DSL_V2, &work, false).expect("v2 codegen");
    assert!(
        r2.conflicts.is_empty(),
        "expected 0 conflicts on disjoint v2 merge, got {:?}",
        r2.conflicts
    );
    assert_eq!(r2.clean_merges, 3);

    let merged_gen =
        fs::read_to_string(work.join("src-gen/ops_console_generated.rs")).expect("read v2 gen");
    assert!(merged_gen.contains("BtnSave"));
    assert!(merged_gen.contains("BtnExport"));
    assert!(merged_gen.contains("Ops Console v2"));

    let merged_handlers = fs::read_to_string(&handlers_path).expect("read v2 handlers");
    assert!(
        merged_handlers.contains("btn_save::persisted_custom"),
        "user custom handler edit was lost!\n{merged_handlers}"
    );
    assert!(merged_handlers.contains("CUSTOM_USER_BUSINESS_LOGIC_KEEP"));
    assert!(
        merged_handlers.contains("pub fn handle_btn_export("),
        "new v2 generated handler missing!\n{merged_handlers}"
    );

    let merged_state = fs::read_to_string(&state_path).expect("read v2 state");
    assert!(merged_state.contains("pub custom_operator_id: String,"));

    let merged_tests =
        fs::read_to_string(work.join("tests/ops_console_generated_tests.rs")).expect("read tests");
    assert!(merged_tests.contains("btn_export"));
    assert!(merged_tests.contains("PermissionPolicy"));

    // Step 3: Conflict detection — developer modifies the exact `handle_btn_export` signature/body
    // line while schema v3 replaces `btn_export` with `btn_archive` on the overlapping region!
    let conflict_user_handlers = merged_handlers.replace(
        "    state.last_action = String::from(\"btn_export\");",
        "    state.last_action = String::from(\"btn_export::user_edited_same_line\");",
    );
    assert_ne!(merged_handlers, conflict_user_handlers);
    fs::write(&handlers_path, &conflict_user_handlers).expect("write conflicting user handlers");

    let r3 = run_3way_codegen(DSL_V3_CONFLICT, &work, false).expect("v3 conflict codegen");
    assert!(
        r3.conflicts.iter().any(|c| c == "src/handlers.rs"),
        "expected conflict in src/handlers.rs, got {:?}",
        r3.conflicts
    );
    let conflicted_text = fs::read_to_string(&handlers_path).expect("read conflicted handlers");
    assert!(conflicted_text.contains("<<<<<<< USER"));
    assert!(conflicted_text.contains("======="));
    assert!(conflicted_text.contains(">>>>>>> GENERATED"));
    assert!(conflicted_text.contains("btn_export::user_edited_same_line"));
    assert!(conflicted_text.contains("handle_btn_archive"));

    // Direct overlapping-line merge unit assertion
    let direct_conflict = three_way_merge_lines(
        "fn f() {\n    let x = 1;\n}\n",
        "fn f() {\n    let x = 10;\n}\n",
        "fn f() {\n    let x = 20;\n}\n",
    );
    assert!(matches!(
        direct_conflict,
        MergeOutcome::Conflict {
            conflict_count: 1,
            ..
        }
    ));

    // Negative controls: unsafe `..` traversal & invalid DSL refused
    let bad_path = Path::new("target/../escape_attempt");
    let err_path = run_3way_codegen(DSL_V1, bad_path, true).expect_err("must reject '..'");
    assert!(err_path.contains("traversal") || err_path.contains(".."));

    let err_dsl = run_3way_codegen("screen broken { !!!", &work, true).expect_err("invalid DSL");
    assert!(err_dsl.contains("DSL compilation failed") || err_dsl.contains("0 screens"));

    // Emit canonical deterministic receipt to `proofs/codegen/vux_3way_merge_codegen.json`
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");
    let receipt_path = workspace_root.join("proofs/codegen/vux_3way_merge_codegen.json");
    if let Some(parent) = receipt_path.parent() {
        fs::create_dir_all(parent).expect("mkdir proofs/codegen");
    }
    let payload = json!({
        "schema_version": CODEGEN_SCHEMA_VERSION,
        "gate_id": "VUX-SPEC-13-P3-3WAY-MERGE-CODEGEN",
        "v1_initial": {
            "dsl_sha256": r1.dsl_sha256,
            "generated_files": r1.generated_files,
            "clean_merges": r1.clean_merges,
            "conflicts": r1.conflicts,
            "deterministic_payload_sha256": r1.deterministic_payload_sha256,
        },
        "v2_disjoint_clean_merge": {
            "dsl_sha256": r2.dsl_sha256,
            "generated_files": r2.generated_files,
            "clean_merges": r2.clean_merges,
            "conflicts": r2.conflicts,
            "user_handler_preserved": true,
            "user_state_preserved": true,
            "new_handler_merged": true,
            "new_test_stub_merged": true,
            "check_only_zero_disk_mutation": true,
            "deterministic_payload_sha256": r2.deterministic_payload_sha256,
        },
        "v3_overlapping_conflict": {
            "dsl_sha256": r3.dsl_sha256,
            "conflicts": r3.conflicts,
            "conflict_markers_emitted": true,
            "expected_cli_exit_code": 2,
            "deterministic_payload_sha256": r3.deterministic_payload_sha256,
        },
        "security_negative_controls": {
            "parent_dir_traversal_refused": true,
            "invalid_dsl_refused": true,
        },
        "passed": true
    });
    let payload_canon = serde_json::to_vec(&payload).expect("canon json");
    let receipt_sha = sha256_hex(&payload_canon);
    let final_doc = json!({
        "receipt": payload,
        "deterministic_receipt_sha256": receipt_sha,
    });
    fs::write(
        &receipt_path,
        format!("{}\n", serde_json::to_string_pretty(&final_doc).unwrap()),
    )
    .expect("write codegen receipt");

    let _ = fs::remove_dir_all(&work);
}
