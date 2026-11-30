//! 3D Native UI Kinematics & Continuous Vector Field Dynamics (`VUX-SPEC-01` §7).
//!
//! Includes:
//! - Exact 3-branch overflow-free dimensionless Spring-Damper ODE (`spring_eval` / `spring_eval_f64`)
//! - Unified `C^inf` Lyapunov settling time (`spring_settle_time`) continuous across `zeta = 1`
//! - `SpringStepperQ30::from_params` with `u32::MAX` cyclic guard for `zeta == 0`
//! - Bounded periodic oscillator (`PeriodicOscillator`)
//! - Regularized vector fields: Plummer gravity, Lamb-Oseen vortex, Wendland C2 cursor field
//! - Optimal `f64` finite-difference divergence & curl (`h = eps_f64^(1/3) * max(1, ||p||_inf)`)
//! - All-stage stagnation-guarded adaptive RK4 streamline integrator (`rk4_step_guarded`)

#[cfg(feature = "alloc")]
use alloc::vec::Vec;

use crate::curve::CubicBezier3;
use crate::det_f64::{
    TAU, abs_f64, ceil_f64, exp_f64, expm1_f64, hypot_f64, ln_f64, require_finite,
    round_ties_even_f64, sincos_f64, sqrt_f64,
};
use crate::error::VuxError;
use crate::fixed::{Q30, SpringStepperQ30};
use crate::vec::Vec3;

/// Spring-damper physical parameters (`omega0 > 0`, `zeta >= 0`, `eps_pos > 0`, `eps_vel > 0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringParams {
    pub omega0: f64,
    pub zeta: f64,
    pub eps_pos: f64,
    pub eps_vel: f64,
}

impl SpringParams {
    pub fn validate(&self) -> Result<(), VuxError> {
        require_finite(self.omega0)?;
        require_finite(self.zeta)?;
        require_finite(self.eps_pos)?;
        require_finite(self.eps_vel)?;
        if self.omega0 <= 0.0 || self.zeta < 0.0 || self.eps_pos <= 0.0 || self.eps_vel <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(())
    }
}

/// 3D displacement-velocity spring state `(u(t), u'(t))`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SpringState {
    pub pos: Vec3,
    pub vel: Vec3,
}

impl SpringState {
    #[inline]
    pub const fn new(pos: Vec3, vel: Vec3) -> Self {
        Self { pos, vel }
    }

    #[inline]
    pub fn require_finite(&self) -> Result<(), VuxError> {
        self.pos.require_finite()?;
        self.vel.require_finite()?;
        Ok(())
    }
}

