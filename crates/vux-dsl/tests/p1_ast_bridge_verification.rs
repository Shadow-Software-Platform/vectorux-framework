//! Phase `P1.2` Bidirectional `VUX-DSL` v2 <-> `VuxScreenGraph` AST Bridge, Provenance Lock &
//! Cycle-Safe Multi-File Import Verification (`VUX-SPEC-12` §6 P1).

use std::collections::BTreeMap;
use std::time::Instant;

use vux_dsl::{
    AstEditOp, DslDiagCode, MAX_DSL_IMPORT_DEPTH, MAX_DSL_IMPORT_FILES, SourceOrigin,
    apply_ast_edit, compile_dsl, compile_dsl_with_imports, plan_ast_edit,
};
use vux_math::OklchColor;
use vux_render::{SCREEN_SOR_SCHEMA_VERSION, fractional_index_between};

const SAMPLE_DSL: &str = r#"// Top-level architecture header comment (MUST survive 100% intact)
tokens palette {
  /* Multi-line token comment preserved verbatim */
  primary: oklch(0.62, 0.19, 250, 1.0)
  surface: oklch(0.22, 0.02, 250, 1.0)
}

component ActionCard(title: "Default") {
  rect #card_inner {
    w: 160
    h: 44
  }
}

screen main title: "P1 Studio Test" viewport: 1280x720 {
  // Layout container comment
  row #toolbar {
    x: 24
    y: 16
    w: 600
    h: 56
    gap: 12

    // Primary button using design token
    button #btn_save "Save" {
      x: 32
      y: 24
      w: 120
      h: 40
      fill: $palette.primary
    }

    // Secondary button using direct oklch color
    button #btn_cancel "Cancel" {
      x: 168
      y: 24
      w: 120
      h: 40
      fill: oklch(0.32, 0.04, 250, 1.0)
    }
  }

  // Computed layout expression node
  rect #computed_bar {
    x: 24 + 16
    y: 100
    w: 200
    h: 32
  }

  // Reusable component instance
  ActionCard #hero_card

  // PlantUML Salt wireframe grid
  salt #quick_wire {
    [Confirm] | "Search"
    [X] AutoSync
  }
}
"#;

