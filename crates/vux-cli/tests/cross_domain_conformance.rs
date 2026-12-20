//! Milestone M4 — Cross-Domain Conformance, Zero-Leakage Static Audit & Rubric B Gate (`VUX-SPEC-11`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use vux_math::{MotionProfile, OklchColor, Vec3};
use vux_present3d::{NodePayload, Present3dApp, Present3dMsg};
use vux_runtime::AppTestHarness;
use vux_semantic::{
    Analytical3DScene, CameraPose3D, ChoreographyClock, CommandRegistry, FieldSpec, FieldValue,
    FocusTrapStack, FormModel, GridItemSpec, GridSpec, PerceptualFocusRig, ScaleMapping,
    SemanticCoord, SemanticFieldKind, SemError, SpatialGraph, StreamingRingBuffer, UndoStack,
    lower_form_to_element, norm_zero_f64, project_scene_to_vector_canvas, solve_responsive_grid,
    verify_semantic_dataviz, verify_semantic_form, verify_semantic_grid, verify_semantic_motion,
    verify_semantic_navigation,
};
use vux_viz3d::{Viz3dApp, Viz3dMode, Viz3dMsg};
use vux_web::{WebMsg, WebReplacementApp};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if !dir.exists() {
        return;
    }
    for entry in std::fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    out.sort();
}