/// Unified `C^inf` Lyapunov settling time `T_settle` (`VUX-SPEC-01` §7.1, Theorem 5.1).
///
/// Continuous across `zeta = 1`, equals `0.0` at rest or within tolerance, returns `+Inf`
/// for undamped cyclic oscillators (`zeta == 0`), and bounds BOTH `||u(t)||_2 <= eps_pos`
/// AND `||v(t)||_2 <= eps_vel` for all `t >= T_settle`.
pub fn spring_settle_time(params: &SpringParams, init: &SpringState) -> Result<f64, VuxError> {
    params.validate()?;
    init.require_finite()?;

    if params.zeta == 0.0 {
        return Ok(f64::INFINITY);
    }
    if init.pos == Vec3::ZERO && init.vel == Vec3::ZERO {
        return Ok(0.0);
    }

    let z = params.zeta;
    let (delta, two_zeta_delta) = if z > 1.0e8 {
        let iz = 1.0 / z;
        let denom = 1.0 + iz * iz;
        (iz / denom, 2.0 / denom)
    } else {
        let d = z / (1.0 + z * z);
        (d, 2.0 * z * d)
    };

    // P = [[1 + 2*z*d, d], [d, 1]], strictly positive definite for all z > 0.
    let p11 = 1.0 + two_zeta_delta;
    let half_diff = 0.5 * two_zeta_delta;
    let rad = hypot_f64(half_diff, delta);
    let lam_max = 0.5 * (p11 + 1.0) + rad;
    // det(P) = p11 - delta^2 > 1.0; avoids any subtractive cancellation in lam_min.
    let det_p = p11 - delta * delta;
    let lam_min = det_p / lam_max;
    let gamma = delta / lam_max;

    // Dimensionless state y = (u, v / omega0), scaled by max_abs for overflow immunity.
    let y0 = init.pos;
    let y1 = init.vel / params.omega0;
    let sy = y0.max_abs().max(y1.max_abs());
    if sy == 0.0 {
        return Ok(0.0);
    }
    let y0s = y0 / sy;
    let y1s = y1 / sy;
    let v_scaled = (p11 * y0s.length_sq() + 2.0 * delta * y0s.dot(y1s) + y1s.length_sq()).max(0.0);
    let e0 = sy * sqrt_f64(v_scaled / lam_min);

    let eps_vel_dim = params.eps_vel / params.omega0;
    let eps_eff = if params.eps_pos <= eps_vel_dim {
        params.eps_pos
    } else {
        eps_vel_dim
    };
    if e0 <= eps_eff {
        return Ok(0.0);
    }
    let ratio = e0 / eps_eff;
    let ln_ratio = if ratio.is_finite() {
        ln_f64(ratio)
    } else {
        ln_f64(e0) - ln_f64(eps_eff)
    };
    Ok(ln_ratio / (params.omega0 * gamma))
}

