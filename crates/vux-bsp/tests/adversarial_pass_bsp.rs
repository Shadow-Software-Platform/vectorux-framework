//! Whole-Repo Adversarial Pass — Wave A (`vux-bsp`) Regressions & Systemic Property Tests.
//!
//! Defects locked:
//! - ADV2-01: `trustworthiness_tk` unchecked `2 * k >= n` overflow on `k = (usize::MAX / 2) + 1`
//! - ADV2-02: `StiefelFrame::from_basis` (`orthonormalize_3cols_in_place`) overflow at `1e200` / underflow at `1e-200`
//! - ADV2-03: `StiefelFrame::project_leaf_visual` `s * s` overflow & `0.0 * +Inf = NaN` poisoning
//! - ADV2-04: `StiefelFrame::evolve_geodesic` (`expm_skew_spectral`) `1e308 - (-1e308)` pre-scale overflow
//! - ADV2-05: `RenderBsp3D::build_static` extreme `1e308` AABB midpoint `+Inf` & unvalidated `transform_point`
//! - ADV2-06: `find_best_axis_candidate` sweep-line miscounting end events as starts on thin primitives
//! - ADV2-07: `clip_ray_to_portal_planes` silent bypass when finite inputs produce `NaN` `denom`
//! - ADV2-08: `encode_vuxb` (`build_data_bsp`) `lambda_scaled` overflow at `1e-160` and underflow at `1e+166`
//! + Systemic coverage: `build_layered`, `traverse_two_level`, `traverse_f64_with_stats`, `traverse_q16`,
//!   `VuxbView::stiefel_init`, `VuxbView::global_mean_and_scale`.

use vux_bsp::{
    BspTraverseOrder, DataBspConfig, DataPrecision, DynamicSlab, Plane3D, RenderBsp3D,
    RenderBspSliceQ30, SplitStrategy, StiefelFrame, VuxbView, clip_ray_to_portal_planes,
    encode_vuxb, trustworthiness_tk,
};
use vux_math::{
    Aabb3D, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, Q16, Q16_ZERO, RenderPrimitive,
    Transform3D, Vec3, Vec3Q16, VuxDiagnostic, VuxError,
};

fn default_mat() -> MaterialStyle {
    MaterialStyle {
        fill: PaintStyle::Solid(OklchColor::new(0.6, 0.05, 1.0, 1.0)),
        stroke: PaintStyle::Solid(OklchColor::new(0.2, 0.0, 0.0, 1.0)),
        stroke_width: 0.0,
        bevel_radius: 0.0,
        sdf_feather: 0.0,
        clip_id: None,
        mask_id: None,
        opaque: true,
        zero_thickness_cull: false,
    }
}

fn sphere_prim(id: u32, min: Vec3, max: Vec3) -> RenderPrimitive {
    let c = Vec3::new(
        0.5 * min.x + 0.5 * max.x,
        0.5 * min.y + 0.5 * max.y,
        0.5 * min.z + 0.5 * max.z,
    );
    RenderPrimitive {
        id,
        dom_node_id: id,
        geom: PrimitiveGeom::Sphere {
            center: c,
            radius: 1.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(min, max).unwrap(),
        material: default_mat(),
        portal_id: 0,
    }
}

#[test]
fn adv2_01_trustworthiness_tk_rejects_huge_k_without_overflow() {
    let hi = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 2.0, 0.0, 0.0, 3.0, 0.0, 0.0];
    let lo = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(2.0, 0.0, 0.0),
        Vec3::new(3.0, 0.0, 0.0),
    ];
    let huge_k = (usize::MAX / 2) + 1;
    let res = trustworthiness_tk(&hi, 4, 3, &lo, huge_k, 1, 100);
    assert_eq!(
        res,
        Err(VuxError::InvalidDimension),
        "k = usize::MAX/2 + 1 must fail cleanly without wrapping 2*k"
    );
}

#[test]
fn adv2_02_stiefel_from_basis_handles_1e200_and_1e_minus200_scales() {
    // Overflow scale 1e200
    let big = StiefelFrame::from_basis(
        3,
        vec![
            [1.0e200, 0.0, 0.0],
            [0.0, 1.0e200, 0.0],
            [0.0, 0.0, 1.0e200],
        ],
    )
    .expect("from_basis at 1e200 must succeed");
    assert!(
        big.orthonormality_error() < 1.0e-12,
        "1e200 basis lost orthonormality: err={}",
        big.orthonormality_error()
    );

    // Underflow scale 1e-200
    let tiny = StiefelFrame::from_basis(
        3,
        vec![
            [1.0e-200, 0.0, 0.0],
            [0.0, 1.0e-200, 0.0],
            [0.0, 0.0, 1.0e-200],
        ],
    )
    .expect("from_basis at 1e-200 must succeed");
    assert!(
        tiny.orthonormality_error() < 1.0e-12,
        "1e-200 basis lost orthonormality: err={}",
        tiny.orthonormality_error()
    );
    // Column directions must be preserved, not wiped by fallback!
    assert!((tiny.basis[0][0].abs() - 1.0).abs() < 1.0e-12);
    assert!((tiny.basis[1][1].abs() - 1.0).abs() < 1.0e-12);
    assert!((tiny.basis[2][2].abs() - 1.0).abs() < 1.0e-12);
}

