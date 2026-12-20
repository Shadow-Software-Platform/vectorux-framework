use std::path::Path;

use vux_math::{MotionProfile, OklchColor, Vec3};
use vux_semantic::{
    Analytical3DScene, BreakpointSpec, ColorRamp, DataSeriesSpec, FieldSpec, FieldValue,
    FormModel, GridItemSpec, GridSpec, LodCulledDataset, NavigationEdge, EdgeKind,
    PerceptualFocusRig, ResponsiveValue, ScaleMapping, SemanticCoord, SemanticFieldKind,
    SemError, SpatialGraph, SpatialNode, SpatialNodeId, StreamingRingBuffer,
    lower_grid_to_element, norm_zero_f64, project_scene_to_vector_canvas, solve_responsive_grid,
    verify_semantic_dataviz, verify_semantic_form, verify_semantic_grid, verify_semantic_motion,
    verify_semantic_navigation,
};

#[test]
fn neg_01_nan_inf_and_neg_zero_conditioning() {
    let spec = GridSpec::default();
    let items = vec![GridItemSpec::new("a", 4)];

    assert!(matches!(
        solve_responsive_grid(&spec, &items, f64::NAN),
        Err(SemError::NonFiniteInput { .. })
    ));
    assert!(matches!(
        solve_responsive_grid(&spec, &items, f64::INFINITY),
        Err(SemError::NonFiniteInput { .. })
    ));
    assert!(matches!(
        BreakpointSpec::default().resolve(f64::NEG_INFINITY),
        Err(SemError::NonFiniteInput { .. })
    ));

    let mut form = FormModel::new(vec![FieldSpec::new(
        "num",
        "Num",
        SemanticFieldKind::Numeric {
            min: 0.0,
            max: 10.0,
            step: 1.0,
        },
        FieldValue::Number(1.0),
    )])
    .unwrap();
    assert!(matches!(
        form.set_value("num", FieldValue::Number(f64::NAN)),
        Err(SemError::NonFiniteInput { .. })
    ));

    assert!(matches!(
        ScaleMapping::new_linear(0.0, f64::INFINITY, 0.0, 1.0),
        Err(SemError::NonFiniteInput { .. })
    ));
    let lin = ScaleMapping::new_linear(0.0, 10.0, 0.0, 10.0).unwrap();
    assert!(matches!(
        lin.map(f64::NAN),
        Err(SemError::NonFiniteInput { .. })
    ));
    assert!(matches!(
        ColorRamp::default().sample_oklch(f64::NAN),
        Err(SemError::NonFiniteInput { .. })
    ));
    assert!(matches!(
        LodCulledDataset::decimate_lttb(&[[0.0, f64::NAN], [1.0, 1.0]], 2),
        Err(SemError::NonFiniteInput { .. })
    ));
    assert!(matches!(
        SemanticCoord::new([0, 0, 0], Vec3::new(f64::NAN, 0.0, 0.0), vec![]),
        Err(SemError::NonFiniteInput { .. })
    ));

    // -0.0 normalization check
    let nz = norm_zero_f64(-0.0);
    assert_eq!(nz.to_bits(), 0.0f64.to_bits());
}

#[test]
fn neg_02_grid_offset_plus_span_exceeds_columns_and_zero_viewport() {
    let spec = GridSpec::default();
    let bad_items = vec![GridItemSpec {
        key: String::from("overflow"),
        span: ResponsiveValue::new(5),
        offset: ResponsiveValue::new(4), // 4 + 5 = 9 > 8
        order: ResponsiveValue::new(0),
        min_height: 40.0,
    }];
    assert!(matches!(
        solve_responsive_grid(&spec, &bad_items, 1280.0),
        Err(SemError::InvalidConstraint { .. })
    ));
    assert!(!verify_semantic_grid(&spec, &bad_items, 1280.0).passed);

    // 0x0 viewport rejected cleanly without panic
    let valid_items = vec![GridItemSpec::new("ok", 4)];
    assert!(matches!(
        solve_responsive_grid(&spec, &valid_items, 0.0),
        Err(SemError::InvalidDimension { .. })
    ));
    assert!(!verify_semantic_grid(&spec, &valid_items, 0.0).passed);
    assert!(matches!(
        lower_grid_to_element(&spec, &valid_items, vec![], 1280.0),
        Err(SemError::InvalidConstraint { .. })
    ));

    let scene = Analytical3DScene::default();
    assert!(matches!(
        project_scene_to_vector_canvas(&scene, 0.0, 0.0, false),
        Err(SemError::InvalidDimension { .. })
    ));
    assert!(!verify_semantic_dataviz(&scene, 0.0, 0.0).passed);
}