/// Exact 3-branch overflow-free dimensionless Spring-Damper ODE evaluator (`VUX-SPEC-01` §7.1).
///
/// Handles all damping regimes (`zeta < 1`, near/exact `zeta == 1`, `zeta > 1` via `expm1`)
/// with zero `omega0^2` overflow (exact even at `omega0 = 1e160, zeta = 1, t = 1e-160` and
/// `zeta = 1e9, v0 = 10, t = 1e-12`). Accepts `t = +Inf` cleanly when `zeta > 0`, snapping to rest.
pub fn spring_eval(params: &SpringParams, init: &SpringState, t: f64) -> Result<SpringState, VuxError> {
    params.validate()?;
    init.require_finite()?;

    if t.is_nan() || (t.is_infinite() && t < 0.0) {
        return Err(VuxError::NonFiniteInput);
    }
    if t == f64::INFINITY {
        return if params.zeta > 0.0 {
            Ok(SpringState::default())
        } else {
            Err(VuxError::NonFiniteInput)
        };
    }
    if t <= 0.0 {
        return Ok(*init);
    }
    if init.pos == Vec3::ZERO && init.vel == Vec3::ZERO {
        return Ok(SpringState::default());
    }

    if params.zeta > 0.0 {
        let t_settle = spring_settle_time(params, init)?;
        if t >= t_settle {
            return Ok(SpringState::default());
        }
    }

    let w0 = params.omega0;
    let z = params.zeta;
    let u0 = init.pos;
    let v0 = init.vel;
    let tau = w0 * t;
    if !tau.is_finite() {
        return if z > 0.0 {
            Ok(SpringState::default())
        } else {
            Err(VuxError::NonFiniteInput)
        };
    }
    let alpha_t = z * tau;

    // For underdamped/critical springs (0 < z <= 1), exp(-alpha_t) underflows to exact 0.0
    // beyond alpha_t > 750; snap immediately before forming tau * w0 to avoid (+Inf) * 0 = NaN.
    if z > 0.0 && z <= 1.0 && alpha_t > 750.0 {
        return Ok(SpringState::default());
    }

    // Determine whether |sigma * t^2| <= 1e-3 without squaring huge (tau * s).
    let near_critical = if z == 1.0 {
        true
    } else if z > 1.0e8 {
        let iz = 1.0 / z;
        let s_over_z = sqrt_f64((1.0 - iz) * (1.0 + iz));
        let omega_h_t = (tau * z) * s_over_z;
        omega_h_t <= 0.031_622_776_601_683_8 // sqrt(1e-3)
    } else {
        let diff = abs_f64((1.0 - z) * (1.0 + z));
        let mag = tau * sqrt_f64(diff);
        mag * mag <= 1.0e-3
    };

    if near_critical {
        // When near-critical (|omega_h * t| <= 0.032) and damped with alpha_t > 750,
        // the slowest mode exp(-(alpha_t - omega_h * t)) is already exact 0.0.
        if z > 0.0 && alpha_t > 750.0 {
            return Ok(SpringState::default());
        }
        // Branch 1: Near-critical & exact critical (|sigma t^2| <= 1e-3, dimensionless, zero w0^2).
        let sigma_t2 = if z == 1.0 {
            0.0
        } else if z > 1.0e8 {
            let iz = 1.0 / z;
            let s_over_z = sqrt_f64((1.0 - iz) * (1.0 + iz));
            let wht = (tau * z) * s_over_z;
            -(wht * wht)
        } else {
            let m = tau * sqrt_f64(abs_f64((1.0 - z) * (1.0 + z)));
            if z < 1.0 { m * m } else { -(m * m) }
        };
        let st2_2 = sigma_t2 * sigma_t2;
        let st2_3 = st2_2 * sigma_t2;
        let c0 = 1.0 - sigma_t2 / 2.0 + st2_2 / 24.0 - st2_3 / 720.0;
        let s1_tilde = tau * (1.0 - sigma_t2 / 6.0 + st2_2 / 120.0 - st2_3 / 5_040.0);
        let decay = exp_f64(-alpha_t);

        let pos = (u0 * c0 + (v0 / w0 + u0 * z) * s1_tilde) * decay;
        let vel = (v0 * c0 - (v0 * z + u0 * w0) * s1_tilde) * decay;
        return Ok(SpringState { pos, vel });
    }

    if z < 1.0 {
        // Branch 2: Underdamped (0 <= zeta < 1, |sigma t^2| > 1e-3).
        let q_tilde = sqrt_f64((1.0 - z) * (1.0 + z));
        let wd_t = tau * q_tilde;
        let (sin_w, cos_w) = sincos_f64(wd_t);
        let decay = exp_f64(-alpha_t);

        let pos = (u0 * cos_w + (v0 / w0 + u0 * z) * (sin_w / q_tilde)) * decay;
        let vel = (v0 * cos_w - (v0 * z + u0 * w0) * (sin_w / q_tilde)) * decay;
        return Ok(SpringState { pos, vel });
    }

    // Branch 3: Overdamped (all zeta > 1, |sigma t^2| > 1e-3, overflow-safe & cancellation-free expm1).
    let (s, z_plus) = if z > 1.0e8 {
        let iz = 1.0 / z;
        let s_over_z = sqrt_f64((1.0 - iz) * (1.0 + iz));
        (z * s_over_z, z * (1.0 + s_over_z))
    } else {
        let sv = sqrt_f64((z - 1.0) * (z + 1.0));
        (sv, z + sv)
    };

    let r1_t = -tau / z_plus;
    if r1_t < -750.0 {
        return Ok(SpringState::default());
    }
    let omega_h_t = tau * s;
    let exp_r1 = exp_f64(r1_t);
    let em1 = expm1_f64(-2.0 * omega_h_t);
    let exp_neg2 = exp_f64(-2.0 * omega_h_t);

    // Avoid intermediate w0 * u0 overflow when w0 and s are both large by dividing w0 / (2*s).
    let coeff_u = em1 / (2.0 * s);
    let pos = (u0 - (v0 / w0 + u0 / z_plus) * coeff_u) * exp_r1;
    let w0_over_2s = (w0 / s) * 0.5;
    let vel = (v0 * exp_neg2 + (u0 * w0_over_2s + (v0 / z_plus) / (2.0 * s)) * em1) * exp_r1;
    Ok(SpringState { pos, vel })
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn spring_eval_f64(
    params: &SpringParams,
    init: &SpringState,
    t: f64,
) -> Result<SpringState, VuxError> {
    spring_eval(params, init, t)
}

impl SpringStepperQ30 {
    /// Precomputes the exact dimensionless `2x2` Q2.30 state-transition matrix `Phi(dt)`
    /// and integer settle tick cap `N_settle = ceil(T_settle / dt)` (`u32::MAX` for cyclic `zeta == 0`).
    pub fn from_params(
        params: &SpringParams,
        init_u: f64,
        init_v: f64,
        dt: f64,
    ) -> Result<Self, VuxError> {
        params.validate()?;
        require_finite(init_u)?;
        require_finite(init_v)?;
        require_finite(dt)?;
        if dt <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }

        // Evaluate columns of Phi(dt) in dimensionless coordinates (u, y = v / omega0)
        // with relaxed tolerances so single-tick dt transition never triggers early settle snap.
        let step_params = SpringParams {
            omega0: params.omega0,
            zeta: params.zeta,
            eps_pos: 1.0e-300,
            eps_vel: 1.0e-300,
        };
        let col0 = spring_eval_f64(
            &step_params,
            &SpringState::new(Vec3::X, Vec3::ZERO),
            dt,
        )?;
        let col1 = spring_eval_f64(
            &step_params,
            &SpringState::new(Vec3::ZERO, Vec3::new(params.omega0, 0.0, 0.0)),
            dt,
        )?;

        let q30_scale = (1u64 << 30) as f64;
        let to_q30 = |v: f64| -> Result<Q30, VuxError> {
            require_finite(v)?;
            if !(-2.0..2.0).contains(&v) {
                return Err(VuxError::DomainOverflow);
            }
            let r = round_ties_even_f64(v * q30_scale);
            let clamped = r.clamp(i32::MIN as f64, i32::MAX as f64);
            Ok(Q30(clamped as i32))
        };

        let phi = [
            [to_q30(col0.pos.x)?, to_q30(col1.pos.x)?],
            [
                to_q30(col0.vel.x / params.omega0)?,
                to_q30(col1.vel.x / params.omega0)?,
            ],
        ];

        let init_state = SpringState::new(Vec3::new(init_u, 0.0, 0.0), Vec3::new(init_v, 0.0, 0.0));
        let t_settle = spring_settle_time(params, &init_state)?;
        let settle_ticks = if params.zeta == 0.0 {
            // Cyclic undamped oscillator (zeta == 0): sentinel u32::MAX disables zero snap.
            u32::MAX
        } else if !t_settle.is_finite() {
            // Damped oscillator whose analytical settle time overflowed f64: clamp to max finite tick cap.
            u32::MAX - 1
        } else if t_settle <= 0.0 {
            0
        } else {
            let ticks_f = ceil_f64(t_settle / dt);
            if !ticks_f.is_finite() || ticks_f >= (u32::MAX - 1) as f64 {
                u32::MAX - 1
            } else {
                ticks_f as u32
            }
        };

        Ok(Self::new_precomputed(phi, settle_ticks))
    }
}

