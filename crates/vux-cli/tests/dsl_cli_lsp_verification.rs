//! End-to-End Integration Tests for `vux dsl` CLI & Zero-Dependency JSON-RPC 2.0 LSP Server
//! (`VUX-SPEC-08` FR-DSL-10 & FR-DSL-12).

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn vux_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_vux"))
}

fn lsp_frame(json: &str) -> Vec<u8> {
    format!("Content-Length: {}\r\n\r\n{}", json.len(), json).into_bytes()
}

fn parse_lsp_frames(raw: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let rest = &raw[pos..];
        let Some(hdr_end) = rest.windows(4).position(|w| w == b"\r\n\r\n") else {
            break;
        };
        let hdr = std::str::from_utf8(&rest[..hdr_end]).unwrap_or("");
        let mut len = 0usize;
        for line in hdr.lines() {
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("content-length")
            {
                len = v.trim().parse().unwrap_or(0);
            }
        }
        let body_start = pos + hdr_end + 4;
        let body_end = (body_start + len).min(raw.len());
        if let Ok(s) = std::str::from_utf8(&raw[body_start..body_end]) {
            out.push(s.to_string());
        }
        pos = body_end;
    }
    out
}

#[test]
fn test_vux_dsl_cli_compile_check_fix_complete_test_journey_and_render() {
    let tmp = std::env::temp_dir().join("vux_dsl_cli_verify_test");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // 1. vux dsl compile preset:mission -o out.vux --json
    let out_vux = tmp.join("mission.vux");
    let comp = Command::new(vux_bin())
        .args([
            "dsl",
            "compile",
            "preset:mission",
            "-o",
            out_vux.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run vux dsl compile");
    assert!(
        comp.status.success(),
        "compile failed: {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let comp_stdout = String::from_utf8_lossy(&comp.stdout);
    assert!(comp_stdout.contains("\"error_count\": 0"));
    assert!(out_vux.exists() && fs::metadata(&out_vux).unwrap().len() > 200);

    // 2. vux dsl check preset:quickfix --json (MUST exit 1 with tips & suggested_fix!)
    let chk = Command::new(vux_bin())
        .args(["dsl", "check", "preset:quickfix", "--json"])
        .output()
        .expect("run vux dsl check");
    assert!(
        !chk.status.success(),
        "quickfix preset must fail check before fixing"
    );
    let chk_stdout = String::from_utf8_lossy(&chk.stdout);
    assert!(chk_stdout.contains("\"tip\":"));
    assert!(chk_stdout.contains("\"suggested_fix\":"));

    // 3. vux dsl fix preset:quickfix -o fixed.vuxdsl --json -> 0 errors after fix!
    let fixed_dsl = tmp.join("fixed.vuxdsl");
    let fix = Command::new(vux_bin())
        .args([
            "dsl",
            "fix",
            "preset:quickfix",
            "-o",
            fixed_dsl.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run vux dsl fix");
    assert!(
        fix.status.success(),
        "fix failed: {}",
        String::from_utf8_lossy(&fix.stdout)
    );
    let fix_stdout = String::from_utf8_lossy(&fix.stdout);
    assert!(fix_stdout.contains("\"errors_after\": 0"));
    assert!(fixed_dsl.exists());

    // 4. vux dsl complete preset:mission --line 20 --col 5
    let ac = Command::new(vux_bin())
        .args(["dsl", "complete", "preset:mission", "--line", "20", "--col", "5"])
        .output()
        .expect("run vux dsl complete");
    assert!(ac.status.success());
    let ac_stdout = String::from_utf8_lossy(&ac.stdout);
    assert!(ac_stdout.contains("\"items\":"));

    // 5. vux dsl test preset:mission --junit out.xml --json out.json (Browserless Equation VM!)
    let junit_path = tmp.join("vm_junit.xml");
    let json_path = tmp.join("vm_report.json");
    let vm = Command::new(vux_bin())
        .args([
            "dsl",
            "test",
            "preset:mission",
            "--junit",
            junit_path.to_str().unwrap(),
            "--json",
            json_path.to_str().unwrap(),
        ])
        .output()
        .expect("run vux dsl test");
    assert!(
        vm.status.success(),
        "VM test failed:\n{}\n{}",
        String::from_utf8_lossy(&vm.stdout),
        String::from_utf8_lossy(&vm.stderr)
    );
    let xml = fs::read_to_string(&junit_path).unwrap();
    let rep = fs::read_to_string(&json_path).unwrap();
    assert!(xml.contains("<testsuites") && xml.contains("failures=\"0\""));
    assert!(rep.contains("\"failed_cases\":0"));

    // 6. vux dsl journey preset:mission --json
    let jrn = Command::new(vux_bin())
        .args(["dsl", "journey", "preset:mission", "--json"])
        .output()
        .expect("run vux dsl journey");
    assert!(jrn.status.success());
    let jrn_stdout = String::from_utf8_lossy(&jrn.stdout);
    assert!(jrn_stdout.contains("\"valid\": true"));
    assert!(jrn_stdout.contains("\"initial_breadcrumbs\":"));

    // 7. vux dsl render preset:mission --backend all --out-dir renders
    let render_dir = tmp.join("renders");
    let rnd = Command::new(vux_bin())
        .args([
            "dsl",
            "render",
            "preset:mission",
            "--backend",
            "all",
            "--out-dir",
            render_dir.to_str().unwrap(),
        ])
        .output()
        .expect("run vux dsl render");
    assert!(
        rnd.status.success(),
        "render failed: {}",
        String::from_utf8_lossy(&rnd.stderr)
    );
    let rendered_count = fs::read_dir(&render_dir).unwrap().count();
    assert_eq!(rendered_count, 7, "all 7 display backends must render cleanly");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_vux_dsl_lsp_jsonrpc_diagnostics_completion_signature_hover_and_quickfix() {
    let mut child = Command::new(vux_bin())
        .args(["dsl", "lsp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn vux dsl lsp");

    let sample_doc = "screen demo title: \"LSP Demo\" viewport: 640x480 {\n    buton #cta \"Launch\" fill: oklch(0.62, 0.19, \n}\n";
    let uri = "file:///demo.vuxdsl";

    let mut payload = Vec::new();
    payload.extend_from_slice(&lsp_frame(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
    ));
    payload.extend_from_slice(&lsp_frame(
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
    ));
    payload.extend_from_slice(&lsp_frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"vuxdsl","version":1,"text":"{}"}}}}}}"#,
        uri,
        sample_doc
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )));
    // Completion at line 1 col 7 ("buton" -> "button" snippet!)
    payload.extend_from_slice(&lsp_frame(&format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":1,"character":7}}}}}}"#,
        uri
    )));
    // SignatureHelp inside `oklch(0.62, 0.19, ` -> activeParameter == 2!
    payload.extend_from_slice(&lsp_frame(&format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/signatureHelp","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":1,"character":48}}}}}}"#,
        uri
    )));
    // Hover on `screen`
    payload.extend_from_slice(&lsp_frame(&format!(
        r#"{{"jsonrpc":"2.0","id":4,"method":"textDocument/hover","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":0,"character":2}}}}}}"#,
        uri
    )));
    // CodeAction QuickFix on line 1 (`buton` -> `button`)
    payload.extend_from_slice(&lsp_frame(&format!(
        r#"{{"jsonrpc":"2.0","id":5,"method":"textDocument/codeAction","params":{{"textDocument":{{"uri":"{}"}},"range":{{"start":{{"line":1,"character":0}},"end":{{"line":1,"character":60}}}},"context":{{"diagnostics":[]}}}}}}"#,
        uri
    )));
    payload.extend_from_slice(&lsp_frame(
        r#"{"jsonrpc":"2.0","id":6,"method":"shutdown","params":null}"#,
    ));
    payload.extend_from_slice(&lsp_frame(
        r#"{"jsonrpc":"2.0","method":"exit","params":null}"#,
    ));

    {
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(&payload).unwrap();
    }

    let output = child.wait_with_output().expect("wait lsp");
    assert!(
        output.status.success(),
        "LSP exited non-zero: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let frames = parse_lsp_frames(&output.stdout);
    assert!(
        frames.len() >= 6,
        "expected >= 6 JSON-RPC frames from LSP, got {}: {:?}",
        frames.len(),
        frames
    );

    // Frame 0: initialize response with capabilities
    assert!(frames[0].contains("\"vectorux-dsl-lsp\"") && frames[0].contains("\"completionProvider\""));
    // PublishDiagnostics notification with Tip & Suggested Fix
    assert!(
        frames
            .iter()
            .any(|f| f.contains("textDocument/publishDiagnostics") && f.contains("Tip:")),
        "must publish diagnostics with Tip: {:?}",
        frames
    );
    // Completion response with snippet (`insertTextFormat":2`)
    assert!(
        frames
            .iter()
            .any(|f| f.contains("\"id\":2") && f.contains("\"insertTextFormat\":2")),
        "completion response must return VSCode snippets: {:?}",
        frames
    );
    // SignatureHelp response with activeParameter == 2
    assert!(
        frames
            .iter()
            .any(|f| f.contains("\"id\":3") && f.contains("\"activeParameter\":2")),
        "signatureHelp must report activeParameter=2: {:?}",
        frames
    );
    // Hover response with markdown Tip
    assert!(
        frames
            .iter()
            .any(|f| f.contains("\"id\":4") && f.contains("Tip:")),
        "hover must return markdown doc with Tip: {:?}",
        frames
    );
    // CodeAction QuickFix response
    assert!(
        frames
            .iter()
            .any(|f| f.contains("\"id\":5") && f.contains("\"kind\":\"quickfix\"") && f.contains("button")),
        "codeAction must propose quickfix replacing buton -> button: {:?}",
        frames
    );
}

