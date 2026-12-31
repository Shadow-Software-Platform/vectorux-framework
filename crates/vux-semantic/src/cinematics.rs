//! Domain-Agnostic Camera Choreography, Spline Rails, Perceptual Focus Rig & `K-P-4` Clock (`REQ-SEM-05`).

use vux_math::det_f64::{acos_f64, cos_f64, sin_f64};
use vux_math::{
    Camera3D, CubicBezier3, DiffuminationParams, DiffuminationSample, EasingCurve, EffectiveDisplay,
    MotionProfile, ParallaxParams, ParallaxSample, SpringParams, SpringState, Vec3,
    catmull_rom_centripetal, compute_parallax, motion_parallax_scale, resolve_motion_profile,
    sample_diffumination, sample_easing, sample_uniform_cardinal_spline_vec3, spring_eval_f64,
};

use crate::error::{SemDiagCode, SemError, norm_zero_f64, require_finite_f64};

/// Shortest-arc great-circle interpolation of unit `up` vectors (avoids gimbal lock).
pub fn interpolate_up_shortest_arc(u0: Vec3, u1: Vec3, t: f64) -> Result<Vec3, SemError> {
    u0.require_finite()?;
    u1.require_finite()?;
    let u = require_finite_f64(t, "interpolate_up_shortest_arc::t")?.clamp(0.0, 1.0);
    let a = u0.try_normalize()?;
    let b = u1.try_normalize()?;
    let dot = a.dot(b).clamp(-1.0, 1.0);
    if dot > 0.999_999 {
        return Ok(a.lerp(b, u).try_normalize().unwrap_or(a));
    }
    if dot < -0.999_999 {
        // 180-degree opposite up vectors: pick an orthogonal axis deterministically.
        let ortho = if a.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
        let axis = a.cross(ortho).try_normalize().unwrap_or(Vec3::Z);
        let angle = core::f64::consts::PI * u;
        let c = cos_f64(angle);
        let s = sin_f64(angle);
        let rot = a * c + axis.cross(a) * s + axis * (axis.dot(a) * (1.0 - c));
        return Ok(rot.try_normalize().unwrap_or(a));
    }
    let omega = acos_f64(dot);
    let sin_omega = sin_f64(omega).max(1.0e-12);
    let w0 = sin_f64((1.0 - u) * omega) / sin_omega;
    let w1 = sin_f64(u * omega) / sin_omega;
    Ok((a * w0 + b * w1).try_normalize().unwrap_or(a))
}

/// 6-DOF + FOV camera pose in 3D space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPose3D {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub fov_y_rad: f64,
}

impl Default for CameraPose3D {
    fn default() -> Self {
        Self {
            eye: Vec3::new(0.0, 2.0, 8.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
        }
    }
}

impl CameraPose3D {
    pub fn validate(&self) -> Result<(), SemError> {
        self.eye.require_finite()?;
        self.target.require_finite()?;
        self.up.require_finite()?;
        let fov = require_finite_f64(self.fov_y_rad, "CameraPose3D::fov_y_rad")?;
        if fov <= 0.0 || fov >= core::f64::consts::PI {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidCameraPose,
                detail: format!("CameraPose3D fov_y_rad must be in (0, pi), got {fov}"),
            });
        }
        if (self.target - self.eye).length() <= 1.0e-12 {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidCameraPose,
                detail: String::from("CameraPose3D eye and target must not coincide"),
            });
        }
        if self.up.length() <= 1.0e-12 {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidCameraPose,
                detail: String::from("CameraPose3D up vector must be non-zero"),
            });
        }
        Ok(())
    }

    pub fn to_camera3d(
        &self,
        z_near: f64,
        z_far: f64,
        zoom: f64,
        orthographic: bool,
    ) -> Result<Camera3D, SemError> {
        self.validate()?;
        let zn = require_finite_f64(z_near, "CameraPose3D::z_near")?;
        let zf = require_finite_f64(z_far, "CameraPose3D::z_far")?;
        let zm = require_finite_f64(zoom, "CameraPose3D::zoom")?;
        if zn <= 0.0 || zf <= zn || zm <= 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidCameraPose,
                detail: format!("Invalid Camera3D clip/zoom ({zn}, {zf}, {zm})"),
            });
        }
        Ok(Camera3D {
            eye: self.eye,
            target: self.target,
            up: self.up,
            fov_y_rad: self.fov_y_rad,
            z_near: zn,
            z_far: zf,
            zoom: zm,
            orthographic,
        })
    }
}

/// Timed camera keyframe along a trajectory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraKeyframe {
    pub time_s: f64,
    pub pose: CameraPose3D,
}