/// Bounded periodic harmonic oscillator (used for indeterminate `<progress>` & cyclic pulses).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeriodicOscillator {
    pub center: f64,
    pub amplitude: f64,
    pub omega: f64,
    pub phase0: f64,
}

impl PeriodicOscillator {
    pub fn new(center: f64, amplitude: f64, omega: f64, phase0: f64) -> Result<Self, VuxError> {
        require_finite(center)?;
        require_finite(amplitude)?;
        require_finite(omega)?;
        require_finite(phase0)?;
        if amplitude < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(Self {
            center,
            amplitude,
            omega,
            phase0,
        })
    }

    /// Evaluates `(position, velocity)` at time `t` with guaranteed bounded excursion
    /// `|pos - center| <= amplitude`.
    pub fn eval(&self, t: f64) -> Result<(f64, f64), VuxError> {
        require_finite(t)?;
        let (s, c) = sincos_f64(self.omega * t + self.phase0);
        Ok((
            self.center + self.amplitude * c,
            -self.amplitude * self.omega * s,
        ))
    }
}

// ============================================================================
// Continuous Regularized Vector Fields & Stagnation-Guarded Adaptive RK4
// ============================================================================

/// Continuous 3D vector field interface.
pub trait VectorField3D {
    fn eval(&self, p: Vec3) -> Result<Vec3, VuxError>;
}