#[test]
fn p1_all_8_ast_edit_ops_roundtrip_and_preserve_comments_and_tokens() {
    let mut src = SAMPLE_DSL.to_string();

    // 1. Move #btn_cancel
    let b0 = compile_dsl(&src);
    assert!(!b0.has_errors(), "baseline errors: {:?}", b0.diagnostics);
    let main_sc = b0.screens.get("main").expect("main screen");
    assert_eq!(main_sc.graph.schema_version, SCREEN_SOR_SCHEMA_VERSION);
    assert!(
        main_sc
            .graph
            .nodes
            .iter()
            .any(|n| n.source_node_id.as_deref() == Some("main:btn_cancel"))
    );

    src = apply_ast_edit(
        &src,
        &b0,
        &AstEditOp::Move {
            node_id: "#btn_cancel".into(),
            x: 210.0,
            y: 48.0,
        },
    )
    .expect("Move #btn_cancel");

    // 2. Resize #btn_cancel
    let b1 = compile_dsl(&src);
    assert!(!b1.has_errors(), "after Move: {:?}", b1.diagnostics);
    src = apply_ast_edit(
        &src,
        &b1,
        &AstEditOp::Resize {
            node_id: "main:btn_cancel".into(),
            w: 164.0,
            h: 48.0,
        },
    )
    .expect("Resize #btn_cancel");

    // 3. SetFillOklch on non-token node #btn_cancel
    let b2 = compile_dsl(&src);
    src = apply_ast_edit(
        &src,
        &b2,
        &AstEditOp::SetFillOklch {
            node_id: "btn_cancel".into(),
            color: OklchColor::new(0.55, 0.16, 1.5, 1.0),
            detach_token: false,
        },
    )
    .expect("SetFillOklch #btn_cancel");

    // 4. SetGap on #toolbar
    let b3 = compile_dsl(&src);
    src = apply_ast_edit(
        &src,
        &b3,
        &AstEditOp::SetGap {
            node_id: "#toolbar".into(),
            gap: 20.0,
        },
    )
    .expect("SetGap #toolbar");

    // 5. SetText on #btn_cancel (updates inline label span in-place)
    let b4 = compile_dsl(&src);
    src = apply_ast_edit(
        &src,
        &b4,
        &AstEditOp::SetText {
            node_id: "#btn_cancel".into(),
            text: "Discard".into(),
        },
    )
    .expect("SetText #btn_cancel");

    // 6. ReorderFractional on #btn_cancel
    let b5 = compile_dsl(&src);
    let mid_order = fractional_index_between(Some("a0000"), Some("a0001"));
    src = apply_ast_edit(
        &src,
        &b5,
        &AstEditOp::ReorderFractional {
            node_id: "#btn_cancel".into(),
            fractional_order: mid_order.clone(),
        },
    )
    .expect("ReorderFractional #btn_cancel");

    // 7. AddNode inside #toolbar
    let b6 = compile_dsl(&src);
    src = apply_ast_edit(
        &src,
        &b6,
        &AstEditOp::AddNode {
            parent_id: "#toolbar".into(),
            kind: "button".into(),
            id: Some("btn_export".into()),
            label: Some("Export".into()),
            props: vec![
                ("w".into(), "110".into()),
                ("h".into(), "40".into()),
            ],
        },
    )
    .expect("AddNode #btn_export");

    let b7 = compile_dsl(&src);
    assert!(!b7.has_errors(), "after AddNode: {:?}", b7.diagnostics);
    let sc7 = b7.screens.get("main").unwrap();
    let cancel_node = sc7
        .graph
        .nodes
        .iter()
        .find(|n| n.name == "btn_cancel")
        .expect("btn_cancel");
    assert_eq!(cancel_node.fractional_order, mid_order);
    assert_eq!(
        cancel_node.text.as_ref().map(|t| t.content.as_str()),
        Some("Discard")
    );
    assert!(sc7.graph.nodes.iter().any(|n| n.name == "btn_export"));

    // 8. DeleteNode #btn_export
    src = apply_ast_edit(
        &src,
        &b7,
        &AstEditOp::DeleteNode {
            node_id: "#btn_export".into(),
        },
    )
    .expect("DeleteNode #btn_export");

    let b8 = compile_dsl(&src);
    assert!(!b8.has_errors(), "after DeleteNode: {:?}", b8.diagnostics);
    assert!(
        !b8.screens
            .get("main")
            .unwrap()
            .graph
            .nodes
            .iter()
            .any(|n| n.name == "btn_export")
    );

    // 100% of unchanged comments and `$token` references preserved verbatim!
    for invariant in [
        "// Top-level architecture header comment (MUST survive 100% intact)",
        "/* Multi-line token comment preserved verbatim */",
        "// Layout container comment",
        "// Primary button using design token",
        "fill: $palette.primary",
        "// Secondary button using direct oklch color",
        "// Computed layout expression node",
        "// PlantUML Salt wireframe grid",
    ] {
        assert!(
            src.contains(invariant),
            "Invariant missing after 8 AST edits: `{invariant}`\nPatched source:\n{src}"
        );
    }
}

#[test]
fn p1_negative_control_token_binding_protected_unless_explicitly_detached() {
    let bundle = compile_dsl(SAMPLE_DSL);
    let new_color = OklchColor::new(0.70, 0.15, 2.2, 1.0);

    // Without detach_token: MUST fail with TokenBindingProtected and zero source mutations.
    let err = apply_ast_edit(
        SAMPLE_DSL,
        &bundle,
        &AstEditOp::SetFillOklch {
            node_id: "#btn_save".into(),
            color: new_color,
            detach_token: false,
        },
    )
    .expect_err("token-bound fill must reject overwrite without detach_token: true");
    assert_eq!(err, DslDiagCode::TokenBindingProtected);
    assert_eq!(
        plan_ast_edit(
            SAMPLE_DSL,
            &bundle,
            &AstEditOp::SetFillOklch {
                node_id: "#btn_save".into(),
                color: new_color,
                detach_token: false,
            },
        ),
        Err(DslDiagCode::TokenBindingProtected)
    );

    // With detach_token: true -> MUST succeed cleanly while preserving all comments.
    let detached = apply_ast_edit(
        SAMPLE_DSL,
        &bundle,
        &AstEditOp::SetFillOklch {
            node_id: "#btn_save".into(),
            color: new_color,
            detach_token: true,
        },
    )
    .expect("detach_token: true must permit overriding token binding");
    assert!(detached.contains("fill: oklch(0.7, 0.15, 2.2, 1)"));
    assert!(detached.contains("// Primary button using design token"));
    assert!(!compile_dsl(&detached).has_errors());
}

