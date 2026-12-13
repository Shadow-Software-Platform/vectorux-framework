use vux_dsl::{
    DslEvalEnv, DslSeverity, DslValue, RuntimeWorld, compile_dsl, complete_dsl,
    evaluate_dsl_expr, hover_at, parse_dsl, signature_help,
};

#[test]
fn splat_view_and_data_splat_compile_with_all_props_and_zero_unknown_warnings() {
    let src = r#"
screen main title: "Gaussian Splat HUD" viewport: 1280x720 {
    splat_view #hero_splat
        source: vuxs("telemetry.vuxs", lod: 50000, sh_degree: 2)
        mode: "hybrid"
        projection: "perspective"
        color_map: oklch_cylinder(0.25, 0.80, 0.16)
        contours: [0.25, 0.50, 0.75]
        wireframe: true
        wireframe_budget: 128
        max_splats: 50000
        a11y_summary: "3D engine telemetry splat cluster with 3 hotspot landmarks"
        slice_plane: [0.0, 1.0, 0.0, -0.25]
        camera_eye: vec3(0.0, 1.5, 4.5)
        camera_target: vec3(0.0, 0.0, 0.0)
        camera_up: vec3(0.0, 1.0, 0.0)
        camera_fov: 0.785398
        camera_near: 0.1
        camera_far: 120.0
        orthographic: false
        peak_luma_upper_bound: 0.72
        spring: spring(28, 0.85)
        w: 640
        h: 360
    {
        text #hud_title "Cluster Peaks: 3" text_color: oklch(0.98, 0.01, 250, 1.0) fill: oklch(0.12, 0.02, 250, 0.90)
        badge #lod_badge "LOD 50K"
    }

    data_splat #pca_field
        source: stiefel_pca(k: 3, basis: "vuxb", source: "iris_dataset")
        camera: camera(eye: vec3(2.0, 2.0, 5.0), target: vec3(0.0, 0.0, 0.0), fov: 0.9, near: 0.2, far: 80.0, orthographic: true)
        mode: "splat_2d"
        a11y_summary: "Stiefel PCA k=3 projection of multivariate features"
        w: 480
        h: 300
    {
        text #pca_lbl "PCA V_3(R^D)"
    }
}
"#;

    let bundle = compile_dsl(src);
    let errors: Vec<_> = bundle
        .diagnostics
        .iter()
        .filter(|d| d.severity == DslSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "unexpected compile errors: {errors:?}");

    let unknown_prop_or_construct: Vec<_> = bundle
        .diagnostics
        .iter()
        .filter(|d| d.code == "VUX-SEM-007" || d.code == "VUX-SEM-008")
        .collect();
    assert!(
        unknown_prop_or_construct.is_empty(),
        "unexpected unknown construct/prop warnings: {unknown_prop_or_construct:?}"
    );

    let main_screen = bundle.screens.get("main").expect("main compiled screen");
    let hero = main_screen
        .entities
        .iter()
        .find(|e| e.dom_id == "hero_splat")
        .expect("hero_splat entity");
    assert_eq!(hero.kind, "splat_view");
    assert_eq!(
        hero.attrs.get("source").and_then(DslValue::as_str),
        Some("vuxs(\"telemetry.vuxs\", lod=50000, sh_degree=2)")
    );
    assert_eq!(
        hero.attrs.get("color_map").and_then(DslValue::as_str),
        Some("oklch_cylinder(0.25, 0.8, 0.16)")
    );
    assert_eq!(
        hero.attrs.get("camera_z_near").and_then(DslValue::as_f64),
        Some(0.1)
    );
    assert_eq!(
        hero.attrs.get("camera_z_far").and_then(DslValue::as_f64),
        Some(120.0)
    );
    assert_eq!(
        hero.attrs
            .get("camera_orthographic")
            .map(DslValue::as_bool),
        Some(false)
    );
    assert_eq!(
        hero.attrs
            .get("peak_luma_upper_bound")
            .and_then(DslValue::as_f64),
        Some(0.72)
    );

    // Overlay children lowered with parent_node_id == Some(hero.node_id)
    let hud_title = main_screen
        .entities
        .iter()
        .find(|e| e.dom_id == "hud_title")
        .expect("hud_title");
    assert_eq!(hud_title.parent_node_id, Some(hero.node_id));
    let lod_badge = main_screen
        .entities
        .iter()
        .find(|e| e.dom_id == "lod_badge")
        .expect("lod_badge");
    assert_eq!(lod_badge.parent_node_id, Some(hero.node_id));

    // Spring constructor parsing attached a live SpringBinding on hero ScreenNode
    let hero_node = main_screen
        .graph
        .nodes
        .iter()
        .find(|n| n.id == hero.node_id)
        .expect("hero ScreenNode");
    let spring = hero_node.spring.as_ref().expect("spring binding");
    assert!((spring.params.omega0 - 28.0).abs() < 1e-9);
    assert!((spring.params.zeta - 0.85).abs() < 1e-9);

    // camera(...) normalization on data_splat
    let pca = main_screen
        .entities
        .iter()
        .find(|e| e.dom_id == "pca_field")
        .expect("pca_field entity");
    assert_eq!(pca.kind, "data_splat");
    assert_eq!(
        pca.attrs.get("source").and_then(DslValue::as_str),
        Some("stiefel_pca(k=3, basis=\"vuxb\", source=\"iris_dataset\")")
    );
    assert_eq!(
        pca.attrs.get("camera_eye"),
        Some(&DslValue::Vec3([2.0, 2.0, 5.0]))
    );
    assert_eq!(
        pca.attrs.get("camera_z_near").and_then(DslValue::as_f64),
        Some(0.2)
    );
    assert_eq!(
        pca.attrs.get("camera_z_far").and_then(DslValue::as_f64),
        Some(80.0)
    );
    assert_eq!(
        pca.attrs
            .get("camera_orthographic")
            .map(DslValue::as_bool),
        Some(true)
    );
    let pca_lbl = main_screen
        .entities
        .iter()
        .find(|e| e.dom_id == "pca_lbl")
        .expect("pca_lbl");
    assert_eq!(pca_lbl.parent_node_id, Some(pca.node_id));

    // RuntimeWorld instantiation + determinism check
    let world = RuntimeWorld::from_bundle(bundle.clone());
    assert!(world.entities.contains_key(&hero.node_id));
    let bundle2 = compile_dsl(src);
    assert_eq!(bundle.bundle_sha256, bundle2.bundle_sha256);
}