/// Plummer regularized spatial gravity well: `F(p) = -g * r / (||r||^2 + r0^2)^(3/2)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlummerGravityField {
    pub center: Vec3,
    pub strength: f64,
    pub softening_r0: f64,
}

impl PlummerGravityField {
    pub fn new(center: Vec3, strength: f64, softening_r0: f64) -> Result<Self, VuxError> {
        center.require_finite()?;
        require_finite(strength)?;
        require_finite(softening_r0)?;
        if softening_r0 <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(Self {
            center,
            strength,
            softening_r0,
        })
    }
}

impl VectorField3D for PlummerGravityField {
    fn eval(&self, p: Vec3) -> Result<Vec3, VuxError> {
        p.require_finite()?;
        let r = p - self.center;
        let r_max = r.max_abs();
        if r_max == 0.0 || self.strength == 0.0 {
            return Ok(Vec3::ZERO);
        }
        // Max-scale r and softening_r0 together so squaring never underflows/overflows
        // even for softening_r0 = 1e-200 or ||r|| = 1e200.
        let m = if r_max >= self.softening_r0 {
            r_max
        } else {
            self.softening_r0
        };
        let rs = r / m;
        let r0s = self.softening_r0 / m;
        let s_scaled = rs.length_sq() + r0s * r0s;
        let denom_scaled = s_scaled * sqrt_f64(s_scaled);
        let coeff = ((-self.strength / denom_scaled) / m) / m;
        Ok(rs * coeff)
    }
}

/// Lamb-Oseen solenoidal vortex field (`div F == 0`):
/// `F(p) = (gamma / (2*pi)) * (axis x r) / (||r_perp||^2 + r0^2)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LambOseenVortexField {
    pub center: Vec3,
    pub axis: Vec3,
    pub circulation: f64,
    pub core_r0: f64,
}

impl LambOseenVortexField {
    pub fn new(center: Vec3, axis: Vec3, circulation: f64, core_r0: f64) -> Result<Self, VuxError> {
        center.require_finite()?;
        let unit_axis = axis.try_normalize()?;
        require_finite(circulation)?;
        require_finite(core_r0)?;
        if core_r0 <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(Self {
            center,
            axis: unit_axis,
            circulation,
            core_r0,
        })
    }
}

impl VectorField3D for LambOseenVortexField {
    fn eval(&self, p: Vec3) -> Result<Vec3, VuxError> {
        p.require_finite()?;
        let r = p - self.center;
        let r_par = self.axis * r.dot(self.axis);
        let r_perp = r - r_par;
        let rp_max = r_perp.max_abs();
        if rp_max == 0.0 || self.circulation == 0.0 {
            return Ok(Vec3::ZERO);
        }
        let m = if rp_max >= self.core_r0 {
            rp_max
        } else {
            self.core_r0
        };
        let rps = r_perp / m;
        let r0s = self.core_r0 / m;
        let denom_scaled = rps.length_sq() + r0s * r0s;
        let tang_scaled = self.axis.cross(rps);
        Ok(tang_scaled * ((self.circulation / (TAU * denom_scaled)) / m))
    }
}