/// Single-pass Rust lexer stripping comments and string/char literals (mirrors `audit_workflows.py`).
fn strip_rust_comments_and_strings(src: &str) -> String {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0usize;

    while i < n {
        let ch = bytes[i] as char;
        let nxt = if i + 1 < n { bytes[i + 1] as char } else { '\0' };

        // Line comment
        if ch == '/' && nxt == '/' {
            i += 2;
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        // Nested block comment
        if ch == '/' && nxt == '*' {
            let mut depth = 1usize;
            i += 2;
            while i < n && depth > 0 {
                if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < n && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }

        // Raw string literal r#"..."#
        if matches!(ch, 'r' | 'b' | 'c') {
            let mut j = i;
            if matches!(ch, 'b' | 'c') && j + 1 < n && bytes[j + 1] == b'r' {
                j += 1;
            }
            if bytes[j] == b'r' {
                let prev_ok = i == 0
                    || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
                if prev_ok {
                    let mut k = j + 1;
                    let mut hashes = 0usize;
                    while k < n && bytes[k] == b'#' {
                        hashes += 1;
                        k += 1;
                    }
                    if k < n && bytes[k] == b'"' {
                        k += 1;
                        let end_delim = format!("\"{}", "#".repeat(hashes));
                        if let Some(rel) = src[k..].find(&end_delim) {
                            out.push_str("\"\"");
                            i = k + rel + end_delim.len();
                            continue;
                        }
                    }
                }
            }
        }

        // String literal
        if ch == '"' {
            i += 1;
            while i < n {
                if bytes[i] == b'\\' {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push_str("\"\"");
            continue;
        }

        // Char literal vs lifetime
        if ch == '\'' {
            if i + 2 < n && bytes[i + 1] == b'\\' {
                let mut k = i + 3;
                while k < n && bytes[k] != b'\'' && bytes[k] != b'\n' {
                    k += 1;
                }
                if k < n && bytes[k] == b'\'' {
                    out.push_str("''");
                    i = k + 1;
                    continue;
                }
            } else if i + 2 < n && bytes[i + 2] == b'\'' && bytes[i + 1] != b'\n' {
                out.push_str("''");
                i += 3;
                continue;
            }
        }

        let rest = &src[i..];
        let c = rest.chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

fn contains_word(haystack: &str, word: &str) -> bool {
    let mut start = 0usize;
    while let Some(pos) = haystack[start..].find(word) {
        let abs = start + pos;
        let before_ok = abs == 0
            || !haystack[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let after = abs + word.len();
        let after_ok = after >= haystack.len()
            || !haystack[after..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        if before_ok && after_ok {
            return true;
        }
        start = abs + word.len();
    }
    false
}

#[derive(Debug, Clone)]
struct ParsedDep {
    table: String,
    name: String,
    path: Option<String>,
    has_git_or_registry: bool,
}

fn parse_cargo_deps(manifest_text: &str) -> Vec<ParsedDep> {
    let mut out = Vec::new();
    let mut cur_table = String::new();
    let mut buf = String::new();
    let mut brace_depth = 0i32;

    let flush_entry = |table: &str, entry: &str, out: &mut Vec<ParsedDep>| {
        let is_dep_table = table == "dependencies"
            || table == "dev-dependencies"
            || table == "build-dependencies"
            || table.ends_with(".dependencies")
            || table.ends_with(".dev-dependencies")
            || table.ends_with(".build-dependencies");
        if !is_dep_table {
            return;
        }
        let Some((lhs, rhs)) = entry.split_once('=') else {
            return;
        };
        let name = lhs.trim().trim_matches('"').to_string();
        if name.is_empty() {
            return;
        }
        let rhs_trim = rhs.trim();
        let path = if let Some(idx) = rhs_trim.find("path") {
            let after = &rhs_trim[idx + 4..];
            if let Some(eq) = after.find('=') {
                let val = after[eq + 1..].trim_start();
                if let Some(stripped) = val.strip_prefix('"') {
                    stripped.split('"').next().map(String::from)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        let has_git_or_registry = rhs_trim.contains("git =")
            || rhs_trim.contains("git=")
            || rhs_trim.contains("registry =")
            || rhs_trim.contains("registry=");
        out.push(ParsedDep {
            table: table.to_string(),
            name,
            path,
            has_git_or_registry,
        });
    };

    for raw_line in manifest_text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if brace_depth == 0 && line.starts_with('[') && line.ends_with(']') {
            if !buf.is_empty() {
                flush_entry(&cur_table, &buf, &mut out);
                buf.clear();
            }
            cur_table = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        if !buf.is_empty() {
            buf.push(' ');
        }
        buf.push_str(line);
        for c in line.chars() {
            match c {
                '{' => brace_depth += 1,
                '}' => brace_depth -= 1,
                _ => {}
            }
        }
        if brace_depth <= 0 {
            brace_depth = 0;
            flush_entry(&cur_table, &buf, &mut out);
            buf.clear();
        }
    }
    if !buf.is_empty() {
        flush_entry(&cur_table, &buf, &mut out);
    }
    out
}

fn check_static_zero_leakage_and_isolation(root: &Path) -> Result<(), String> {
    // 1. Forbidden domain terms in crates/vux-semantic/src/**/*.rs
    let banned = [
        "bootstrap",
        "powerpoint",
        "slide_deck",
        "flamegraph",
        "telemetry",
        "presentronslide",
    ];
    let mut sem_files = Vec::new();
    collect_rs_files(&root.join("crates/vux-semantic/src"), &mut sem_files);
    if sem_files.is_empty() {
        return Err(String::from("No source files found in crates/vux-semantic/src"));
    }
    for rs in &sem_files {
        let text = std::fs::read_to_string(rs).map_err(|e| format!("read {}: {e}", rs.display()))?;
        let lower = text.to_ascii_lowercase();
        for tok in banned {
            if lower.contains(tok) {
                return Err(format!(
                    "Domain leakage: forbidden token '{tok}' found in {}",
                    rs.display()
                ));
            }
        }
    }

    // 2. Cargo.toml zero external deps & zero cross-domain edges
    let crates = ["vux-semantic", "vux-web", "vux-viz3d", "vux-present3d"];
    let domain_crates: BTreeSet<&str> = ["vux-web", "vux-viz3d", "vux-present3d"].into_iter().collect();
    let allowed_workspace_crates: BTreeSet<&str> = [
        "vux-math",
        "vux-font",
        "vux-bsp",
        "vux-splat",
        "vux-render",
        "vux-html",
        "vux-dsl",
        "vux-runtime",
        "vux-semantic",
    ]
    .into_iter()
    .collect();

    for crate_name in crates {
        let manifest_path = root.join("crates").join(crate_name).join("Cargo.toml");
        let manifest_text = std::fs::read_to_string(&manifest_path)
            .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
        let deps = parse_cargo_deps(&manifest_text);
        for d in deps {
            if d.has_git_or_registry || d.path.is_none() {
                return Err(format!(
                    "External dependency '{}' in {} [{}]",
                    d.name,
                    manifest_path.display(),
                    d.table
                ));
            }
            if domain_crates.contains(d.name.as_str()) {
                return Err(format!(
                    "Cross-domain dependency '{}' in {} [{}]",
                    d.name,
                    manifest_path.display(),
                    d.table
                ));
            }
            if !allowed_workspace_crates.contains(d.name.as_str()) {
                return Err(format!(
                    "Disallowed dependency '{}' in {} [{}]",
                    d.name,
                    manifest_path.display(),
                    d.table
                ));
            }
        }
    }

    // 3. #![forbid(unsafe_code)] + zero unsafe keywords across all 4 new crates
    for crate_name in crates {
        let crate_dir = root.join("crates").join(crate_name);
        let lib_rs = crate_dir.join("src/lib.rs");
        let lib_src =
            std::fs::read_to_string(&lib_rs).map_err(|e| format!("read {}: {e}", lib_rs.display()))?;
        let lib_clean = strip_rust_comments_and_strings(&lib_src);
        if !lib_clean.contains("#![forbid(unsafe_code)]") {
            return Err(format!("Missing #![forbid(unsafe_code)] in {}", lib_rs.display()));
        }

        let mut crate_rs = Vec::new();
        collect_rs_files(&crate_dir.join("src"), &mut crate_rs);
        collect_rs_files(&crate_dir.join("tests"), &mut crate_rs);
        for rs in crate_rs {
            let src =
                std::fs::read_to_string(&rs).map_err(|e| format!("read {}: {e}", rs.display()))?;
            let clean = strip_rust_comments_and_strings(&src);
            if contains_word(&clean, "unsafe") {
                return Err(format!("Unsafe keyword found in {}", rs.display()));
            }
        }
    }

    // 4. Zero cross-domain source imports + zero duplicated core semantic definitions in domain crates
    let duplicate_defs = [
        "fn solve_responsive_grid",
        "pub struct WizardFsm",
        "fn project_scene_to_vector_canvas",
        "pub struct SpatialGraph",
        "pub struct ChoreographyClock",
        "fn index_element_ids",
        "struct ViewportBasis",
    ];
    for dom in ["vux-web", "vux-viz3d", "vux-present3d"] {
        let mut dom_files = Vec::new();
        collect_rs_files(&root.join("crates").join(dom).join("src"), &mut dom_files);
        for rs in dom_files {
            let src =
                std::fs::read_to_string(&rs).map_err(|e| format!("read {}: {e}", rs.display()))?;
            for sibling in ["vux_web", "vux_viz3d", "vux_present3d"] {
                let self_ident = dom.replace('-', "_");
                if sibling != self_ident && src.contains(sibling) {
                    return Err(format!(
                        "Cross-domain reference '{sibling}' in {}",
                        rs.display()
                    ));
                }
            }
            for def in duplicate_defs {
                if src.contains(def) {
                    return Err(format!(
                        "Duplicated core semantic solver '{def}' found in {}",
                        rs.display()
                    ));
                }
            }
        }
    }

    // 5. Verify Cargo.lock package blocks for the 4 new crates have zero `source =` (local workspace only)
    let lock_text = std::fs::read_to_string(root.join("Cargo.lock"))
        .map_err(|e| format!("read Cargo.lock: {e}"))?;
    for block in lock_text.split("[[package]]") {
        let name_line = block
            .lines()
            .find(|l| l.trim_start().starts_with("name = "))
            .unwrap_or("");
        for pkg in crates {
            let expected = format!("name = \"{pkg}\"");
            if name_line.trim() == expected && block.contains("source = ") {
                return Err(format!("Cargo.lock entry for '{pkg}' has external source"));
            }
        }
    }

    Ok(())
}

#[test]
fn m4_01_static_zero_leakage_and_isolation_audit() {
    let root = workspace_root();
    check_static_zero_leakage_and_isolation(&root).expect("static zero-leakage & isolation audit");
}

#[test]
fn m4_02_cross_domain_shared_contracts_and_no_duplication() {
    // Exercise all 3 domain apps side-by-side in AppTestHarness & assert shared vux_semantic usage
    // 1. Domain 1: WebReplacementApp
    let mut h_web = AppTestHarness::new(WebReplacementApp::new(), 1280, 800);
    let web_audit = h_web.audit_ux();
    assert!(web_audit.passed, "WebReplacementApp UX audit failed: {:?}", web_audit.violations);
    let web_svg = h_web.export_tier0_svg(false);
    assert!(!web_svg.contains("<text") && !web_svg.contains("<image"));

    // Verify WebReplacementApp shares vux_semantic types directly
    let web_container = h_web.app().build_web_container();
    let web_grid_spec = web_container.to_grid_spec();
    let _: GridSpec = web_grid_spec;
    let _: &FormModel = &h_web.app().wizard.form;
    let _: &ChoreographyClock = &h_web.app().clock;
    let _: &PerceptualFocusRig = &h_web.app().focus_rig;
    let _: &CommandRegistry = &h_web.app().commands;
    let _: &FocusTrapStack = &h_web.app().focus_traps;
    let _: &UndoStack<_> = &h_web.app().undo_stack;
    h_web.send(WebMsg::ToggleWireframe);
    assert!(h_web.app().wireframe);

    // 2. Domain 2: Viz3dApp
    let mut h_viz = AppTestHarness::new(Viz3dApp::new_with_dataset_size(10_000), 1280, 800);
    let viz_audit = h_viz.audit_ux();
    assert!(viz_audit.passed, "Viz3dApp UX audit failed: {:?}", viz_audit.violations);
    let viz_svg = h_viz.export_tier0_svg(false);
    assert!(!viz_svg.contains("<text") && !viz_svg.contains("<image"));

    // Verify Viz3dApp shares vux_semantic types directly
    let _: &Analytical3DScene = &h_viz.app().cached_scene;
    let _: &FormModel = &h_viz.app().inspector_form;
    let _: &ChoreographyClock = &h_viz.app().clock;
    let _: &PerceptualFocusRig = &h_viz.app().focus_rig;
    let _: &CommandRegistry = &h_viz.app().commands;
    let _: &FocusTrapStack = &h_viz.app().focus_traps;
    let _: &StreamingRingBuffer<_> = &h_viz.app().telemetry.samples;
    h_viz.send(Viz3dMsg::SetMode(Viz3dMode::Telemetry));
    assert!(verify_semantic_dataviz(&h_viz.app().cached_scene, 640.0, 480.0).passed);

    // 3. Domain 3: Present3dApp
    let mut h_pres = AppTestHarness::new(Present3dApp::default(), 1280, 800);
    let pres_audit = h_pres.audit_ux();
    assert!(pres_audit.passed, "Present3dApp UX audit failed: {:?}", pres_audit.violations);
    let pres_svg = h_pres.export_tier0_svg(false);
    assert!(!pres_svg.contains("<text") && !pres_svg.contains("<image"));

    // Verify Present3dApp shares vux_semantic types directly (including embedded Analytical3DScene + FormModel)
    let pres_spatial: SpatialGraph = h_pres.app().graph.to_spatial_graph();
    let _: &FormModel = &h_pres.app().author_form;
    let _: &ChoreographyClock = &h_pres.app().choreographer.clock;
    let _: &PerceptualFocusRig = &h_pres.app().choreographer.focus_rig;
    let _: &CommandRegistry = &h_pres.app().commands;
    let _: &FocusTrapStack = &h_pres.app().focus_traps;
    let _: &UndoStack<_> = &h_pres.app().graph.undo_stack;
    assert!(verify_semantic_navigation(&pres_spatial).passed);

    // Navigate to embedded 3D scene node & embedded widget node in Present3dApp
    h_pres.send(Present3dMsg::Next);
    h_pres.send(Present3dMsg::StepChoreography(1.0));
    h_pres.send(Present3dMsg::Next);
    h_pres.send(Present3dMsg::StepChoreography(1.0));
    let active_node = h_pres.app().graph.node(&h_pres.app().navigator.current).unwrap();
    match &active_node.payload {
        NodePayload::EmbeddedScene { scene, .. } => {
            assert!(verify_semantic_dataviz(scene.as_ref(), 640.0, 480.0).passed);
        }
        NodePayload::EmbeddedWidget { form, .. } => {
            assert!(verify_semantic_form(form, None).passed);
        }
        NodePayload::Narrative { .. } => {}
    }

    // All 3 apps produce distinct, non-empty AccessKit trees
    assert!(!h_web.build_a11y().nodes.is_empty());
    assert!(!h_viz.build_a11y().nodes.is_empty());
    assert!(!h_pres.build_a11y().nodes.is_empty());
}

#[test]
fn m4_03_automated_rubric_b_verification_gate() {
    let root = workspace_root();
    let mut disqualifiers: Vec<&'static str> = Vec::new();

    // B1 (25%): Zero Domain Leakage (IEEE 1016)
    let static_res = check_static_zero_leakage_and_isolation(&root);
    let b1 = if static_res.is_ok() {
        100.0
    } else {
        disqualifiers.push("Domain leakage or isolation failure");
        0.0
    };

    // B2 (25%): Cross-Domain Reuse & Zero Duplication
    let web_app = WebReplacementApp::new();
    let viz_app = Viz3dApp::new_with_dataset_size(1_000);
    let pres_app = Present3dApp::default();
    let grid_spec = GridSpec {
        columns: 8,
        ..Default::default()
    };
    let items = vec![GridItemSpec::new("col_a", 4), GridItemSpec::new("col_b", 4)];
    let solved = solve_responsive_grid(&grid_spec, &items, 1280.0).unwrap();
    let shared_types_ok = solved.len() == 2
        && !web_app.commands.all().is_empty()
        && !viz_app.commands.all().is_empty()
        && !pres_app.commands.all().is_empty()
        && verify_semantic_navigation(&pres_app.graph.to_spatial_graph()).passed
        && verify_semantic_dataviz(&viz_app.cached_scene, 640.0, 480.0).passed;
    let b2 = if shared_types_ok && static_res.is_ok() {
        100.0
    } else {
        disqualifiers.push("Cross-domain reuse check failed");
        0.0
    };

    // B3 (15%): IEEE 754-2019 Numerical Conditioning
    let nan_grid = matches!(
        solve_responsive_grid(&grid_spec, &items, f64::NAN),
        Err(SemError::NonFiniteInput { .. })
    );
    let inf_scale = matches!(
        ScaleMapping::new_linear(0.0, f64::INFINITY, 0.0, 1.0),
        Err(SemError::NonFiniteInput { .. })
    );
    let nan_coord = matches!(
        SemanticCoord::new([0, 0, 0], Vec3::new(f64::NAN, 0.0, 0.0), vec![]),
        Err(SemError::NonFiniteInput { .. })
    );
    let nan_cam = matches!(
        CameraPose3D {
            eye: Vec3::new(f64::INFINITY, 0.0, 0.0),
            ..CameraPose3D::default()
        }
        .validate(),
        Err(SemError::NonFiniteInput { .. })
    );
    let neg_zero_ok = norm_zero_f64(-0.0).to_bits() == 0.0f64.to_bits();
    let mut form = FormModel::new(vec![FieldSpec::new(
        "s",
        "Secret",
        SemanticFieldKind::MaskedSecret,
        FieldValue::Text(String::from("Pass1234")),
    )])
    .unwrap();
    let nan_form = matches!(
        form.set_value("s", FieldValue::Number(f64::NAN)),
        Err(SemError::NonFiniteInput { .. })
    );
    let b3 = if nan_grid && inf_scale && nan_coord && nan_cam && neg_zero_ok && nan_form {
        100.0
    } else {
        disqualifiers.push("IEEE 754-2019 conditioning check failed");
        0.0
    };

    // B4 (20%): Pre-Render Gate & Accessibility Readiness (valid pass + negative controls fail)
    let valid_grid = verify_semantic_grid(&grid_spec, &items, 1280.0).passed;
    let invalid_0x0 = !verify_semantic_grid(&grid_spec, &items, 0.0).passed;
    let valid_form = verify_semantic_form(
        &form,
        Some((
            OklchColor::new(0.95, 0.01, 0.0, 1.0),
            OklchColor::new(0.16, 0.02, 4.4, 1.0),
        )),
    )
    .passed;
    let bad_contrast_form = !verify_semantic_form(
        &form,
        Some((
            OklchColor::new(0.45, 0.01, 0.0, 1.0),
            OklchColor::new(0.42, 0.01, 0.0, 1.0),
        )),
    )
    .passed;
    let mut still_rig = PerceptualFocusRig::default();
    still_rig.display.motion_profile = MotionProfile::Still;
    let still_zero_pass = verify_semantic_motion(&still_rig, None, 0.0, false).passed;
    let still_nonzero_fail = !verify_semantic_motion(&still_rig, None, 5.0, false).passed;
    let zero_canvas_fail = !verify_semantic_dataviz(&Analytical3DScene::default(), 0.0, 0.0).passed;
    let _ = project_scene_to_vector_canvas(&Analytical3DScene::default(), 320.0, 240.0, true).unwrap();
    let _ = lower_form_to_element(&form, None, "go", "Go");
    let disconnected = SpatialGraph::new(2, "missing");
    let disconnected_fail = !verify_semantic_navigation(&disconnected).passed;

    let b4 = if valid_grid
        && invalid_0x0
        && valid_form
        && bad_contrast_form
        && still_zero_pass
        && still_nonzero_fail
        && zero_canvas_fail
        && disconnected_fail
    {
        100.0
    } else {
        disqualifiers.push("Pre-render semantic gate failed negative controls");
        0.0
    };

    // B5 (15%): Clean-Room & Zero-Unsafe Compliance
    let b5 = if static_res.is_ok() {
        100.0
    } else {
        disqualifiers.push("Clean-room or unsafe compliance failed");
        0.0
    };

    let total = 0.25 * b1 + 0.25 * b2 + 0.15 * b3 + 0.20 * b4 + 0.15 * b5;
    assert!(
        disqualifiers.is_empty(),
        "Rubric B disqualifiers: {disqualifiers:?} (static={static_res:?})"
    );
    assert!(
        total >= 90.0,
        "Rubric B score {total:.2} < 90.0 (B1={b1}, B2={b2}, B3={b3}, B4={b4}, B5={b5})"
    );
}