#[test]
fn neg_03_dataviz_min_ge_max_and_zero_capacity() {
    assert!(matches!(
        ScaleMapping::new_linear(10.0, 10.0, 0.0, 1.0),
        Err(SemError::InvalidConstraint { .. })
    ));
    assert!(matches!(
        ScaleMapping::new_linear(20.0, 10.0, 0.0, 1.0),
        Err(SemError::InvalidConstraint { .. })
    ));
    assert!(matches!(
        ScaleMapping::new_log10(0.0, 10.0, 0.0, 1.0),
        Err(SemError::InvalidConstraint { .. })
    ));
    let log = ScaleMapping::new_log10(1.0, 100.0, 0.0, 1.0).unwrap();
    assert!(matches!(
        log.map(0.0),
        Err(SemError::InvalidConstraint { .. })
    ));
    assert!(matches!(
        StreamingRingBuffer::<u32>::new(0),
        Err(SemError::InvalidDimension { .. })
    ));

    let mut bad_scene = Analytical3DScene::default();
    bad_scene.series.push(DataSeriesSpec::ExplicitSurface3D {
        id: String::from("bad_grid"),
        rows: 2,
        cols: 2,
        grid: vec![Vec3::ZERO], // length 1 != 4
        color: OklchColor::new(0.7, 0.1, 1.0, 1.0),
    });
    assert!(!verify_semantic_dataviz(&bad_scene, 400.0, 300.0).passed);
}

