//! Comprehensive Verification Suite for `vux_math::splat`.

use vux_math::SplatRenderMode;

#[test]
fn splat_render_mode_is_no_std_and_no_float() {
    let modes = [
        SplatRenderMode::DataFieldAdditive,
        SplatRenderMode::DataFieldOit,
        SplatRenderMode::Radiance3D,
        SplatRenderMode::Image2D,
        SplatRenderMode::PlanarDisk2D,
    ];
    for m in modes {
        assert_eq!(SplatRenderMode::parse_mode(m.as_str()).unwrap(), m);
    }
    assert!(SplatRenderMode::parse_mode("unknown").is_err());
}

#[cfg(any(feature = "splat_q16", feature = "splat"))]
mod q16_splat_tests {
    use core::mem::size_of;
    use vux_math::{GaussianSplat2DQ16, Q16, Q16_ONE, Q16_ZERO, Vec2Q16, VuxError};

    #[test]
    fn q16_splat_size_and_pure_integer_eval() {
        assert!(
            size_of::<GaussianSplat2DQ16>() <= 36,
            "GaussianSplat2DQ16 size {} > 36 B",
            size_of::<GaussianSplat2DQ16>()
        );

        // Non-SPD rejection
        assert_eq!(
            GaussianSplat2DQ16::new_checked(
                Vec2Q16::new(Q16_ZERO, Q16_ZERO),
                [Q16_ONE, Q16::from_int(2), Q16_ONE],
                u16::MAX,
                u16::MAX,
            ),
            Err(VuxError::SingularTransform)
        );

        // Anisotropic diagonal inv_cov = [1.0, 0.0, 0.25] (sigma_x = 1 px, sigma_y = 2 px)
        let splat = GaussianSplat2DQ16::new_checked(
            Vec2Q16::new(Q16::from_int(32), Q16::from_int(16)),
            [Q16_ONE, Q16_ZERO, Q16(65_536 / 4)],
            u16::MAX,
            u16::MAX,
        )
        .unwrap();

        let center_a = splat
            .eval_alpha_q16(Vec2Q16::new(Q16::from_int(32), Q16::from_int(16)))
            .unwrap();
        assert_eq!(center_a, Q16_ONE);

        // At dx = 1, q = 0.5 -> exp(-0.5) ~= 0.60653066
        let dx1 = splat
            .eval_alpha_q16(Vec2Q16::new(Q16::from_int(33), Q16::from_int(16)))
            .unwrap();
        let dx1_f = (dx1.0 as f64) / 65_536.0;
        assert!(
            (dx1_f - 0.606_530_66).abs() < 2.0e-4,
            "dx=1 Q16 alpha {dx1_f} differed from exp(-0.5)"
        );

        // Outside 3-sigma (dx = 4 -> q = 8.0 > 4.5) -> exact zero
        let far = splat
            .eval_alpha_q16(Vec2Q16::new(Q16::from_int(36), Q16::from_int(16)))
            .unwrap();
        assert_eq!(far, Q16_ZERO);

        // Deterministic dithered pixel at center is true, far is false
        assert!(
            splat
                .dithered_pixel(Vec2Q16::new(Q16::from_int(32), Q16::from_int(16)), 32, 16)
                .unwrap()
        );
        assert!(
            !splat
                .dithered_pixel(Vec2Q16::new(Q16::from_int(40), Q16::from_int(16)), 40, 16)
                .unwrap()
        );
    }
}

#[cfg(feature = "splat")]
mod float_splat_tests {
    use vux_math::det_f64::{FRAC_PI_4, PI, abs_f64, cos_f64, exp_f64, sin_f64, tan_f64};
    use vux_math::{
        Camera3D, GaussianSplat2D, GaussianSplat2DQ16, GaussianSplat3D, Mat3, OklchColor,
        PlanarDisk2D, Q16, Vec2, Vec2Q16, Vec3, Viewport, VuxError, wireframe_ellipsoid_polylines,
    };