impl CameraKeyframe {
    pub fn new(time_s: f64, pose: CameraPose3D) -> Result<Self, SemError> {
        let t = require_finite_f64(time_s, "CameraKeyframe::time_s")?;
        if t < 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("CameraKeyframe time_s must be >= 0, got {t}"),
            });
        }
        pose.validate()?;
        Ok(Self { time_s: t, pose })
    }
}

/// Camera interpolation family.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraTrajectoryKind {
    Linear,
    CubicBezier,
    CardinalSpline,
    CatmullRom,
    SpringDriven { omega0: f64, zeta: f64 },
}

/// Smooth 6-DOF camera trajectory over strictly monotonic keyframes.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraTrajectory {
    pub kind: CameraTrajectoryKind,
    pub keyframes: Vec<CameraKeyframe>,
}

impl CameraTrajectory {
    pub fn new(
        kind: CameraTrajectoryKind,
        keyframes: Vec<CameraKeyframe>,
    ) -> Result<Self, SemError> {
        let traj = Self { kind, keyframes };
        traj.validate()?;
        Ok(traj)
    }

    pub fn validate(&self) -> Result<(), SemError> {
        if self.keyframes.is_empty() {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidCameraPose,
                detail: String::from("CameraTrajectory requires >= 1 keyframe"),
            });
        }
        let mut prev_t = -1.0;
        for (i, kf) in self.keyframes.iter().enumerate() {
            let t = require_finite_f64(kf.time_s, "CameraKeyframe::time_s")?;
            if t < 0.0 || (i > 0 && t <= prev_t) {
                return Err(SemError::InvalidConstraint {
                    code: SemDiagCode::InvalidCameraPose,
                    detail: format!(
                        "CameraKeyframe[{i}] time_s ({t}) must be strictly increasing >= 0"
                    ),
                });
            }
            kf.pose.validate()?;
            prev_t = t;
        }
        if let CameraTrajectoryKind::SpringDriven { omega0, zeta } = self.kind {
            let w0 = require_finite_f64(omega0, "SpringDriven::omega0")?;
            let z = require_finite_f64(zeta, "SpringDriven::zeta")?;
            if w0 <= 0.0 || z <= 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidDimension,
                    detail: format!("SpringDriven requires omega0 > 0 and zeta > 0, got ({w0}, {z})"),
                });
            }
        }
        Ok(())
    }

    pub fn duration_s(&self) -> f64 {
        match (self.keyframes.first(), self.keyframes.last()) {
            (Some(a), Some(b)) => (b.time_s - a.time_s).max(0.0),
            _ => 0.0,
        }
    }

    /// Evaluates the camera pose at `time_s`, clamping outside the keyframe range.
    pub fn sample(&self, time_s: f64) -> Result<CameraPose3D, SemError> {
        self.validate()?;
        let t = require_finite_f64(time_s, "CameraTrajectory::sample::time_s")?;
        if self.keyframes.len() == 1 || t <= self.keyframes[0].time_s {
            return Ok(self.keyframes[0].pose);
        }
        let last_idx = self.keyframes.len() - 1;
        if t >= self.keyframes[last_idx].time_s {
            return Ok(self.keyframes[last_idx].pose);
        }

        let mut seg = 0usize;
        for i in 0..last_idx {
            if t >= self.keyframes[i].time_s && t <= self.keyframes[i + 1].time_s {
                seg = i;
                break;
            }
        }

        let dt = (self.keyframes[seg + 1].time_s - self.keyframes[seg].time_s).max(1.0e-12);
        let u_raw = ((t - self.keyframes[seg].time_s) / dt).clamp(0.0, 1.0);

        let k0 = &self.keyframes[seg.saturating_sub(1)].pose;
        let k1 = &self.keyframes[seg].pose;
        let k2 = &self.keyframes[seg + 1].pose;
        let k3 = &self.keyframes[(seg + 2).min(last_idx)].pose;

        let u = match self.kind {
            CameraTrajectoryKind::SpringDriven { omega0, zeta } => {
                let params = SpringParams {
                    omega0,
                    zeta,
                    eps_pos: 1.0e-4,
                    eps_vel: 1.0e-4,
                };
                let init = SpringState::new(Vec3::new(-1.0, 0.0, 0.0), Vec3::ZERO);
                let s0 = 1.0 + spring_eval_f64(&params, &init, 0.0)?.pos.x;
                let s_end = 1.0 + spring_eval_f64(&params, &init, dt)?.pos.x;
                let s_cur = 1.0 + spring_eval_f64(&params, &init, u_raw * dt)?.pos.x;
                let span = s_end - s0;
                if span.abs() > 1.0e-9 {
                    ((s_cur - s0) / span).clamp(0.0, 1.25)
                } else {
                    u_raw
                }
            }
            _ => u_raw,
        };

        let (eye, target) = match self.kind {
            CameraTrajectoryKind::Linear | CameraTrajectoryKind::SpringDriven { .. } => {
                (k1.eye.lerp(k2.eye, u), k1.target.lerp(k2.target, u))
            }
            CameraTrajectoryKind::CubicBezier => {
                let t1 = (k2.eye - k0.eye) * 0.25;
                let t2 = (k3.eye - k1.eye) * 0.25;
                let c_eye = CubicBezier3::new(k1.eye, k1.eye + t1, k2.eye - t2, k2.eye);
                let tt1 = (k2.target - k0.target) * 0.25;
                let tt2 = (k3.target - k1.target) * 0.25;
                let c_tgt = CubicBezier3::new(k1.target, k1.target + tt1, k2.target - tt2, k2.target);
                (c_eye.evaluate(u)?, c_tgt.evaluate(u)?)
            }
            CameraTrajectoryKind::CardinalSpline => (
                sample_uniform_cardinal_spline_vec3(k0.eye, k1.eye, k2.eye, k3.eye, u)?,
                sample_uniform_cardinal_spline_vec3(
                    k0.target, k1.target, k2.target, k3.target, u,
                )?,
            ),
            CameraTrajectoryKind::CatmullRom => (
                catmull_rom_centripetal(k0.eye, k1.eye, k2.eye, k3.eye)?.evaluate(u)?,
                catmull_rom_centripetal(k0.target, k1.target, k2.target, k3.target)?.evaluate(u)?,
            ),
        };

        let up = interpolate_up_shortest_arc(k1.up, k2.up, u.clamp(0.0, 1.0))?;
        let fov_y_rad = norm_zero_f64(k1.fov_y_rad + (k2.fov_y_rad - k1.fov_y_rad) * u.clamp(0.0, 1.0));
        let pose = CameraPose3D {
            eye,
            target,
            up,
            fov_y_rad: fov_y_rad.clamp(0.05, core::f64::consts::PI - 0.05),
        };
        pose.validate()?;
        Ok(pose)
    }
}