/// Compactly supported `C^2` Wendland cursor focus field (`w(q) = max(1 - q, 0)^4 * (4*q + 1)`).
///
/// Evaluates `F(p) = -strength * w(||p - center|| / radius) * ((p - center) / radius)`,
/// which is genuinely `C^2` everywhere on `R^3` including at `p == center` (no `1 / dist`
/// singularity) and across the compact support boundary `||p - center|| == radius`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WendlandCursorField {
    pub center: Vec3,
    pub radius: f64,
    pub strength: f64,
}

impl WendlandCursorField {
    pub fn new(center: Vec3, radius: f64, strength: f64) -> Result<Self, VuxError> {
        center.require_finite()?;
        require_finite(radius)?;
        require_finite(strength)?;
        if radius <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(Self {
            center,
            radius,
            strength,
        })
    }

    #[inline]
    pub fn kernel_psi(u: f64) -> f64 {
        if u >= 1.0 {
            return 0.0;
        }
        let q = if u <= 0.0 { 0.0 } else { u };
        let um = 1.0 - q;
        let um2 = um * um;
        um2 * um2 * (4.0 * q + 1.0)
    }
}

impl VectorField3D for WendlandCursorField {
    fn eval(&self, p: Vec3) -> Result<Vec3, VuxError> {
        p.require_finite()?;
        let r = p - self.center;
        let dist = r.length();
        if dist >= self.radius || dist == 0.0 {
            return Ok(Vec3::ZERO);
        }
        let q = dist / self.radius;
        let w = Self::kernel_psi(q);
        Ok((r / self.radius) * (-self.strength * w))
    }
}

/// Optimal central finite-difference step for `f64` differential operators (`eps_f64^(1/3) * max(1, ||p||_inf)`).
#[inline]
pub fn optimal_fd_step_f64(p: Vec3) -> f64 {
    const EPS_CBRT: f64 = 4.806_217_383_937_348e-6; // (2^-53)^(1/3)
    EPS_CBRT * p.max_abs().max(1.0)
}

/// Central finite-difference divergence `div F(p)` in `f64`.
pub fn fd_divergence_f64<F: VectorField3D>(field: &F, p: Vec3) -> Result<f64, VuxError> {
    p.require_finite()?;
    let h = optimal_fd_step_f64(p);
    let inv_2h = 0.5 / h;
    let dx = (field.eval(p + Vec3::X * h)?.x - field.eval(p - Vec3::X * h)?.x) * inv_2h;
    let dy = (field.eval(p + Vec3::Y * h)?.y - field.eval(p - Vec3::Y * h)?.y) * inv_2h;
    let dz = (field.eval(p + Vec3::Z * h)?.z - field.eval(p - Vec3::Z * h)?.z) * inv_2h;
    Ok(dx + dy + dz)
}

/// Central finite-difference curl `curl F(p)` in `f64`.
pub fn fd_curl_f64<F: VectorField3D>(field: &F, p: Vec3) -> Result<Vec3, VuxError> {
    p.require_finite()?;
    let h = optimal_fd_step_f64(p);
    let inv_2h = 0.5 / h;
    let fx_p = field.eval(p + Vec3::X * h)?;
    let fx_m = field.eval(p - Vec3::X * h)?;
    let fy_p = field.eval(p + Vec3::Y * h)?;
    let fy_m = field.eval(p - Vec3::Y * h)?;
    let fz_p = field.eval(p + Vec3::Z * h)?;
    let fz_m = field.eval(p - Vec3::Z * h)?;

    let dfz_dy = (fy_p.z - fy_m.z) * inv_2h;
    let dfy_dz = (fz_p.y - fz_m.y) * inv_2h;
    let dfx_dz = (fz_p.x - fz_m.x) * inv_2h;
    let dfz_dx = (fx_p.z - fx_m.z) * inv_2h;
    let dfy_dx = (fx_p.y - fx_m.y) * inv_2h;
    let dfx_dy = (fy_p.x - fy_m.x) * inv_2h;

    Ok(Vec3::new(dfz_dy - dfy_dz, dfx_dz - dfz_dx, dfy_dx - dfx_dy))
}