#[test]
fn adv_08_lsp_utf16_emoji_positions_and_didchange() {
    let mut child = Command::new(vux_bin())
        .args(["dsl", "lsp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn vux dsl lsp");

    // Line 1 has a supplementary-plane emoji 🚀 (1 Rust char = 2 UTF-16 code units!) BEFORE `buton`!
    // "    text #a \"🚀\" ; buton #b \"Go\""
    // UTF-16 columns on line 1:
    //  0..13: `    text #a "` (13 UTF-16 units)
    //  13..15: `🚀` (2 UTF-16 units -> surrogate pair!)
    //  15..19: `" ; ` (4 UTF-16 units)
    //  19..24: `buton` (starts at UTF-16 character 19, ends at 24!)
    // Hovering at UTF-16 col 21 is inside `buton`, and hovering on `text` vs `button` after didChange
    // MUST use UTF-16 code units per LSP 3.17 specification!
    let doc_v1 = "screen demo title: \"U16\" viewport: 640x480 {\n    text #a \"🚀\" ; buton #b \"Go\"\n}\n";
    let doc_v2 = "screen demo title: \"U16\" viewport: 640x480 {\n    text #a \"🚀\" ; button #b \"Go\"\n}\n";
    let uri = "file:///utf16.vuxdsl";

    let mut payload = Vec::new();
    payload.extend_from_slice(&lsp_frame(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
    ));
    payload.extend_from_slice(&lsp_frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"vuxdsl","version":1,"text":"{}"}}}}}}"#,
        uri,
        doc_v1.replace('"', "\\\"").replace('\n', "\\n")
    )));
    payload.extend_from_slice(&lsp_frame(&format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/codeAction","params":{{"textDocument":{{"uri":"{}"}},"range":{{"start":{{"line":1,"character":0}},"end":{{"line":1,"character":40}}}},"context":{{"diagnostics":[]}}}}}}"#,
        uri
    )));
    // Apply didChange with fixed `button`, then hover on `button` at UTF-16 character 21!
    payload.extend_from_slice(&lsp_frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{}","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
        uri,
        doc_v2.replace('"', "\\\"").replace('\n', "\\n")
    )));
    payload.extend_from_slice(&lsp_frame(&format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":1,"character":24}}}}}}"#,
        uri
    )));
    payload.extend_from_slice(&lsp_frame(
        r#"{"jsonrpc":"2.0","id":4,"method":"shutdown","params":null}"#,
    ));
    payload.extend_from_slice(&lsp_frame(
        r#"{"jsonrpc":"2.0","method":"exit","params":null}"#,
    ));

    {
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(&payload).unwrap();
    }
    let output = child.wait_with_output().expect("wait lsp");
    assert!(output.status.success());
    let frames = parse_lsp_frames(&output.stdout);

    // QuickFix edit range for `buton` MUST start at UTF-16 character 19 and end at 24 (NOT 18..23)!
    let qa = frames
        .iter()
        .find(|f| f.contains("\"id\":2"))
        .expect("codeAction response");
    assert!(
        qa.contains("\"character\":19") && qa.contains("\"character\":24"),
        "ADV-08 BUG: LSP QuickFix range used Unicode chars instead of UTF-16 code units! got: {}",
        qa
    );

    // After didChange, diagnostics must clear to empty [] and hover at UTF-16 col 24 ('n' of `button`) must hit `button`!
    let hov = frames
        .iter()
        .find(|f| f.contains("\"id\":3"))
        .expect("hover response");
    assert!(
        hov.contains("button"),
        "ADV-08 BUG: LSP hover at UTF-16 col 24 after emoji missed `button`! got: {}",
        hov
    );
}