#[test]
fn p1_negative_control_salt_grid_component_and_computed_expr_locks() {
    let bundle = compile_dsl(SAMPLE_DSL);
    let main_sc = bundle.screens.get("main").expect("main screen");

    // 1. SaltCellGrid provenance lock
    let salt_ent = main_sc
        .entities
        .iter()
        .find(|e| e.source_origin == SourceOrigin::SaltCellGrid)
        .expect("salt grid entity");
    let err_salt = apply_ast_edit(
        SAMPLE_DSL,
        &bundle,
        &AstEditOp::Move {
            node_id: salt_ent.source_node_id.clone(),
            x: 100.0,
            y: 100.0,
        },
    )
    .expect_err("SaltCellGrid node MUST reject Move");
    assert_eq!(err_salt, DslDiagCode::SaltGridLayoutLocked);

    // 2. ComponentCallSite internal child provenance lock
    let comp_child = main_sc
        .entities
        .iter()
        .find(|e| e.dom_id == "card_inner")
        .expect("component child entity");
    assert_eq!(comp_child.source_origin, SourceOrigin::ComponentCallSite);
    let err_comp = apply_ast_edit(
        SAMPLE_DSL,
        &bundle,
        &AstEditOp::Resize {
            node_id: "#card_inner".into(),
            w: 220.0,
            h: 60.0,
        },
    )
    .expect_err("ComponentCallSite child MUST reject direct Resize");
    assert_eq!(err_comp, DslDiagCode::ComponentCallSiteLocked);

    // 3. ComputedExpr provenance lock
    let comp_expr_ent = main_sc
        .entities
        .iter()
        .find(|e| e.dom_id == "computed_bar")
        .expect("computed_bar entity");
    assert_eq!(comp_expr_ent.source_origin, SourceOrigin::ComputedExpr);
    let err_expr = apply_ast_edit(
        SAMPLE_DSL,
        &bundle,
        &AstEditOp::Move {
            node_id: "#computed_bar".into(),
            x: 50.0,
            y: 120.0,
        },
    )
    .expect_err("ComputedExpr node MUST reject Move");
    assert_eq!(err_expr, DslDiagCode::ComputedExprLocked);

    // 4. Non-finite payload rejected cleanly
    assert_eq!(
        apply_ast_edit(
            SAMPLE_DSL,
            &bundle,
            &AstEditOp::Move {
                node_id: "#btn_cancel".into(),
                x: f64::NAN,
                y: 10.0,
            },
        ),
        Err(DslDiagCode::InvalidEditPayload)
    );
}

#[test]
fn p1_multi_file_imports_valid_diamond_and_cycle_depth_limit_negative_controls() {
    // 1. Valid diamond DAG import (root -> tokens + components; components -> tokens)
    let mut files: BTreeMap<&str, String> = BTreeMap::new();
    files.insert(
        "shared/tokens.vuxdsl",
        r#"tokens brand {
  primary: oklch(0.64, 0.18, 250, 1.0)
}"#
        .into(),
    );
    files.insert(
        "components/pill.vuxdsl",
        r#"import "../shared/tokens.vuxdsl"
component BrandPill(text: "OK") {
  button #pill_btn {
    w: 100
    h: 36
    fill: $brand.primary
  }
}"#
        .into(),
    );
    let root_src = r#"import "shared/tokens.vuxdsl"
import "components/pill.vuxdsl"

