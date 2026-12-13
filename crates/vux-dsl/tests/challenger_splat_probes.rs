//! Gate 2 Adversarial & Boundary Probes for `vux-dsl` Nested Constructors & Expressions.

use vux_dsl::{
    DslEvalEnv, DslSeverity, DslValue, compile_dsl, evaluate_dsl_expr, parse_dsl,
};
use vux_math::VuxError;

#[test]
fn nested_constructors_quoted_commas_and_camera_expressions_preserve_losslessly() {
    let src = r#"
screen nested {
    splat_view #nested_vp
        source: vuxs(stiefel_pca(k: 3, basis: "vuxb"), path: "dir, (v1)/\"scene\".vuxs", lod: 1000 + 24)
        camera: camera(eye: vec3(1.0 + 2.0, -0.0, 5.0), target: (0.0, 0.0, 0.0), up: vec3(0.0, 1.0, 0.0), near: 0.25, far: 250.0, orthographic: true)
        spring: spring(omega0: 10.0 + 18.0, zeta: clamp(1.5, 0.5, 0.9))
    data_splat #pos_call vuxb("a, (b).vuxb", lod: 64)
}
"#;
    let bundle = compile_dsl(src);
    let errors: Vec<_> = bundle
        .diagnostics
        .iter()
        .filter(|d| d.severity == DslSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "unexpected errors: {errors:?}");

    let sc = bundle.screens.get("nested").expect("nested screen");
    let vp = sc.entities.iter().find(|e| e.dom_id == "nested_vp").unwrap();

    // Nested constructor & escaped quotes/commas/parens preserved losslessly
    assert_eq!(
        vp.attrs.get("source").and_then(DslValue::as_str),
        Some("vuxs(\"stiefel_pca(k=3, basis=\\\"vuxb\\\")\", path=\"dir, (v1)/\\\"scene\\\".vuxs\", lod=1024)")
    );
    assert_eq!(vp.attrs.get("camera_eye"), Some(&DslValue::Vec3([3.0, 0.0, 5.0])));
    assert_eq!(vp.attrs.get("camera_target"), Some(&DslValue::Vec3([0.0, 0.0, 0.0])));
    assert_eq!(vp.attrs.get("camera_up"), Some(&DslValue::Vec3([0.0, 1.0, 0.0])));
    assert_eq!(
        vp.attrs.get("camera_z_near").and_then(DslValue::as_f64),
        Some(0.25)
    );
    assert_eq!(
        vp.attrs.get("camera_z_far").and_then(DslValue::as_f64),
        Some(250.0)
    );
    assert_eq!(
        vp.attrs.get("camera_orthographic").map(DslValue::as_bool),
        Some(true)
    );

    let vp_node = sc.graph.nodes.iter().find(|n| n.id == vp.node_id).unwrap();
    let sp = vp_node.spring.as_ref().expect("spring binding from nested expr");
    assert!((sp.params.omega0 - 28.0).abs() < 1e-9);
    assert!((sp.params.zeta - 0.9).abs() < 1e-9);

    let pos_call = sc.entities.iter().find(|e| e.dom_id == "pos_call").unwrap();
    assert_eq!(
        pos_call.attrs.get("source").and_then(DslValue::as_str),
        Some("vuxb(\"a, (b).vuxb\", lod=64)")
    );
}

#[test]
fn deeply_nested_constructor_chain_hits_max_expr_depth_without_panic() {
    let depth = 72usize;
    let mut expr = String::from("0");
    for _ in 0..depth {
        expr = format!("f({expr})");
    }
    let src = format!("screen d {{ splat_view #v source: {expr} }}");
    let parsed = parse_dsl(&src);
    // Must not panic even when exceeding MAX_PARSE_DEPTH / MAX_EXPR_DEPTH
    let bundle = compile_dsl(&src);
    assert!(bundle.screens.contains_key("d"));

    if let Some(sc) = parsed.doc.screens.first()
        && let Some(ch) = sc.children.first()
        && let Some(prop) = ch.props.first()
    {
        // Construct a depth-70 AST directly to verify evaluator depth guard
        let mut ast_expr = prop.value.clone();
        for _ in 0..70 {
            ast_expr = vux_dsl::Expr::Call {
                name: String::from("f"),
                args: vec![ast_expr],
                named_args: Vec::new(),
                span: prop.span,
            };
        }
        assert_eq!(
            evaluate_dsl_expr(&ast_expr, &DslEvalEnv::default()),
            Err(VuxError::MaxNestingExceeded { limit: 64 })
        );
    }
}
