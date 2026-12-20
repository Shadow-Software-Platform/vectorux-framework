//! 6-DOF Camera Trajectory Choreography, Critically Damped Spring Settle ($\zeta = 1.0$),
//! Beer-Lambert Diffumination & `K-P-4` Motion-Profile Rig (`VUX-SPEC-11` §4.3, `REQ-SEM-05`).

use vux_math::{
    Camera3D, DiffuminationParams, DiffuminationSample, EasingCurve, EffectiveDisplay,
    MotionProfile, ParallaxParams, ParallaxSample, SpringParams, SpringState, Vec3,
    spring_eval_f64, spring_settle_time,
};
use vux_semantic::cinematics::{
    CameraKeyframe, CameraPose3D, CameraTrajectory, CameraTrajectoryKind, ChoreographyClock,
    PerceptualFocusRig, TransitionTimeline, interpolate_up_shortest_arc,
};
use vux_semantic::error::{SemDiagCode, SemError, norm_zero_f64, require_finite_f64};
use vux_semantic::gate::{SemanticGateReport, verify_semantic_motion};

/// Orchestrates smooth 6-DOF camera fly-throughs, critically damped spring settles ($\zeta = 1.0$),
/// Beer-Lambert depth attenuation, and strict `K-P-4` reduced-motion compliance.
#[derive(Debug, Clone)]
pub struct PresentationChoreographer {
    pub clock: ChoreographyClock,
    pub focus_rig: PerceptualFocusRig,
    pub current_pose: CameraPose3D,
    pub target_pose: CameraPose3D,
    pub trajectory_kind: CameraTrajectoryKind,
    pub transition_duration_s: f64,
    pub overview_mode: bool,
    pub spring_params: SpringParams,
    pub active_rail_samples: Vec<CameraPose3D>,
    pub fov_breathing_rad: f64,
}

impl PresentationChoreographer {
    pub fn new(
        initial_pose: CameraPose3D,
        app_profile: MotionProfile,
        ua_prefers_reduced: bool,
    ) -> Result<Self, SemError> {
        initial_pose.validate()?;
        let mut clock = ChoreographyClock::new(app_profile, ua_prefers_reduced);
        let eff = clock.effective_profile();
        let focus_rig = PerceptualFocusRig {
            display: EffectiveDisplay {
                motion_profile: eff,
                ..EffectiveDisplay::default()
            },
            diffumination: DiffuminationParams::default(),
            parallax: ParallaxParams::default(),
        };
        focus_rig.validate()?;
        clock.app_profile = app_profile;
        Ok(Self {
            clock,
            focus_rig,
            current_pose: initial_pose,
            target_pose: initial_pose,
            trajectory_kind: CameraTrajectoryKind::CatmullRom,
            transition_duration_s: 0.85,
            overview_mode: false,
            spring_params: SpringParams {
                omega0: 11.0,
                zeta: 1.0,
                eps_pos: 1.0e-4,
                eps_vel: 1.0e-4,
            },
            active_rail_samples: vec![initial_pose],
            fov_breathing_rad: 0.035,
        })
    }

    #[inline]
    pub const fn effective_profile(&self) -> MotionProfile {
        self.clock.effective_profile()
    }

    #[inline]
    pub const fn parallax_scale(&self) -> f64 {
        self.clock.parallax_scale()
    }

    pub fn is_transitioning(&self) -> bool {
        let prof = self.effective_profile();
        self.clock
            .active_timeline
            .as_ref()
            .is_some_and(|tl| !tl.is_complete(prof))
    }

    /// Updates the `K-P-4` motion profile and immediately snaps active transitions if `Still`.
    pub fn set_motion_profile(&mut self, app_profile: MotionProfile, ua_prefers_reduced: bool) {
        self.clock.app_profile = app_profile;
        self.clock.ua_prefers_reduced = ua_prefers_reduced;
        let eff = self.effective_profile();
        self.focus_rig.display.motion_profile = eff;
        if eff == MotionProfile::Still {
            self.current_pose = self.target_pose;
            if let Some(ref mut tl) = self.clock.active_timeline {
                tl.elapsed_s = tl.duration_s;
            }
        }
    }