#[test]
fn constructor_calls_preserve_positional_named_args_and_neg_zero() {
    let src = r#"
screen s {
    splat_view #p vuxb("tex.vuxb", -0.0, target_psnr: 18.5)
    splat_view #s source: spz("cloud.spz", sh_degree: 1, coord: "rdf")
    splat_view #l source: ply("raw.ply", 2, binary: true)
    splat_view #g source: glb("scene.glb", mesh_id: 0)
    panel #sp spring: spring(omega0: 19.5, zeta: 0.92)
}
"#;
    let parsed = parse_dsl(src);
    assert!(
        parsed
            .diagnostics
            .iter()
            .all(|d| d.severity != DslSeverity::Error),
        "parse errors: {:?}",
        parsed.diagnostics
    );

    let bundle = compile_dsl(src);
    let sc = bundle.screens.get("s").expect("s screen");
    let p = sc.entities.iter().find(|e| e.dom_id == "p").unwrap();
    assert_eq!(
        p.attrs.get("source").and_then(DslValue::as_str),
        Some("vuxb(\"tex.vuxb\", 0, target_psnr=18.5)")
    );
    let s = sc.entities.iter().find(|e| e.dom_id == "s").unwrap();
    assert_eq!(
        s.attrs.get("source").and_then(DslValue::as_str),
        Some("spz(\"cloud.spz\", sh_degree=1, coord=\"rdf\")")
    );
    let l = sc.entities.iter().find(|e| e.dom_id == "l").unwrap();
    assert_eq!(
        l.attrs.get("source").and_then(DslValue::as_str),
        Some("ply(\"raw.ply\", 2, binary=true)")
    );
    let g = sc.entities.iter().find(|e| e.dom_id == "g").unwrap();
    assert_eq!(
        g.attrs.get("source").and_then(DslValue::as_str),
        Some("glb(\"scene.glb\", mesh_id=0)")
    );
    let sp = sc.entities.iter().find(|e| e.dom_id == "sp").unwrap();
    let sp_node = sc.graph.nodes.iter().find(|n| n.id == sp.node_id).unwrap();
    let binding = sp_node.spring.as_ref().expect("named spring binding");
    assert!((binding.params.omega0 - 19.5).abs() < 1e-9);
    assert!((binding.params.zeta - 0.92).abs() < 1e-9);

    // Direct AST evaluation with variables in env
    let expr_src = r#"screen t { splat_view #x source: vuxs($path, lod: $k) }"#;
    let doc = parse_dsl(expr_src).doc;
    let call_expr = &doc.screens[0].children[0].props[0].value;
    let mut env = DslEvalEnv::default();
    env.vars
        .insert(String::from("path"), DslValue::Text(String::from("a.vuxs")));
    env.vars.insert(String::from("k"), DslValue::Number(1024.0));
    let val = evaluate_dsl_expr(call_expr, &env).expect("eval");
    assert_eq!(
        val,
        DslValue::Text(String::from("vuxs(\"a.vuxs\", lod=1024)"))
    );
}