#[test]
fn adv2_03_project_leaf_visual_no_overflow_or_nan_poisoning_at_1e200() {
    let frame = StiefelFrame::canonical(3).unwrap();
    let vis = frame
        .project_leaf_visual(
            7,
            &[0.0, 0.0, 0.0],
            &[1.0e200, 10.0, 20.0],
            &[0.0, 0.0, 0.0],
            &[1.0, 1.0, 1.0],
        )
        .expect("project_leaf_visual at stddevs=[1e200, 10, 20] must stay finite");
    assert!(
        vis.semi_axes.is_finite(),
        "semi_axes overflowed: {:?}",
        vis.semi_axes
    );
    assert!(
        (vis.semi_axes.x - 1.0e200).abs() / 1.0e200 < 1.0e-12,
        "semi_axes.x = {}",
        vis.semi_axes.x
    );
    assert!(
        (vis.semi_axes.y - 10.0).abs() < 1.0e-9,
        "0.0 * (+Inf) poisoned semi_axes.y to {}",
        vis.semi_axes.y
    );
    assert!(
        (vis.semi_axes.z - 20.0).abs() < 1.0e-9,
        "0.0 * (+Inf) poisoned semi_axes.z to {}",
        vis.semi_axes.z
    );
}

#[test]
fn adv2_04_stiefel_geodesic_extreme_angle_t_1e308() {
    let frame = StiefelFrame::canonical(4).unwrap();
    let tangent = vec![
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
    ];
    // t = 1e308 triggers m_mat entries ~ +-1e308; expm_skew_spectral must NOT overflow a_in[r][c] - a_in[c][r]!
    let evolved = frame
        .evolve_geodesic(&tangent, 1.0e308)
        .expect("geodesic at t=1e308 must stay orthonormal and finite");
    assert!(
        evolved.orthonormality_error() < 1.0e-12,
        "err={}",
        evolved.orthonormality_error()
    );
    for row in &evolved.basis {
        for &v in row {
            assert!(v.is_finite(), "non-finite basis entry {v}");
        }
    }
}