    /// Plans a smooth 4-keyframe $C^1$ 6-DOF fly-through from `self.current_pose` to `target_pose`.
    ///
    /// Under `MotionProfile::Still`, snaps deterministically in `0.0 s` with zero intermediate frames.
    pub fn fly_to(&mut self, target_pose: CameraPose3D, overview: bool) -> Result<(), SemError> {
        target_pose.validate()?;
        self.overview_mode = overview;
        self.target_pose = target_pose;

        let dur = self.transition_duration_s.max(0.1);
        let start = self.current_pose;

        // If start and target nearly coincide, build a clean 2-keyframe trajectory.
        let eye_dist = (target_pose.eye - start.eye).length();
        let tgt_dist = (target_pose.target - start.target).length();
        let trajectory = if eye_dist <= 1.0e-5 && tgt_dist <= 1.0e-5 {
            CameraTrajectory::new(
                CameraTrajectoryKind::Linear,
                vec![
                    CameraKeyframe::new(0.0, start)?,
                    CameraKeyframe::new(dur, target_pose)?,
                ],
            )?
        } else {
            let arc_lift = if overview {
                (eye_dist * 0.22).clamp(0.4, 3.0)
            } else {
                (eye_dist * 0.14).clamp(0.25, 1.8)
            };
            let lateral = (target_pose.eye - start.eye)
                .cross(Vec3::Y)
                .try_normalize()
                .unwrap_or(Vec3::X)
                * (eye_dist * 0.08).min(0.9);

            let mid1_eye = start.eye.lerp(target_pose.eye, 0.33)
                + Vec3::new(0.0, arc_lift, 0.0)
                + lateral;
            let mid2_eye = start.eye.lerp(target_pose.eye, 0.67)
                + Vec3::new(0.0, arc_lift * 0.85, 0.0)
                + lateral * 0.5;
            let mid1_tgt = start.target.lerp(target_pose.target, 0.33);
            let mid2_tgt = start.target.lerp(target_pose.target, 0.67);
            let mid1_up = interpolate_up_shortest_arc(start.up, target_pose.up, 0.33)?;
            let mid2_up = interpolate_up_shortest_arc(start.up, target_pose.up, 0.67)?;
            let breathe = if self.effective_profile() == MotionProfile::Full {
                self.fov_breathing_rad
            } else {
                0.0
            };

            let k0 = CameraKeyframe::new(0.0, start)?;
            let k1 = CameraKeyframe::new(
                dur * 0.33,
                CameraPose3D {
                    eye: mid1_eye,
                    target: mid1_tgt,
                    up: mid1_up,
                    fov_y_rad: (start.fov_y_rad + breathe).clamp(0.2, 2.6),
                },
            )?;
            let k2 = CameraKeyframe::new(
                dur * 0.67,
                CameraPose3D {
                    eye: mid2_eye,
                    target: mid2_tgt,
                    up: mid2_up,
                    fov_y_rad: (target_pose.fov_y_rad + breathe * 0.6).clamp(0.2, 2.6),
                },
            )?;
            let k3 = CameraKeyframe::new(dur, target_pose)?;
            CameraTrajectory::new(self.trajectory_kind, vec![k0, k1, k2, k3])?
        };

        let mut samples = Vec::with_capacity(17);
        for i in 0..=16 {
            let t = (i as f64) / 16.0 * trajectory.duration_s();
            samples.push(trajectory.sample(t)?);
        }
        self.active_rail_samples = samples;

        let easing = match self.effective_profile() {
            MotionProfile::Full => EasingCurve::SmootherStep,
            MotionProfile::Reduce => EasingCurve::CubicInOut,
            MotionProfile::Still => EasingCurve::Linear,
        };
        let tl = TransitionTimeline::new(dur, easing, Some(trajectory))?;
        self.clock.start_transition(tl);

        if self.effective_profile() == MotionProfile::Still {
            self.current_pose = target_pose;
        }
        Ok(())
    }