/// Bounded transition timeline with easing and optional 6-DOF camera trajectory.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionTimeline {
    pub duration_s: f64,
    pub elapsed_s: f64,
    pub easing: EasingCurve,
    pub trajectory: Option<CameraTrajectory>,
}

impl TransitionTimeline {
    pub fn new(
        duration_s: f64,
        easing: EasingCurve,
        trajectory: Option<CameraTrajectory>,
    ) -> Result<Self, SemError> {
        let dur = require_finite_f64(duration_s, "TransitionTimeline::duration_s")?;
        if dur < 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("TransitionTimeline duration_s must be >= 0, got {dur}"),
            });
        }
        if let Some(ref tr) = trajectory {
            tr.validate()?;
        }
        Ok(Self {
            duration_s: dur,
            elapsed_s: 0.0,
            easing,
            trajectory,
        })
    }

    pub fn progress_normalized(&self, profile: MotionProfile) -> Result<f64, SemError> {
        if profile == MotionProfile::Still || self.duration_s <= 1.0e-12 {
            return Ok(1.0);
        }
        let raw = (self.elapsed_s / self.duration_s).clamp(0.0, 1.0);
        Ok(sample_easing(self.easing, raw)?)
    }

    pub fn advance(&mut self, dt_s: f64, profile: MotionProfile) -> Result<f64, SemError> {
        let dt = require_finite_f64(dt_s, "TransitionTimeline::dt_s")?;
        if dt < 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("TransitionTimeline dt_s must be >= 0, got {dt}"),
            });
        }
        if profile == MotionProfile::Still {
            self.elapsed_s = self.duration_s;
            return Ok(1.0);
        }
        self.elapsed_s = (self.elapsed_s + dt).min(self.duration_s);
        self.progress_normalized(profile)
    }

    pub fn is_complete(&self, profile: MotionProfile) -> bool {
        profile == MotionProfile::Still || self.elapsed_s >= self.duration_s - 1.0e-12
    }
}

/// Perceptual Beer-Lambert diffumination and affine parallax rig (`K-P-4`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PerceptualFocusRig {
    pub display: EffectiveDisplay,
    pub diffumination: DiffuminationParams,
    pub parallax: ParallaxParams,
}