#[test]
fn adv2_05_render_bsp_extreme_1e308_aabbs_and_overflowing_transform() {
    // Two disjoint AABBs near +1e308 where 0.5*(c + next_c) overflows to +Inf!
    let p0 = sphere_prim(
        0,
        Vec3::new(1.0e308, 0.0, 0.0),
        Vec3::new(1.1e308, 1.0, 1.0),
    );
    let p1 = sphere_prim(
        1,
        Vec3::new(1.3e308, 0.0, 0.0),
        Vec3::new(1.4e308, 1.0, 1.0),
    );
    let bsp = RenderBsp3D::build_static(&[p0, p1], 2.5).expect("1e308 AABB BSP must build cleanly");
    for n in &bsp.nodes {
        assert!(
            n.plane.dist.is_finite() && n.plane.normal.is_finite(),
            "BSP plane overflowed: {:?}",
            n.plane
        );
    }

    // QuadPanel whose transform_point overflows finite corners to +Inf must be rejected with Err!
    let mut bad_quad = RenderPrimitive {
        id: 2,
        dom_node_id: 2,
        geom: PrimitiveGeom::QuadPanel {
            corners: [
                Vec3::new(1.0e300, 0.0, 0.0),
                Vec3::new(1.0e300, 1.0e300, 0.0),
                Vec3::new(0.0, 1.0e300, 0.0),
                Vec3::ZERO,
            ],
            corner_radius: 0.0,
            thickness: 0.0,
        },
        transform: Transform3D::scaling(Vec3::new(1.0e20, 1.0e20, 1.0)).unwrap(),
        aabb: Aabb3D::new(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap(),
        material: default_mat(),
        portal_id: 0,
    };
    assert!(
        RenderBsp3D::build_static(&[bad_quad], 2.5).is_err(),
        "overflowing transformed QuadPanel must return Err"
    );
    bad_quad.geom = PrimitiveGeom::ColorSlice2D {
        center: Vec3::new(1.0e300, 0.0, 0.0),
        half_extents: vux_math::Vec2::new(1.0, 1.0),
        hue_rad: 0.0,
    };
    assert!(
        RenderBsp3D::build_static(&[bad_quad], 2.5).is_err(),
        "overflowing transformed ColorSlice2D must return Err"
    );
}

#[test]
fn adv2_06_render_bsp_thin_primitives_sweep_line_zero_split() {
    // 2 thin slabs at x=[0, 5e-13] and 2 slabs at x=[10, 10+5e-13] with identical Y/Z extents [0, 1].
    // Wait: make Y/Z identical and zero-thickness? No, make Y=[0,10], Z=[0,10] (spanning ALL slabs so
    // Y and Z have 0 valid splits!) and put 3 thin slabs at x=[0, 5e-13] plus 1 slab at x=[10, 11].
    // At c=0.0, all 3 starts AND all 3 ends fall within 1e-12: buggy loop counts all 6 as `started`
    // (started=6, ended=0 => splits=6 => left=6 >= len=4, right=6 >= len=4 -> REJECTED for midpoint x=5!),
    // so sweep-line fails to find the 0-split gap plane between x=5e-13 and x=10, forcing extra work or
    // picking x=10 with 1 split instead of 0 splits if we add a straddler or check split_expansion_ratio!
    // Put 3 thin slabs at x=[0, 5e-13], 1 wide slab at x=[5, 15], and 1 wide slab at x=[6, 16]:
    // The ONLY 0-split plane is in the gap (5e-13, 5.0)!
    // Buggy loop sets started=6, ended=0 at c=0 -> mid=2.5 has left_m=6 >= len=5 (REJECTED!),
    // so it picks x=5.0 or x=6.0 which splits [5, 15], yielding coplanar_prim_refs.len() > 5!
    let prims = vec![
        sphere_prim(0, Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0e-13, 10.0, 10.0)),
        sphere_prim(1, Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0e-13, 10.0, 10.0)),
        sphere_prim(2, Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0e-13, 10.0, 10.0)),
        sphere_prim(3, Vec3::new(5.0, 0.0, 0.0), Vec3::new(15.0, 10.0, 10.0)),
        sphere_prim(4, Vec3::new(6.0, 0.0, 0.0), Vec3::new(16.0, 10.0, 10.0)),
    ];
    let bsp = RenderBsp3D::build_layered(&prims, 2.5).unwrap();
    // Root plane MUST separate the 3 thin slabs at x~0 from [5,15]&[6,16] with 0 splits!
    assert_eq!(
        bsp.nodes[bsp.root as usize].plane.normal,
        Vec3::X,
        "root plane must split along X"
    );
    let root_d = bsp.nodes[bsp.root as usize].plane.dist;
    assert!(
        root_d > 5.0e-13 && root_d < 5.0,
        "root plane must lie in the 0-split gap (5e-13, 5.0), got {root_d}"
    );
}

#[test]
fn adv2_07_clip_ray_to_portal_planes_rejects_nan_denom() {
    let planes = [Plane3D {
        normal: Vec3::new(1.0e200, 1.0e200, 0.0),
        dist: 0.0,
    }];
    // normal.dot(dir) = (+1e400) + (-1e400) = (+Inf) + (-Inf) = NaN!
    let res = clip_ray_to_portal_planes(
        Vec3::ZERO,
        Vec3::new(1.0e200, -1.0e200, 0.0),
        &planes,
        0.0,
        10.0,
    );
    assert_eq!(
        res,
        Err(VuxError::DomainOverflow),
        "NaN denom from finite vectors must return Err(DomainOverflow), not bypass clipping"
    );
}

