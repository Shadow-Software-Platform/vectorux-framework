//! Gate 2 Adversarial & Boundary Probes for `vux-math` Gaussian Splat Kernel.

#[cfg(all(feature = "f64", feature = "alloc", feature = "splat"))]
mod challenger_math_probes {
    use vux_math::det_f64::{PI, abs_f64, cos_f64, sin_f64};
    use vux_math::{
        Camera3D, GaussianSplat2D, GaussianSplat2DQ16, GaussianSplat3D, OklchColor, PlanarDisk2D,
        Q16, Q16_ONE, Q16_ZERO, Vec2, Vec2Q16, Vec3, Viewport, VuxError,
    };

    fn test_cam() -> Camera3D {
        Camera3D {
            eye: Vec3::new(0.0, 0.0, 5.0),
            target: Vec3::new(0.0, 0.0, 0.0),
            up: Vec3::new(0.0, 1.0, 0.0),
            fov_y_rad: PI / 3.0,
            z_near: 0.1,
            z_far: 100.0,
            zoom: 1.0,
            orthographic: false,
        }
    }

    fn test_vp() -> Viewport {
        Viewport::new(800, 600, 1.0, 8)
    }

    #[test]
    fn extreme_aspect_ratio_anisotropic_covariances_stay_spd_and_finite() {
        let col = OklchColor::new(0.62, 0.06, 1.1, 1.0);
        // 1e7 aspect ratio needle splat rotated off-axis
        let angle = 0.85;
        let q = [
            cos_f64(0.5 * angle),
            0.3 * sin_f64(0.5 * angle),
            0.7 * sin_f64(0.5 * angle),
            -0.64 * sin_f64(0.5 * angle),
        ];
        let needle = GaussianSplat3D::new_normalized(
            Vec3::new(1.2, -0.7, 0.2),
            Vec3::new(1.0e-5, 100.0, 1.0e-4),
            q,
            0.9,
            col,
            0,
            0,
            42,
        )
        .expect("extreme aspect ratio splat must construct");

        let cov = needle.covariance_3d();
        assert!(cov.m.iter().flatten().all(|v| v.is_finite()));
        // Exact analytical determinant (sx * sy * sz)^2 avoids dense 3x3 f64 cancellation at 1e7 scale ratio
        assert!(needle.covariance_determinant() > 0.0);

        // Dense 3x3 covariance_3d().determinant() stays strictly SPD at a dense-f64-representable 1e3 scale ratio (1e6 variance ratio)
        let mid_aniso = GaussianSplat3D::new_normalized(
            Vec3::new(0.4, -0.2, 0.1),
            Vec3::new(1.0e-1, 100.0, 1.0),
            q,
            0.9,
            col,
            0,
            0,
            43,
        )
        .expect("1e3 scale ratio splat must construct");
        let cov_mid = mid_aniso.covariance_3d();
        assert!(cov_mid.determinant() > 0.0);

        // Even with lp_eps = 0.0, EWA projection clamps det >= 1e-12 and remains SPD/finite
        for lp_eps in [0.0, 0.3] {
            let proj = needle
                .project_ewa_2d(&test_cam(), test_vp(), lp_eps)
                .expect("ewa must succeed")
                .expect("needle in front of near plane");
            let [cxx, cxy, cyy] = proj.inv_cov_px;
            assert!(cxx.is_finite() && cxy.is_finite() && cyy.is_finite());
            assert!(cxx > 0.0 && cyy > 0.0 && (cxx * cyy - cxy * cxy) > 0.0);
            assert!(proj.radius_3sigma_px.is_finite() && proj.radius_3sigma_px > 0.0);

            let s2d = proj.to_splat_2d();
            let ([ax1, ax2], r1) = s2d.eigen_ellipse_axes(2.0);
            assert!(ax1.x.is_finite() && ax1.y.is_finite());
            assert!(ax2.x.is_finite() && ax2.y.is_finite());
            assert!(r1.is_finite() && r1 > 0.0);
            assert!(abs_f64(ax1.dot(ax2)) <= 1.0e-6 * r1.max(1.0));
        }

        // Direct 2D extreme anisotropy (1e12 ratio)
        let s2_extreme =
            GaussianSplat2D::from_cov_upper(Vec2::new(50.0, 50.0), [1.0e6, 0.0, 1.0e-6], 0.8, col)
                .expect("1e12 ratio 2D cov valid");
        let ([ax1, ax2], _) = s2_extreme.eigen_ellipse_axes(2.0);
        assert!(abs_f64(s2_extreme.eval_mahalanobis(s2_extreme.center + ax1) - 2.0) < 1.0e-6);
        assert!(abs_f64(s2_extreme.eval_mahalanobis(s2_extreme.center + ax2) - 2.0) < 1.0e-6);

        // Near-singular / indefinite 2D covariances rejected
        assert_eq!(
            GaussianSplat2D::from_cov_upper(Vec2::ZERO, [1.0, 1.0, 1.0], 0.5, col),
            Err(VuxError::SingularTransform)
        );
        assert_eq!(
            GaussianSplat2D::new_checked(Vec2::ZERO, [1.0, 1.000001, 1.0], 0.5, col),
            Err(VuxError::SingularTransform)
        );
    }