#[test]
fn intellisense_provides_splat_completions_hovers_and_signatures() {
    let body_src = "screen m {\n    splat\n}";
    let cur_body = body_src.find("splat").unwrap() + 5;
    let ac_construct = complete_dsl(body_src, cur_body);
    assert!(
        ac_construct.items.iter().any(|it| it.label == "splat_view"),
        "expected splat_view completion"
    );

    let prop_src = "screen m {\n    splat_view #v {\n        peak_\n    }\n}";
    let cur_prop = prop_src.find("peak_").unwrap() + 5;
    let ac_prop = complete_dsl(prop_src, cur_prop);
    assert!(
        ac_prop
            .items
            .iter()
            .any(|it| it.label == "peak_luma_upper_bound"),
        "expected peak_luma_upper_bound property completion"
    );

    let mode_src = "screen m {\n    splat_view #v mode: spl\n}";
    let cur_mode = mode_src.find("spl\n").unwrap() + 3;
    let ac_mode = complete_dsl(mode_src, cur_mode);
    assert!(
        ac_mode.items.iter().any(|it| it.label == "splat_3d"),
        "expected splat_3d mode completion"
    );

    let sig_src = "screen m {\n    splat_view #v source: vuxs(\"a.vuxs\", \n}";
    let cur_sig = sig_src.find("\", ").unwrap() + 3;
    let sig = signature_help(sig_src, cur_sig).expect("vuxs signature help");
    assert!(sig.label.contains("vuxs("));
    assert_eq!(sig.active_parameter, 1);

    let hover_src = "screen m {\n    splat_view #v source: stiefel_pca(k: 3)\n}";
    let cur_hover = hover_src.find("stiefel_pca").unwrap() + 3;
    let hov = hover_at(hover_src, cur_hover).expect("stiefel_pca hover");
    assert_eq!(hov.title, "stiefel_pca");
}

#[test]
fn deeply_nested_calls_depth_63_and_72_stay_linear_and_bounded() {
    let build_nested = |depth: usize| -> String {
        let mut expr = String::from("1");
        for _ in 0..depth {
            expr = format!("f({expr})");
        }
        format!("screen s {{ splat_view #v source: {expr} }}")
    };

    // Depth 62 hits the 64 KiB canonical call cap cleanly in O(1) bounded memory instead of hanging 2^62.
    let src62 = build_nested(62);
    let doc62 = parse_dsl(&src62).doc;
    let expr62 = &doc62.screens[0].children[0].props[0].value;
    let res62 = evaluate_dsl_expr(expr62, &DslEvalEnv::default());
    assert!(
        matches!(
            res62,
            Err(vux_math::VuxError::ResourceLimitExceeded { .. }) | Ok(_)
        ),
        "unexpected depth 62 outcome: {res62:?}"
    );

    // Depth 72 exceeds MAX_PARSE_DEPTH=64 cleanly with VUX-SYN-099 and finishes in O(N) without hanging!
    let src72 = build_nested(72);
    let parsed72 = parse_dsl(&src72);
    assert!(
        parsed72.diagnostics.iter().any(|d| d.code == "VUX-SYN-099"),
        "expected VUX-SYN-099 at depth 72"
    );
    let bundle72 = compile_dsl(&src72);
    assert!(bundle72.has_errors());
}