screen app title: "Imported App" viewport: 1280x720 {
  BrandPill #cta_pill
  button #direct "Launch" {
    fill: $brand.primary
  }
}"#;
    let ok_bundle = compile_dsl_with_imports("app/main.vuxdsl", root_src, None, |p| {
        files.get(p).cloned()
    });
    // Wait: root is in `app/main.vuxdsl`, so let's place root at `main.vuxdsl` to match relative paths.
    assert_eq!(ok_bundle.unwrap_err(), DslDiagCode::ImportNotFound);

    let ok_bundle = compile_dsl_with_imports("main.vuxdsl", root_src, None, |p| {
        files.get(p).cloned()
    })
    .expect("diamond DAG import must compile cleanly");
    assert!(!ok_bundle.has_errors(), "{:?}", ok_bundle.diagnostics);
    assert!(ok_bundle.tokens.contains_key("brand.primary"));
    assert!(ok_bundle.screens.contains_key("app"));

    // 2. Mandatory Negative Control: Cyclic import a.vuxdsl <-> b.vuxdsl -> ImportCycleDetected
    let mut cyc: BTreeMap<String, String> = BTreeMap::new();
    cyc.insert("b.vuxdsl".into(), "import \"a.vuxdsl\"\n".into());
    let cyc_res = compile_dsl_with_imports("a.vuxdsl", "import \"b.vuxdsl\"\n", None, |p| {
        cyc.get(p).cloned()
    });
    assert_eq!(cyc_res.unwrap_err(), DslDiagCode::ImportCycleDetected);

    // 3. Mandatory Negative Control: Depth > MAX_DSL_IMPORT_DEPTH (16) -> ImportDepthExceeded
    let mut deep: BTreeMap<String, String> = BTreeMap::new();
    for i in 1..=(MAX_DSL_IMPORT_DEPTH + 2) {
        deep.insert(
            format!("m{i}.vuxdsl"),
            format!("import \"m{}.vuxdsl\"\n", i + 1),
        );
    }
    let deep_res = compile_dsl_with_imports("m0.vuxdsl", "import \"m1.vuxdsl\"\n", None, |p| {
        deep.get(p).cloned()
    });
    assert_eq!(deep_res.unwrap_err(), DslDiagCode::ImportDepthExceeded);

    // 4. Mandatory Negative Control: Files > MAX_DSL_IMPORT_FILES (64) -> ImportLimitExceeded
    let mut wide: BTreeMap<String, String> = BTreeMap::new();
    let mut root_wide = String::new();
    for i in 0..(MAX_DSL_IMPORT_FILES + 4) {
        let name = format!("f{i}.vuxdsl");
        root_wide.push_str(&format!("import \"{name}\"\n"));
        wide.insert(name, format!("tokens t{i} {{ v{i}: {i} }}\n"));
    }
    let wide_res = compile_dsl_with_imports("root.vuxdsl", &root_wide, None, |p| {
        wide.get(p).cloned()
    });
    assert_eq!(wide_res.unwrap_err(), DslDiagCode::ImportLimitExceeded);

    // 5. Path traversal escape rejected cleanly
    let trav_res = compile_dsl_with_imports(
        "main.vuxdsl",
        "import \"../../etc/passwd\"\n",
        None,
        |_| Some(String::new()),
    );
    assert_eq!(trav_res.unwrap_err(), DslDiagCode::ImportPathTraversal);
}

#[test]
fn p1_200_line_incremental_roundtrip_under_2ms_on_release_x86_64() {
    let mut dsl = String::from(
        "tokens ui {\n  accent: oklch(0.65, 0.17, 250, 1.0)\n}\n\nscreen perf title: \"Perf 200L\" viewport: 1280x720 {\n",
    );
    for i in 0..38 {
        dsl.push_str(&format!(
            "  // Widget comment line {i}\n  button #btn_{i} \"Action {i}\" {{\n    x: {}\n    y: {}\n    w: 120\n    h: 36\n  }}\n",
            (i % 6) * 140 + 20,
            (i / 6) * 48 + 20
        ));
    }
    dsl.push_str("}\n");
    let line_count = dsl.lines().count();
    assert!(line_count >= 200, "expected >= 200 lines, got {line_count}");

    let bundle = compile_dsl(&dsl);
    assert!(!bundle.has_errors(), "{:?}", bundle.diagnostics);

    // Warm up allocator/branch predictors
    for k in 0..5 {
        let patched = apply_ast_edit(
            &dsl,
            &bundle,
            &AstEditOp::Move {
                node_id: "#btn_20".into(),
                x: 100.0 + k as f64,
                y: 220.0,
            },
        )
        .unwrap();
        let _ = compile_dsl(&patched);
    }

    let mut durations_us = Vec::with_capacity(20);
    for k in 0..20 {
        let t0 = Instant::now();
        let patched = apply_ast_edit(
            &dsl,
            &bundle,
            &AstEditOp::Move {
                node_id: "#btn_20".into(),
                x: 150.0 + k as f64,
                y: 240.0 + k as f64,
            },
        )
        .unwrap();
        let recompiled = compile_dsl(&patched);
        let dt_us = t0.elapsed().as_micros();
        assert!(!recompiled.has_errors());
        durations_us.push(dt_us);
    }
    durations_us.sort_unstable();
    let median_ms = (durations_us[durations_us.len() / 2] as f64) / 1000.0;
    // Enforce < 2.0 ms strict SLA in release builds (debug builds allow generous headroom).
    let budget_ms = if cfg!(debug_assertions) { 40.0 } else { 2.0 };
    assert!(
        median_ms < budget_ms,
        "200-line AST edit + recompile median {median_ms:.3} ms exceeded budget {budget_ms:.1} ms (lines={line_count})"
    );
}