    fn default_cam() -> Camera3D {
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

    fn default_vp() -> Viewport {
        Viewport::new(800, 600, 1.0, 8)
    }

    #[test]
    fn splat_3d_validation_and_covariance_spd() {
        let col = OklchColor::new(0.65, 0.06, 1.2, 1.0);
        assert_eq!(
            GaussianSplat3D::new_checked(
                Vec3::new(f64::NAN, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
                [1.0, 0.0, 0.0, 0.0],
                0.8,
                col,
                0,
                0,
                1,
            ),
            Err(VuxError::NonFiniteInput)
        );
        assert_eq!(
            GaussianSplat3D::new_checked(
                Vec3::ZERO,
                Vec3::new(1.0, 0.0, 1.0),
                [1.0, 0.0, 0.0, 0.0],
                0.8,
                col,
                0,
                0,
                1,
            ),
            Err(VuxError::InvalidDimension)
        );
        assert_eq!(
            GaussianSplat3D::new_checked(
                Vec3::ZERO,
                Vec3::new(1.0, 1.0, 1.0),
                [2.0, 0.0, 0.0, 0.0],
                0.8,
                col,
                0,
                0,
                1,
            ),
            Err(VuxError::InvalidDimension)
        );
        assert_eq!(
            GaussianSplat3D::new_checked(
                Vec3::ZERO,
                Vec3::new(1.0, 1.0, 1.0),
                [1.0, 0.0, 0.0, 0.0],
                1.2,
                col,
                0,
                0,
                1,
            ),
            Err(VuxError::InvalidDimension)
        );
        assert_eq!(
            GaussianSplat3D::new_checked(
                Vec3::ZERO,
                Vec3::new(1.0, 1.0, 1.0),
                [1.0, 0.0, 0.0, 0.0],
                0.5,
                col,
                0,
                4,
                1,
            ),
            Err(VuxError::InvalidDimension)
        );
        assert_eq!(
            GaussianSplat3D::new_normalized(
                Vec3::ZERO,
                Vec3::new(1.0, 1.0, 1.0),
                [0.0, 0.0, 0.0, 0.0],
                0.5,
                col,
                0,
                0,
                1,
            ),
            Err(VuxError::SingularTransform)
        );

        let angle = 0.7;
        let half = 0.5 * angle;
        let axis = Vec3::new(1.0, 2.0, -0.5).try_normalize().unwrap();
        let q = [
            cos_f64(half),
            axis.x * sin_f64(half),
            axis.y * sin_f64(half),
            axis.z * sin_f64(half),
        ];
        let s = GaussianSplat3D::new_checked(
            Vec3::new(1.0, -2.0, 0.5),
            Vec3::new(0.4, 1.1, 0.25),
            q,
            0.9,
            col,
            0,
            0,
            7,
        )
        .unwrap();

        let r_q = s.rotation_matrix();
        let r_rod = Mat3::from_axis_angle(axis, angle).unwrap();
        for r in 0..3 {
            for c in 0..3 {
                assert!(abs_f64(r_q.m[r][c] - r_rod.m[r][c]) <= 1.0e-13);
            }
        }
        let cov = s.covariance_3d();
        for r in 0..3 {
            for c in 0..3 {
                assert!(abs_f64(cov.m[r][c] - cov.m[c][r]) <= 1.0e-15);
            }
        }
        assert!(cov.determinant() > 0.0);
    }

    #[test]
    fn ewa_projection_matches_rig_signs_and_finite_diff_jacobian() {
        let cam = default_cam();
        let vp = default_vp();
        let col = OklchColor::new(0.6, 0.05, 0.5, 1.0);

        // Near-plane culling: eye at z=5 looking toward z=0 (-Z forward), so z=4.95 -> z_d=0.05 < z_near=0.1 -> None
        let behind = GaussianSplat3D::new_checked(
            Vec3::new(0.0, 0.0, 4.95),
            Vec3::new(0.1, 0.1, 0.1),
            [1.0, 0.0, 0.0, 0.0],
            1.0,
            col,
            0,
            0,
            0,
        )
        .unwrap();
        assert_eq!(behind.project_ewa_2d(&cam, vp, 0.3).unwrap(), None);

        // Off-axis +x_world, +y_world sign test: +x_world -> sx > W/2, +y_world -> sy < H/2
        let off = GaussianSplat3D::new_checked(
            Vec3::new(1.2, 0.8, 0.0),
            Vec3::new(0.3, 0.15, 0.2),
            [1.0, 0.0, 0.0, 0.0],
            0.85,
            col,
            0,
            0,
            1,
        )
        .unwrap();
        let proj = off.project_ewa_2d(&cam, vp, 0.3).unwrap().unwrap();
        assert!(proj.center_px.x > 400.0, "+x_world must project right of center");
        assert!(proj.center_px.y < 300.0, "+y_world must project above center (Y-down screen)");
        assert!(abs_f64(proj.depth_view - 5.0) <= 1.0e-12);

        // Compare against exact pinhole projection
        let half_h = tan_f64(0.5 * cam.fov_y_rad) / cam.zoom;
        let half_w = half_h * (800.0 / 600.0);
        let exp_sx = (1.2 / (5.0 * half_w) + 1.0) * 0.5 * 800.0;
        let exp_sy = (1.0 - 0.8 / (5.0 * half_h)) * 0.5 * 600.0;
        assert!(abs_f64(proj.center_px.x - exp_sx) <= 1.0e-12);
        assert!(abs_f64(proj.center_px.y - exp_sy) <= 1.0e-12);

        // Off-axis perspective Jacobian sign test:
        // Splat at (x=+2.0, y=0.0, z=0.0) elongated strictly along world Z (s_z=2.0, s_x=s_y=1e-3, lp_eps=0.0).
        // Because J[0][2] = +f_x * t_x / z_d^2 != 0 and J[1][2] = 0, screen X variance must dominate screen Y!
        let z_elong = GaussianSplat3D::new_checked(
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(1.0e-3, 1.0e-3, 2.0),
            [1.0, 0.0, 0.0, 0.0],
            1.0,
            col,
            0,
            0,
            2,
        )
        .unwrap();
        let zp = z_elong.project_ewa_2d(&cam, vp, 0.0).unwrap().unwrap();
        let [cxx, cxy, cyy] = zp.inv_cov_px;
        let det = cxx * cyy - cxy * cxy;
        assert!(det > 0.0);
        let cov_xx = cyy / det;
        let cov_yy = cxx / det;
        assert!(
            cov_xx > cov_yy * 100.0,
            "expected off-axis Z-elongated splat to stretch in screen X: cov_xx={cov_xx}, cov_yy={cov_yy}"
        );

        // Verify analytical Sigma_2D against finite-difference projection Jacobian for an off-axis rotated splat!
        let q45 = [cos_f64(0.5 * FRAC_PI_4), 0.0, 0.0, sin_f64(0.5 * FRAC_PI_4)];
        let tilted = GaussianSplat3D::new_checked(
            Vec3::new(1.0, 0.6, -1.0),
            Vec3::new(0.8, 0.1, 0.3),
            q45,
            0.9,
            col,
            0,
            0,
            3,
        )
        .unwrap();
        let lp_eps = 0.3;
        let tp = tilted.project_ewa_2d(&cam, vp, lp_eps).unwrap().unwrap();

        // Central finite-difference Jacobian of pinhole mapping p_rel -> (sx, sy)
        let project_pt = |p: Vec3| -> Vec2 {
            let rel = p - cam.eye;
            let zd = -rel.z; // cam looks down -Z
            let nx = rel.x / (zd * half_w);
            let ny = rel.y / (zd * half_h);
            Vec2::new((nx + 1.0) * 0.5 * 800.0, (1.0 - ny) * 0.5 * 600.0)
        };
        let eps = 1.0e-6;
        let dx = (project_pt(tilted.center + Vec3::X * eps) - project_pt(tilted.center - Vec3::X * eps)) / (2.0 * eps);
        let dy = (project_pt(tilted.center + Vec3::Y * eps) - project_pt(tilted.center - Vec3::Y * eps)) / (2.0 * eps);
        let dz = (project_pt(tilted.center + Vec3::Z * eps) - project_pt(tilted.center - Vec3::Z * eps)) / (2.0 * eps);
        let j_fd = [[dx.x, dy.x, dz.x], [dx.y, dy.y, dz.y]];
        let sw = tilted.covariance_3d();
        let mut cov_fd = [[0.0f64; 2]; 2];
        for r in 0..2 {
            for c in 0..2 {
                let mut acc = if r == c { lp_eps } else { 0.0 };
                for i in 0..3 {
                    for j in 0..3 {
                        acc += j_fd[r][i] * sw.m[i][j] * j_fd[c][j];
                    }
                }
                cov_fd[r][c] = acc;
            }
        }
        let det_fd = cov_fd[0][0] * cov_fd[1][1] - cov_fd[0][1] * cov_fd[1][0];
        let inv_fd = [
            cov_fd[1][1] / det_fd,
            -cov_fd[0][1] / det_fd,
            cov_fd[0][0] / det_fd,
        ];
        for (i, &fd_val) in inv_fd.iter().enumerate() {
            assert!(
                abs_f64(tp.inv_cov_px[i] - fd_val) <= 1.0e-9,
                "EWA inverse cov mismatch[{i}]: analytical={} vs fd={fd_val}",
                tp.inv_cov_px[i],
            );
        }

        // Tilted +45 deg in world (X-Y) at origin: world (+dx, +dy) maps to screen (+dx, -dy).
        let centered45 = GaussianSplat3D::new_checked(
            Vec3::ZERO,
            Vec3::new(0.8, 0.08, 0.2),
            q45,
            1.0,
            col,
            0,
            0,
            4,
        )
        .unwrap();
        let cp45 = centered45.project_ewa_2d(&cam, vp, 0.3).unwrap().unwrap();
        let s2d = cp45.to_splat_2d();
        let w_world_diag = s2d.eval_weight(cp45.center_px + Vec2::new(20.0, -20.0));
        let w_anti_diag = s2d.eval_weight(cp45.center_px + Vec2::new(20.0, 20.0));
        assert!(
            w_world_diag > w_anti_diag * 100.0,
            "screen Y-down orientation mismatch: diag={w_world_diag}, anti={w_anti_diag}"
        );

        // Orthographic mode check
        let mut cam_ortho = cam;
        cam_ortho.orthographic = true;
        let op = off.project_ewa_2d(&cam_ortho, vp, 0.3).unwrap().unwrap();
        assert!(op.center_px.x > 400.0 && op.center_px.y < 300.0);
        assert!(op.radius_3sigma_px > 0.0);
    }

    #[test]
    fn eigen_ellipse_axes_planar_disk_wireframe_and_q16_parity() {
        let col = OklchColor::new(0.7, 0.07, 2.1, 1.0);
        let s2d = GaussianSplat2D::from_cov_upper(
            Vec2::new(100.0, 80.0),
            [16.0, 6.0, 9.0],
            0.9,
            col,
        )
        .unwrap();

        let k_sigma = 2.0;
        let ([ax1, ax2], r1) = s2d.eigen_ellipse_axes(k_sigma);
        assert!(abs_f64(ax1.length() - r1) <= 1.0e-12);
        assert!(abs_f64(ax1.dot(ax2)) <= 1.0e-12);
        let q1 = s2d.eval_mahalanobis(s2d.center + ax1);
        let q2 = s2d.eval_mahalanobis(s2d.center + ax2);
        assert!(abs_f64(q1 - 0.5 * k_sigma * k_sigma) <= 1.0e-12);
        assert!(abs_f64(q2 - 0.5 * k_sigma * k_sigma) <= 1.0e-12);

        // PlanarDisk2D ray intersection & Gaussian evaluation
        let q_rot = [cos_f64(0.3), sin_f64(0.3), 0.0, 0.0];
        let s3d = GaussianSplat3D::new_checked(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.5, 0.25, 0.05),
            q_rot,
            0.8,
            col,
            0,
            0,
            1,
        )
        .unwrap();
        let disk = PlanarDisk2D::from_splat3d(&s3d);
        let hit_center = disk.eval_ray(Vec3::new(0.0, 0.0, 3.0), Vec3::new(0.0, 0.0, -1.0), 0.0);
        assert!(abs_f64(hit_center - 0.8) <= 1.0e-12);
        let (t_hit, u, v) = disk
            .intersect_ray(Vec3::new(0.5, 0.0, 3.0), Vec3::new(0.0, 0.0, -1.0))
            .unwrap();
        assert!(t_hit > 0.0);
        assert!(abs_f64(u - 1.0) <= 1.0e-12 && abs_f64(v) <= 1.0e-12);
        let eval_off = disk.eval_ray(Vec3::new(0.5, 0.0, 3.0), Vec3::new(0.0, 0.0, -1.0), 0.0);
        assert!(abs_f64(eval_off - 0.8 * exp_f64(-0.5)) <= 1.0e-12);

        // Wireframe polylines: 3 * segments, all endpoints lie on k_sigma ellipsoid surface
        let inv_cov3 = s3d.covariance_3d().try_inverse().unwrap();
        let mut count = 0usize;
        wireframe_ellipsoid_polylines(&s3d, 2.0, 24, |[a, b]| {
            count += 1;
            for p in [a, b] {
                let d = p - s3d.center;
                let q = d.dot(inv_cov3.mul_vec(d));
                assert!(
                    abs_f64(q - 4.0) <= 1.0e-11,
                    "wireframe vertex off 2-sigma ellipsoid: q={q}"
                );
            }
        });
        assert_eq!(count, 72);

        // Parity between GaussianSplat2D and GaussianSplat2DQ16
        let f_splat = GaussianSplat2D::new_checked(
            Vec2::new(32.0, 24.0),
            [0.5, 0.125, 0.75],
            0.85,
            col,
        )
        .unwrap();
        let q_splat = GaussianSplat2DQ16::new_checked(
            Vec2Q16::new(Q16::from_int(32), Q16::from_int(24)),
            [Q16(32_768), Q16(8_192), Q16(49_152)],
            65_535,
            (0.85 * 65_535.0) as u16,
        )
        .unwrap();
        let mut max_diff = 0.0f64;
        for ix in 28..=36 {
            for iy in 20..=28 {
                let wf = f_splat.eval_weight(Vec2::new(ix as f64, iy as f64));
                let wq = (q_splat
                    .eval_alpha_q16(Vec2Q16::new(Q16::from_int(ix), Q16::from_int(iy)))
                    .unwrap()
                    .0 as f64)
                    / 65_536.0;
                let d = abs_f64(wf - wq);
                if d > max_diff {
                    max_diff = d;
                }
            }
        }
        assert!(max_diff < 1.0e-3, "Q16 vs f64 splat parity max_diff={max_diff}");
    }

    #[test]
    fn extreme_aspect_ratio_square_root_ewa_and_det() {
        let col = OklchColor::new(0.6, 0.05, 1.0, 1.0);
        let q45 = [cos_f64(0.5 * FRAC_PI_4), 0.0, 0.0, sin_f64(0.5 * FRAC_PI_4)];
        let needle = GaussianSplat3D::new_checked(
            Vec3::ZERO,
            Vec3::new(1.0, 1.0e-7, 1.0e-7),
            q45,
            1.0,
            col,
            0,
            0,
            9,
        )
        .unwrap();

        let expected_det = (1.0f64 * 1.0e-7 * 1.0e-7) * (1.0f64 * 1.0e-7 * 1.0e-7);
        let got_det = needle.covariance_determinant();
        assert!(
            abs_f64(got_det - expected_det) <= 1.0e-42,
            "covariance_determinant mismatch: got={got_det} expected={expected_det}"
        );

        let cam = default_cam();
        let vp = default_vp();
        let proj = needle.project_ewa_2d(&cam, vp, 0.0).unwrap().unwrap();
        let [cxx, cxy, cyy] = proj.inv_cov_px;
        assert!(cxx.is_finite() && cxy.is_finite() && cyy.is_finite());
        assert!(cxx > 0.0 && cyy > 0.0);

        // Analytical eigenvalues of projected Sigma_2D at z_d=5: fx*(1.0/5) and fx*(1e-7/5).
        let half_h = tan_f64(0.5 * cam.fov_y_rad) / cam.zoom;
        let half_w = half_h * (800.0 / 600.0);
        let px_per_unit = (400.0 / half_w) / 5.0;
        let expected_lam_max_inv = 1.0 / ((px_per_unit * 1.0) * (px_per_unit * 1.0));
        let expected_lam_min_inv = 1.0 / ((px_per_unit * 1.0e-7) * (px_per_unit * 1.0e-7));

        // For 45-deg rotated needle in screen XY, cxx ~= cyy ~= 0.5 * expected_lam_min_inv
        // and inv_cov_px trace ~= expected_lam_min_inv + expected_lam_max_inv.
        let trace_inv = cxx + cyy;
        let rel_err = abs_f64(trace_inv - (expected_lam_min_inv + expected_lam_max_inv))
            / expected_lam_min_inv;
        assert!(
            rel_err <= 1.0e-12,
            "10^7 scale ratio EWA factor precision loss: rel_err={rel_err}, trace_inv={trace_inv}"
        );

        let expected_r3 = 3.0 * px_per_unit * 1.0;
        assert!(
            abs_f64(proj.radius_3sigma_px - expected_r3) / expected_r3 <= 1.0e-12,
            "10^7 scale ratio radius_3sigma_px loss: got={}, expected={expected_r3}",
            proj.radius_3sigma_px
        );

        let s2d = proj.to_splat_2d();
        let ([ax1, ax2], _) = s2d.eigen_ellipse_axes(2.0);
        assert!(abs_f64(ax1.dot(ax2)) <= 1.0e-9);
        let q2_direct = 0.5
            * (cxx * ax2.x * ax2.x + 2.0 * cxy * ax2.x * ax2.y + cyy * ax2.y * ax2.y);
        assert!(
            abs_f64(q2_direct - 2.0) <= 1.0e-12,
            "minor semi-axis quadratic form inaccuracy: q2_direct={q2_direct}"
        );
        assert!(abs_f64(s2d.eval_mahalanobis(s2d.center + ax2) - 2.0) <= 1.0e-7);

        // Camera looking directly down an arbitrary rotated 10^7 major axis:
        // Dense Sigma_3D = R diag(1e14, 1, 1) R^T would lose transverse 1.0 precision,
        // whereas M = (J W R) diag(s) keeps transverse screen covariance exact.
        let dir = Vec3::new(1.0, 2.0, -1.5).try_normalize().unwrap();
        // Build unit quaternion aligning local +X (1,0,0) with `dir`
        let dot_x = dir.x;
        let axis_x = Vec3::new(0.0, -dir.z, dir.y);
        let q_align = [1.0 + dot_x, axis_x.x, axis_x.y, axis_x.z];
        let transverse = GaussianSplat3D::new_normalized(
            Vec3::ZERO,
            Vec3::new(1.0e7, 1.0, 1.0),
            q_align,
            1.0,
            col,
            0,
            0,
            10,
        )
        .unwrap();
        let cam_along = Camera3D {
            eye: dir * 5.0,
            target: Vec3::ZERO,
            up: Vec3::new(0.0, 1.0, 0.0),
            fov_y_rad: PI / 3.0,
            z_near: 0.1,
            z_far: 100.0,
            zoom: 1.0,
            orthographic: false,
        };
        let tp = transverse.project_ewa_2d(&cam_along, vp, 0.0).unwrap().unwrap();
        let expected_circle_inv = expected_lam_max_inv; // transverse s_y = s_z = 1.0 at dist 5.0
        assert!(
            abs_f64(tp.inv_cov_px[0] - expected_circle_inv) / expected_circle_inv <= 1.0e-9,
            "transverse cxx polluted by 1e7 long axis: got={}, expected={expected_circle_inv}",
            tp.inv_cov_px[0]
        );
        assert!(
            abs_f64(tp.inv_cov_px[2] - expected_circle_inv) / expected_circle_inv <= 1.0e-9,
            "transverse cyy polluted by 1e7 long axis: got={}, expected={expected_circle_inv}",
            tp.inv_cov_px[2]
        );
    }
}