#[inline]
fn safe_unit_tangent<F: VectorField3D>(field: &F, q: Vec3) -> Result<Option<Vec3>, VuxError> {
    const EPS_F: f64 = 1.0e-12;
    let f = field.eval(q)?;
    f.require_finite()?;
    let norm = f.length();
    if norm < EPS_F {
        Ok(None)
    } else {
        Ok(Some(f / norm))
    }
}

/// All-stage stagnation-guarded adaptive RK4 step producing a `C^1` Hermite Cubic Bézier span
/// (`VUX-SPEC-01` §7.2, Theorem 5.2).
///
/// Checks `||F(q)||_2 < 1e-12` at ALL FOUR RK4 stages (`k1, k2, k3, k4`); if any stage hits a
/// stagnation/singular well (such as a Plummer origin at stage 2), returns `Ok(None)` cleanly
/// with zero `NaN`s. Halves `h_try` up to 8 retries until `h * L_loc <= 2.5` and
/// `(h^2 / 8) * ||a_hat|| <= 0.5 * delta_d`.
pub fn rk4_step_guarded<F: VectorField3D>(
    field: &F,
    p: Vec3,
    h_try: f64,
    delta_d: f64,
) -> Result<Option<(CubicBezier3, f64)>, VuxError> {
    p.require_finite()?;
    require_finite(h_try)?;
    require_finite(delta_d)?;
    if h_try <= 0.0 || delta_d <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }

    let k1 = match safe_unit_tangent(field, p)? {
        Some(v) => v,
        None => return Ok(None),
    };

    let mut h = h_try;
    let mut attempt = 0u32;
    loop {
        let p2 = p + k1 * (0.5 * h);
        let k2 = match safe_unit_tangent(field, p2)? {
            Some(v) => v,
            None => return Ok(None),
        };
        let p3 = p + k2 * (0.5 * h);
        let k3 = match safe_unit_tangent(field, p3)? {
            Some(v) => v,
            None => return Ok(None),
        };
        let p4 = p + k3 * h;
        let k4 = match safe_unit_tangent(field, p4)? {
            Some(v) => v,
            None => return Ok(None),
        };

        let l1 = (k2 - k1).length() / (0.5 * h);
        let l2 = (k4 - k1).length() / h;
        let l_loc = if l1 >= l2 { l1 } else { l2 };
        let a_hat = l2;

        let stable = h * l_loc <= 2.5;
        let accurate = (0.125 * h * h) * a_hat <= 0.5 * delta_d;

        if (stable && accurate) || attempt >= 8 {
            let p_next = p + (k1 + k2 * 2.0 + k3 * 2.0 + k4) * (h / 6.0);
            let v_next = safe_unit_tangent(field, p_next)?.unwrap_or(k4);
            let q1 = p + k1 * (h / 3.0);
            let q2 = p_next - v_next * (h / 3.0);
            return Ok(Some((CubicBezier3::new(p, q1, q2, p_next), h)));
        }

        h *= 0.5;
        attempt += 1;
    }
}

/// Traces a multi-step stagnation-guarded RK4 streamline into a `Vec<CubicBezier3>` (`alloc`).
#[cfg(feature = "alloc")]
pub fn trace_streamline_rk4<F: VectorField3D>(
    field: &F,
    start: Vec3,
    h_init: f64,
    delta_d: f64,
    max_steps: usize,
) -> Result<Vec<CubicBezier3>, VuxError> {
    start.require_finite()?;
    let mut out = Vec::new();
    let mut cur = start;
    let mut step = 0;
    while step < max_steps {
        match rk4_step_guarded(field, cur, h_init, delta_d)? {
            Some((seg, _h_used)) => {
                cur = seg.p3;
                out.push(seg);
            }
            None => break,
        }
        step += 1;
    }
    Ok(out)
}