impl PerceptualFocusRig {
    pub fn validate(&self) -> Result<(), SemError> {
        self.display.validate()?;
        self.diffumination.validate()?;
        self.parallax.validate()?;
        Ok(())
    }

    #[inline]
    pub const fn resolve_profile(
        &self,
        ua_prefers_reduced: bool,
        override_profile: Option<MotionProfile>,
    ) -> MotionProfile {
        resolve_motion_profile(
            ua_prefers_reduced,
            self.display.motion_profile,
            override_profile,
        )
    }

    pub fn sample_depth(
        &self,
        z: f64,
        effective_profile: MotionProfile,
    ) -> Result<DiffuminationSample, SemError> {
        let ed = EffectiveDisplay {
            motion_profile: effective_profile,
            ..self.display
        };
        Ok(sample_diffumination(&ed, &self.diffumination, z)?)
    }

    pub fn sample_parallax(
        &self,
        z: f64,
        u: f64,
        v: f64,
        effective_profile: MotionProfile,
    ) -> Result<ParallaxSample, SemError> {
        let ed = EffectiveDisplay {
            motion_profile: effective_profile,
            ..self.display
        };
        Ok(compute_parallax(&ed, &self.parallax, z, u, v)?)
    }
}

/// Deterministic choreography clock strictly gated by `K-P-4` `resolve_motion_profile`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChoreographyClock {
    pub app_profile: MotionProfile,
    pub ua_prefers_reduced: bool,
    pub override_profile: Option<MotionProfile>,
    pub time_s: f64,
    pub active_timeline: Option<TransitionTimeline>,
}

impl Default for ChoreographyClock {
    fn default() -> Self {
        Self {
            app_profile: MotionProfile::Full,
            ua_prefers_reduced: false,
            override_profile: None,
            time_s: 0.0,
            active_timeline: None,
        }
    }
}

impl ChoreographyClock {
    pub fn new(app_profile: MotionProfile, ua_prefers_reduced: bool) -> Self {
        Self {
            app_profile,
            ua_prefers_reduced,
            override_profile: None,
            time_s: 0.0,
            active_timeline: None,
        }
    }

    #[inline]
    pub const fn effective_profile(&self) -> MotionProfile {
        resolve_motion_profile(
            self.ua_prefers_reduced,
            self.app_profile,
            self.override_profile,
        )
    }

    #[inline]
    pub const fn parallax_scale(&self) -> f64 {
        motion_parallax_scale(self.effective_profile())
    }

    pub fn start_transition(&mut self, timeline: TransitionTimeline) {
        let mut tl = timeline;
        if self.effective_profile() == MotionProfile::Still {
            tl.elapsed_s = tl.duration_s;
        }
        self.active_timeline = Some(tl);
    }

    pub fn step(&mut self, dt_s: f64) -> Result<f64, SemError> {
        let dt = require_finite_f64(dt_s, "ChoreographyClock::dt_s")?;
        if dt < 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("ChoreographyClock dt_s must be >= 0, got {dt}"),
            });
        }
        self.time_s = norm_zero_f64(self.time_s + dt);
        let prof = self.effective_profile();
        if let Some(ref mut tl) = self.active_timeline {
            tl.advance(dt, prof)
        } else {
            Ok(1.0)
        }
    }

    /// One-way K-P-4 motion profile synchronization into Tier-1 `vux_runtime::MotionController`
    /// (`VUX-SPEC-13` §4.2.1; preserves the acyclic `vux-semantic -> vux-runtime -> vux-math` DAG).
    pub fn sync_to_runtime_motion(&self, ctrl: &mut vux_runtime::MotionController) {
        ctrl.app_profile = self.app_profile;
        ctrl.ua_prefers_reduced = self.ua_prefers_reduced;
        ctrl.override_profile = self.override_profile;
    }
}

#[cfg(test)]
mod p2_runtime_sync_tests {
    use super::*;

    #[test]
    fn choreography_clock_syncs_kp4_profile_one_way_to_runtime_motion_controller() {
        let mut clock = ChoreographyClock::new(MotionProfile::Full, true);
        let mut ctrl = vux_runtime::MotionController::new();
        assert_eq!(ctrl.effective_profile(), MotionProfile::Full);

        clock.sync_to_runtime_motion(&mut ctrl);
        assert_eq!(ctrl.effective_profile(), MotionProfile::Reduce);

        clock.override_profile = Some(MotionProfile::Still);
        clock.sync_to_runtime_motion(&mut ctrl);
        assert_eq!(ctrl.effective_profile(), MotionProfile::Still);
    }
}
