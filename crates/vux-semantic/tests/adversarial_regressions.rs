//! Permanent Adversarial Regression Tests for `vux-semantic` (`GATE2_CHALLENGER`).

use vux_math::splat::SplatRenderMode;
use vux_math::{
    Aabb3D, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, RenderPrimitive, Transform3D,
    Vec3,
};
use vux_runtime::scene::{SplatClusterLandmark, VectorDrawCmd};
use vux_semantic::dataviz::{
    Analytical3DScene, lower_to_splat_viewport, project_scene_to_vector_canvas,
};
use vux_semantic::gate::verify_semantic_dataviz;
use vux_semantic::SemError;

#[test]
fn reg_01_analytical_scene_rejects_non_finite_primitives_and_prevents_nan_draw_cmd() {
    let mut scene = Analytical3DScene::default();
    scene.primitives.push(RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::Sphere {
            center: Vec3::ZERO,
            radius: f64::NAN,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)).unwrap(),
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.7, 0.1, 1.0, 1.0)),
            stroke: PaintStyle::Solid(OklchColor::new(0.8, 0.1, 1.0, 1.0)),
            stroke_width: 1.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    });

    // If project_scene_to_vector_canvas does not reject this, it emits VectorDrawCmd::Circle { r: NaN }.
    let cmds = project_scene_to_vector_canvas(&scene, 640.0, 480.0, false);
    if let Ok(ref emitted) = cmds {
        for cmd in emitted {
            if let VectorDrawCmd::Circle { r, .. } = cmd {
                assert!(
                    r.is_finite(),
                    "Emitted non-finite VectorDrawCmd::Circle radius: {r}"
                );
            }
        }
    }

    assert!(
        matches!(scene.validate(), Err(SemError::NonFiniteInput { .. })),
        "Analytical3DScene::validate() must reject NaN inside primitives"
    );
    assert!(
        !verify_semantic_dataviz(&scene, 640.0, 480.0).passed,
        "verify_semantic_dataviz must fail when primitives contain NaN"
    );
}

#[test]
fn reg_02_analytical_scene_rejects_non_finite_cluster_landmarks_and_collinear_camera() {
    let mut lm_scene = Analytical3DScene::default();
    lm_scene.cluster_landmarks.push(SplatClusterLandmark {
        id: 1,
        label: String::from("nan_landmark"),
        centroid: [f64::NAN, 0.0, 0.0],
        spread_1sigma: [0.5, 0.5, 0.5],
        sample_count: 10,
    });
    assert!(
        matches!(lm_scene.validate(), Err(SemError::NonFiniteInput { .. })),
        "Analytical3DScene::validate() must reject NaN inside cluster_landmarks"
    );
    assert!(
        matches!(
            lower_to_splat_viewport(&lm_scene, SplatRenderMode::DataFieldAdditive, false, "bad"),
            Err(SemError::NonFiniteInput { .. })
        ),
        "lower_to_splat_viewport must reject NaN inside cluster_landmarks"
    );

    let mut cam_collinear = Analytical3DScene::default();
    cam_collinear.camera.eye = Vec3::new(0.0, 5.0, 0.0);
    cam_collinear.camera.target = Vec3::ZERO;
    cam_collinear.camera.up = Vec3::Y;
    assert!(
        project_scene_to_vector_canvas(&cam_collinear, 640.0, 480.0, false).is_err(),
        "project_scene_to_vector_canvas must reject collinear view/up camera"
    );
    assert!(
        lower_to_splat_viewport(
            &cam_collinear,
            SplatRenderMode::DataFieldAdditive,
            false,
            "collinear_cam"
        )
        .is_err(),
        "lower_to_splat_viewport must reject collinear view/up camera"
    );
}