#[test]
fn neg_04_disconnected_collinear_colliding_and_cyclic_spatial_graphs() {
    // 1. Disconnected graph (REACH-2 failure)
    let mut disconnected = SpatialGraph::new(2, "n0");
    disconnected.nodes.push(SpatialNode {
        id: SpatialNodeId::from("n0"),
        title: String::from("n0"),
        coord: SemanticCoord::new([0, 0, 0], Vec3::ZERO, vec![]).unwrap(),
        motion_override: None,
    });
    disconnected.nodes.push(SpatialNode {
        id: SpatialNodeId::from("n1"),
        title: String::from("n1"),
        coord: SemanticCoord::new([1, 0, 0], Vec3::X, vec![]).unwrap(),
        motion_override: None,
    });
    disconnected.nodes.push(SpatialNode {
        id: SpatialNodeId::from("n2"),
        title: String::from("n2"),
        coord: SemanticCoord::new([0, 1, 0], Vec3::Y, vec![]).unwrap(),
        motion_override: None,
    });
    // Island far away with no edges
    disconnected.nodes.push(SpatialNode {
        id: SpatialNodeId::from("island"),
        title: String::from("island"),
        coord: SemanticCoord::new([10, 10, 0], Vec3::new(10.0, 10.0, 0.0), vec![]).unwrap(),
        motion_override: None,
    });
    assert!(matches!(
        disconnected.verify(),
        Err(SemError::ReachabilityFailure { .. })
    ));
    assert!(!verify_semantic_navigation(&disconnected).passed);

    // 2. Collinear 3D collapse (REACH-1 failure)
    let mut collinear = SpatialGraph::new(3, "c0");
    for x in 0..5 {
        collinear.nodes.push(SpatialNode {
            id: SpatialNodeId::from(format!("c{x}")),
            title: format!("c{x}"),
            coord: SemanticCoord::new([x, 0, 0], Vec3::new(x as f64, 0.0, 0.0), vec![]).unwrap(),
            motion_override: None,
        });
    }
    assert!(matches!(
        collinear.verify(),
        Err(SemError::ReachabilityFailure { .. })
    ));

    // 3. Coordinate collision
    let mut colliding = SpatialGraph::new(1, "a");
    colliding.nodes.push(SpatialNode {
        id: SpatialNodeId::from("a"),
        title: String::from("a"),
        coord: SemanticCoord::new([0, 0, 0], Vec3::ZERO, vec![]).unwrap(),
        motion_override: None,
    });
    colliding.nodes.push(SpatialNode {
        id: SpatialNodeId::from("b"),
        title: String::from("b"),
        coord: SemanticCoord::new([0, 0, 0], Vec3::X, vec![]).unwrap(),
        motion_override: None,
    });
    assert!(matches!(
        colliding.verify(),
        Err(SemError::InvalidConstraint { .. })
    ));

    // 4. DrillDown cycle
    let mut cyclic = SpatialGraph::new(2, "p0");
    cyclic.nodes.push(SpatialNode {
        id: SpatialNodeId::from("p0"),
        title: String::from("p0"),
        coord: SemanticCoord::new([0, 0, 0], Vec3::ZERO, vec![]).unwrap(),
        motion_override: None,
    });
    cyclic.nodes.push(SpatialNode {
        id: SpatialNodeId::from("p1"),
        title: String::from("p1"),
        coord: SemanticCoord::new([1, 0, 0], Vec3::X, vec![]).unwrap(),
        motion_override: None,
    });
    cyclic.nodes.push(SpatialNode {
        id: SpatialNodeId::from("p2"),
        title: String::from("p2"),
        coord: SemanticCoord::new([0, 1, 0], Vec3::Y, vec![]).unwrap(),
        motion_override: None,
    });
    cyclic.edges.push(NavigationEdge {
        from: SpatialNodeId::from("p0"),
        to: SpatialNodeId::from("p1"),
        kind: EdgeKind::DrillDown,
        label: String::from("d1"),
    });
    cyclic.edges.push(NavigationEdge {
        from: SpatialNodeId::from("p1"),
        to: SpatialNodeId::from("p0"),
        kind: EdgeKind::DrillDown,
        label: String::from("d2"),
    });
    assert!(matches!(
        cyclic.verify(),
        Err(SemError::InvalidConstraint { .. })
    ));
}

#[test]
fn neg_05_motion_still_with_nonzero_parallax_and_low_contrast_form() {
    let mut rig = PerceptualFocusRig::default();
    rig.display.motion_profile = MotionProfile::Still;
    let rep = verify_semantic_motion(&rig, None, 8.0, false);
    assert!(!rep.passed, "MotionProfile::Still with non-zero parallax must fail gate");

    let form = FormModel::new(vec![FieldSpec::new(
        "name",
        "Name",
        SemanticFieldKind::Text,
        FieldValue::Text(String::from("Ada")),
    )])
    .unwrap();
    let bad_contrast = verify_semantic_form(
        &form,
        Some((
            OklchColor::new(0.42, 0.02, 0.0, 1.0),
            OklchColor::new(0.40, 0.02, 0.0, 1.0),
        )),
    );
    assert!(!bad_contrast.passed, "low contrast must fail form gate");
}

#[test]
fn neg_06_zero_domain_leakage_and_zero_unsafe_in_vux_semantic() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src_dir = manifest_dir.join("src");
    let banned = [
        "bootstrap",
        "powerpoint",
        "slide_deck",
        "flamegraph",
        "telemetry",
        "presentronslide",
    ];
    for entry in std::fs::read_dir(&src_dir).expect("read vux-semantic/src") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let content = std::fs::read_to_string(&path).expect("read rs");
            let lower = content.to_ascii_lowercase();
            for tok in banned {
                assert!(
                    !lower.contains(tok),
                    "Forbidden domain token '{tok}' leaked into {}",
                    path.display()
                );
            }
        }
    }
}