    /// Advances the choreography clock by `dt_s` seconds and evaluates the active 6-DOF pose.
    pub fn step(&mut self, dt_s: f64) -> Result<CameraPose3D, SemError> {
        let dt = require_finite_f64(dt_s, "PresentationChoreographer::step::dt_s")?;
        if dt < 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("dt_s must be >= 0, got {dt}"),
            });
        }
        let eff = self.effective_profile();
        let norm_progress = self.clock.step(dt)?;
        if eff == MotionProfile::Still {
            self.current_pose = self.target_pose;
            return Ok(self.current_pose);
        }

        if let Some(ref tl) = self.clock.active_timeline
            && let Some(ref traj) = tl.trajectory
        {
            if tl.is_complete(eff) {
                self.current_pose = self.target_pose;
            } else {
                let t_eval = norm_progress * traj.duration_s();
                let mut pose = traj.sample(t_eval)?;
                // Apply critically damped spring micro-settle dampening at tail for zeta = 1.0.
                let spring_st = spring_eval_f64(
                    &self.spring_params,
                    &SpringState::new(Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO),
                    tl.elapsed_s,
                )?;
                let settle_weight = (1.0 - spring_st.pos.x.abs()).clamp(0.0, 1.0);
                pose.eye = pose.eye.lerp(self.target_pose.eye, settle_weight * 0.15);
                pose.target = pose.target.lerp(self.target_pose.target, settle_weight * 0.15);
                pose.validate()?;
                self.current_pose = pose;
            }
        }
        Ok(self.current_pose)
    }

    /// Computes bounded critically damped ($\zeta = 1.0$) settling time via `vux_math::spring_settle_time`.
    pub fn spring_settle_seconds(&self, displacement: f64) -> Result<f64, SemError> {
        let d = require_finite_f64(displacement, "PresentationChoreographer::displacement")?;
        let init = SpringState::new(Vec3::new(d, 0.0, 0.0), Vec3::ZERO);
        Ok(spring_settle_time(&self.spring_params, &init)?)
    }

    /// Converts the active camera pose into a [`Camera3D`] ready for BSP/vector projection.
    pub fn active_camera3d(&self, zoom: f64) -> Result<Camera3D, SemError> {
        self.current_pose.to_camera3d(0.1, 220.0, zoom, false)
    }

    /// Orbits the active 3D stage camera smoothly around `self.current_pose.target`.
    pub fn orbit_stage_camera(&mut self, dyaw: f64, dpitch: f64) {
        if !dyaw.is_finite() || !dpitch.is_finite() {
            return;
        }
        let offset = self.current_pose.eye - self.current_pose.target;
        let radius = offset.length().clamp(1.2, 60.0);
        let horiz = vux_math::det_f64::hypot_f64(offset.x, offset.z).max(1.0e-6);
        let cur_yaw = vux_math::det_f64::atan2_f64(offset.x, offset.z);
        let cur_pitch = vux_math::det_f64::atan2_f64(offset.y, horiz);
        let next_yaw = cur_yaw + dyaw;
        let next_pitch = (cur_pitch + dpitch).clamp(-1.25, 1.25);
        let (sp, cp) = vux_math::det_f64::sincos_f64(next_pitch);
        let (sy, cy) = vux_math::det_f64::sincos_f64(next_yaw);
        let next_eye = self.current_pose.target + Vec3::new(radius * cp * sy, radius * sp, radius * cp * cy);
        let next_pose = CameraPose3D {
            eye: next_eye,
            ..self.current_pose
        };
        if next_pose.validate().is_ok() {
            self.current_pose = next_pose;
            self.target_pose = next_pose;
            self.clock.active_timeline = None;
        }
    }

    /// Evaluates Beer-Lambert atmospheric depth attenuation for a plane at depth `z`.
    pub fn sample_focus_layer(&self, z: f64) -> Result<DiffuminationSample, SemError> {
        self.focus_rig.sample_depth(z, self.effective_profile())
    }

    /// Evaluates focus-invariant affine parallax offset (strictly `0.0` under `MotionProfile::Still`,
    /// scaled `<= 0.3` under `MotionProfile::Reduce`).
    pub fn sample_parallax_offset(
        &self,
        z: f64,
        pointer_u: f64,
        pointer_v: f64,
    ) -> Result<ParallaxSample, SemError> {
        self.focus_rig
            .sample_parallax(z, pointer_u, pointer_v, self.effective_profile())
    }

    /// Runs `vux_semantic::gate::verify_semantic_motion` on the active rig & trajectory.
    pub fn verify_motion_gate(&self, pointer_u: f64, pointer_v: f64) -> SemanticGateReport {
        let traj = self
            .clock
            .active_timeline
            .as_ref()
            .and_then(|tl| tl.trajectory.as_ref());
        let p_shift = self
            .sample_parallax_offset(12.0, pointer_u, pointer_v)
            .map(|s| norm_zero_f64(s.dx.abs().max(s.dy.abs())))
            .unwrap_or(f64::NAN);
        verify_semantic_motion(
            &self.focus_rig,
            traj,
            p_shift,
            self.clock.ua_prefers_reduced,
        )
    }
}