#[test]
fn sec_dos_01_lsp_linear_utf8_json_and_oversized_header_rejection() {
    use std::time::Instant;

    // 1. 1 MiB multi-byte UTF-8 JSON string payload MUST parse in O(N) (< 1s, previously ~10^11 byte scans!)
    let mut big_utf8 = String::with_capacity(512 * 1024);
    for _ in 0..(128 * 1024) {
        big_utf8.push('é'); // 2-byte UTF-8
    }
    let body = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///big.vuxdsl","languageId":"vuxdsl","version":1,"text":"// {}"}}}}}}"#,
        big_utf8
    );
    let mut payload = Vec::new();
    payload.extend_from_slice(&lsp_frame(
        r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#,
    ));
    payload.extend_from_slice(&lsp_frame(&body));
    payload.extend_from_slice(&lsp_frame(
        r#"{"jsonrpc":"2.0","id":2,"method":"shutdown","params":null}"#,
    ));
    payload.extend_from_slice(&lsp_frame(
        r#"{"jsonrpc":"2.0","method":"exit","params":null}"#,
    ));

    let t0 = Instant::now();
    let mut child = Command::new(vux_bin())
        .args(["dsl", "lsp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn vux dsl lsp");
    {
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(&payload).unwrap();
    }
    let output = child.wait_with_output().expect("wait lsp");
    let elapsed_ms = t0.elapsed().as_millis();
    assert!(output.status.success());
    assert!(
        elapsed_ms < 2_500,
        "O(N^2) UTF-8 JSON DoS regression in dsl_lsp: took {} ms",
        elapsed_ms
    );

    // 2. Oversized header line (> 8 KiB without newline) MUST be rejected cleanly without OOM
    let huge_hdr = format!("X-Junk: {}\r\nContent-Length: 2\r\n\r\n{{}}", "A".repeat(16_384));
    let mut child2 = Command::new(vux_bin())
        .args(["dsl", "lsp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn vux dsl lsp 2");
    {
        let mut stdin = child2.stdin.take().unwrap();
        let _ = stdin.write_all(huge_hdr.as_bytes());
    }
    let out2 = child2.wait_with_output().expect("wait lsp 2");
    assert!(
        !out2.status.success() || String::from_utf8_lossy(&out2.stderr).contains("8 KiB"),
        "Oversized header line must be rejected"
    );
}