#[test]
fn adv2_08_encode_vuxb_extreme_scales_1e_minus160_and_1e_plus166() {
    // Scale 1e-160: previously scalbn_f64(cfg.lambda, -2*dist_scale_exp) overflowed to +Inf -> Err(NonFiniteInput)!
    let mut tiny_data = Vec::with_capacity(64 * 3);
    for i in 0..64 {
        let f = (i as f64) * 1.0e-160;
        tiny_data.push(f);
        tiny_data.push(f * 2.0);
        tiny_data.push(-f);
    }
    let cfg_lossy = DataBspConfig {
        lossless: false,
        lambda: 1.0,
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F64,
        ..DataBspConfig::default()
    };
    let mut diags: Vec<VuxDiagnostic> = Vec::new();
    let bytes_tiny = encode_vuxb(&tiny_data, 64, 3, &cfg_lossy, &mut diags)
        .expect("encode_vuxb at 1e-160 with lambda=1.0 must succeed");
    let view_tiny = VuxbView::parse(&bytes_tiny).unwrap();
    assert_eq!(view_tiny.header().record_count, 64);

    // Scale 1e+166 with duplicate records (zero-distortion splits): lambda > 0 must NOT underflow to 0.0
    // and fail to prune zero-distortion subtrees!
    let mut huge_data = Vec::with_capacity(64 * 3);
    for i in 0..64 {
        let cluster = if i < 32 { 1.0e166 } else { 2.0e166 };
        huge_data.push(cluster);
        huge_data.push(cluster * 0.5);
        huge_data.push(-cluster);
    }
    let bytes_huge = encode_vuxb(&huge_data, 64, 3, &cfg_lossy, &mut diags)
        .expect("encode_vuxb at 1e+166 with lambda=1.0 must succeed");
    let view_huge = VuxbView::parse(&bytes_huge).unwrap();
    assert_eq!(view_huge.header().record_count, 64);
    assert!(
        view_huge.header().leaf_count <= 2,
        "2-cluster dataset at 1e+166 should prune cleanly to <=2 leaves, got {}",
        view_huge.header().leaf_count
    );
}

#[test]
fn systemic_coverage_two_level_q30_and_vuxb_stiefel_global_stats() {
    let p0 = sphere_prim(0, Vec3::new(-10.0, -1.0, -1.0), Vec3::new(-8.0, 1.0, 1.0));
    let p1 = sphere_prim(1, Vec3::new(8.0, -1.0, -1.0), Vec3::new(10.0, 1.0, 1.0));
    let prims = [p0, p1];
    let bsp = RenderBsp3D::build_layered(&prims, 2.5).unwrap();

    // traverse_f64_with_stats
    let mut seen = Vec::new();
    let max_d = bsp.as_slice().traverse_f64_with_stats(
        Vec3::new(20.0, 0.0, 0.0),
        BspTraverseOrder::BackToFront,
        |id| seen.push(id),
    );
    assert_eq!(seen, vec![0, 1]);
    assert!(max_d >= 1);

    // traverse_two_level with normal dynamic slab + top-layer modal
    let dynamics = [
        DynamicSlab {
            prim_index: 100,
            aabb: Aabb3D::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)).unwrap(),
            is_top_layer: false,
            layer_order: 0,
        },
        DynamicSlab {
            prim_index: 200,
            aabb: Aabb3D::new(Vec3::new(-20.0, -1.0, -1.0), Vec3::new(-19.0, 1.0, 1.0)).unwrap(),
            is_top_layer: true,
            layer_order: 1,
        },
    ];
    let mut two_btf = Vec::new();
    bsp.traverse_two_level(
        Vec3::new(20.0, 0.0, 0.0),
        BspTraverseOrder::BackToFront,
        &prims,
        &dynamics,
        |id| two_btf.push(id),
    );
    assert_eq!(two_btf.last(), Some(&200), "top-layer must emit last in BTF");
    assert!(two_btf.contains(&100));

    // Q30 quantization & traverse_q16
    let (q_nodes, q_refs, q_root, q_depth) = bsp.quantize_to_q30().unwrap();
    let q_slice = RenderBspSliceQ30::new(&q_nodes, &q_refs, q_root, q_depth);
    let mut q_seen = Vec::new();
    q_slice.traverse_q16(
        Vec3Q16::new(Q16::from_int(20), Q16_ZERO, Q16_ZERO),
        BspTraverseOrder::BackToFront,
        |id| q_seen.push(id),
    );
    assert_eq!(q_seen, vec![0u16, 1u16]);

    // VuxbView::stiefel_init & global_mean_and_scale
    let mut pts = Vec::with_capacity(48 * 4);
    for i in 0..48 {
        let t = i as f64;
        pts.extend_from_slice(&[t, 2.0 * t + 1.0, -t + 3.0, (i % 5) as f64]);
    }
    let mut diags: Vec<VuxDiagnostic> = Vec::new();
    let cfg = DataBspConfig {
        store_stiefel_init: true,
        ..DataBspConfig::default()
    };
    let bytes = encode_vuxb(&pts, 48, 4, &cfg, &mut diags).unwrap();
    let view = VuxbView::parse(&bytes).unwrap();
    let (mean, scale) = view.global_mean_and_scale();
    assert_eq!(mean.len(), 4);
    assert_eq!(scale.len(), 4);
    assert!((mean[0] - 23.5).abs() < 1.0e-9);
    let frame = view.stiefel_init().unwrap().expect("stiefel init present");
    assert!(frame.orthonormality_error() < 1.0e-12);
}