    #[test]
    fn near_plane_grazing_and_frustum_tangent_clamp_boundaries() {
        let cam = test_cam();
        let vp = test_vp();
        let col = OklchColor::new(0.55, 0.05, 0.3, 1.0);

        // Strictly behind near plane by 1e-12 -> culled
        let just_behind = GaussianSplat3D::new_checked(
            Vec3::new(0.0, 0.0, 5.0 - cam.z_near + 1.0e-12),
            Vec3::new(0.1, 0.1, 0.1),
            [1.0, 0.0, 0.0, 0.0],
            1.0,
            col,
            0,
            0,
            0,
        )
        .unwrap();
        assert_eq!(just_behind.project_ewa_2d(&cam, vp, 0.3).unwrap(), None);

        // Grazing right on/just past z_near with extreme off-axis lateral coordinate (tangent clamping!)
        let grazing = GaussianSplat3D::new_checked(
            Vec3::new(50.0, -35.0, 5.0 - cam.z_near - 1.0e-9),
            Vec3::new(0.2, 0.05, 0.4),
            [1.0, 0.0, 0.0, 0.0],
            0.75,
            col,
            0,
            0,
            1,
        )
        .unwrap();
        let gp = grazing
            .project_ewa_2d(&cam, vp, 0.3)
            .expect("grazing near plane must not error")
            .expect("z_d > z_near must not be culled");
        assert!(gp.depth_view >= cam.z_near);
        assert!(gp.inv_cov_px.iter().all(|v| v.is_finite()));
        assert!(gp.inv_cov_px[0] > 0.0 && gp.inv_cov_px[2] > 0.0);
        assert!(gp.inv_cov_px[0] * gp.inv_cov_px[2] - gp.inv_cov_px[1] * gp.inv_cov_px[1] > 0.0);
        assert!(gp.radius_3sigma_px.is_finite() && gp.radius_3sigma_px > 0.0);

        // PlanarDisk2D grazing ray (parallel & behind origin)
        let disk = PlanarDisk2D::from_splat3d(&GaussianSplat3D::new_checked(
            Vec3::ZERO,
            Vec3::new(1.0, 1.0, 0.01),
            [1.0, 0.0, 0.0, 0.0],
            0.8,
            col,
            0,
            0,
            0,
        ).unwrap());
        // Parallel to XY disk
        assert_eq!(
            disk.eval_ray(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 0.3),
            0.0
        );
        // Pointing away from disk
        assert_eq!(
            disk.eval_ray(Vec3::new(0.0, 0.0, 2.0), Vec3::new(0.0, 0.0, 1.0), 0.3),
            0.0
        );
        // Nearly grazing (1e-8 z-slope)
        let w_graze = disk.eval_ray(Vec3::new(0.0, 0.0, 1.0e-8), Vec3::new(1.0, 0.0, -1.0e-8), 0.3);
        assert!(w_graze.is_finite() && (0.0..=0.8).contains(&w_graze));
    }

    #[test]
    fn degenerate_and_non_unit_quaternion_boundaries() {
        let col = OklchColor::new(0.6, 0.05, 0.0, 1.0);

        // Just outside QUAT_NORM_TOL (1e-4) rejected by new_checked
        assert_eq!(
            GaussianSplat3D::new_checked(
                Vec3::ZERO,
                Vec3::new(0.1, 0.1, 0.1),
                [1.0 + 2.0e-4, 0.0, 0.0, 0.0],
                0.5,
                col,
                0,
                0,
                0,
            ),
            Err(VuxError::InvalidDimension)
        );
        assert_eq!(
            GaussianSplat3D::new_checked(
                Vec3::ZERO,
                Vec3::new(0.1, 0.1, 0.1),
                [1.0 - 2.0e-4, 0.0, 0.0, 0.0],
                0.5,
                col,
                0,
                0,
                0,
            ),
            Err(VuxError::InvalidDimension)
        );
        // Non-finite quaternion rejected
        assert_eq!(
            GaussianSplat3D::new_checked(
                Vec3::ZERO,
                Vec3::new(0.1, 0.1, 0.1),
                [1.0, f64::INFINITY, 0.0, 0.0],
                0.5,
                col,
                0,
                0,
                0,
            ),
            Err(VuxError::NonFiniteInput)
        );
        // Subnormal near-zero quaternion rejected by new_normalized
        assert_eq!(
            GaussianSplat3D::new_normalized(
                Vec3::ZERO,
                Vec3::new(0.1, 0.1, 0.1),
                [1.0e-20, 0.0, 0.0, 0.0],
                0.5,
                col,
                0,
                0,
                0,
            ),
            Err(VuxError::SingularTransform)
        );
        // Large scale-invariant quaternion normalized cleanly via quat_norm_safe
        let big_q = GaussianSplat3D::new_normalized(
            Vec3::ZERO,
            Vec3::new(0.1, 0.1, 0.1),
            [1.0e200, -2.0e200, 2.0e200, 0.0],
            0.5,
            col,
            0,
            0,
            0,
        )
        .expect("large finite quaternion must normalize without overflow");
        let nrm = (big_q.rot_quat[0].powi(2)
            + big_q.rot_quat[1].powi(2)
            + big_q.rot_quat[2].powi(2)
            + big_q.rot_quat[3].powi(2))
        .sqrt();
        assert!(abs_f64(nrm - 1.0) < 1.0e-14);

        // Q16 extreme offset guard (> 4096 px) must not overflow i64
        let q16 = GaussianSplat2DQ16::new_checked(
            Vec2Q16::new(Q16_ZERO, Q16_ZERO),
            [Q16_ONE, Q16_ZERO, Q16_ONE],
            u16::MAX,
            u16::MAX,
        )
        .unwrap();
        assert_eq!(
            q16.eval_alpha_q16(Vec2Q16::new(Q16::from_int(30_000), Q16::from_int(-30_000))),
            Ok(Q16_ZERO)
        );
    }
}
