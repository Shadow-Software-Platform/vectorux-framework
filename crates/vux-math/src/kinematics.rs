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
    LN_2, TAU, abs_f64, ceil_f64, exp_f64, expm1_f64, hypot_f64, ln_f64, require_finite,
    round_ties_even_f64, scalbn_f64, sincos_f64, sqrt_f64,
};
use crate::error::VuxError;
use crate::fixed::{Q30, SpringStepperQ30};
use crate::vec::Vec3;

/// Decomposes finite `x` into `(m, e)` with `x = m * 2^e` (`m == 0.0` or `1.0 <= |m| < 2.0`),
/// preserving IEEE-754 binary64 subnormals without OS `libm`.
#[inline]
fn split_exp2_f64(x: f64) -> (f64, i32) {
    let bits = x.to_bits();
    let sign = bits & 0x8000_0000_0000_0000;
    let abs_bits = bits & 0x7FFF_FFFF_FFFF_FFFF;
    if abs_bits == 0 {
        return (0.0, 0);
    }
    let exp_bits = (abs_bits >> 52) as i32;
    if exp_bits == 0x7FF {
        return (x, 0);
    }
    if exp_bits == 0 {
        let norm = scalbn_f64(f64::from_bits(abs_bits), 54);
        let nbits = norm.to_bits();
        let nexp = ((nbits >> 52) & 0x7FF) as i32 - 1023 - 54;
        let mant = f64::from_bits(sign | (nbits & 0x000F_FFFF_FFFF_FFFF) | 0x3FF0_0000_0000_0000);
        (mant, nexp)
    } else {
        let exp = exp_bits - 1023;
        let mant =
            f64::from_bits(sign | (abs_bits & 0x000F_FFFF_FFFF_FFFF) | 0x3FF0_0000_0000_0000);
        (mant, exp)
    }
}

/// `#![no_std]` exponent-separated `f64` (`m * 2^e`) eliminating spurious intermediate
/// overflows/underflows and `0.0 * Inf = NaN` in extreme kinematics & vector-field evaluation.
#[derive(Clone, Copy)]
struct ScaledF64 {
    m: f64,
    e: i32,
}

impl ScaledF64 {
    const ZERO: Self = Self { m: 0.0, e: 0 };

    #[inline]
    fn from_f64(x: f64) -> Self {
        if x == 0.0 {
            Self::ZERO
        } else {
            let (m, e) = split_exp2_f64(x);
            Self { m, e }
        }
    }

    #[inline]
    fn normalize(m: f64, e: i32) -> Self {
        if m == 0.0 {
            Self::ZERO
        } else {
            let (nm, de) = split_exp2_f64(m);
            Self {
                m: nm,
                e: e.saturating_add(de),
            }
        }
    }

    #[inline]
    fn neg(self) -> Self {
        if self.m == 0.0 {
            Self::ZERO
        } else {
            Self {
                m: -self.m,
                e: self.e,
            }
        }
    }

    #[inline]
    fn mul(self, rhs: Self) -> Self {
        if self.m == 0.0 || rhs.m == 0.0 {
            Self::ZERO
        } else {
            Self::normalize(self.m * rhs.m, self.e.saturating_add(rhs.e))
        }
    }

    #[inline]
    fn div(self, rhs: Self) -> Self {
        if self.m == 0.0 {
            Self::ZERO
        } else {
            Self::normalize(self.m / rhs.m, self.e.saturating_sub(rhs.e))
        }
    }

    #[inline]
    fn add(self, rhs: Self) -> Self {
        if self.m == 0.0 {
            return rhs;
        }
        if rhs.m == 0.0 {
            return self;
        }
        let (hi, lo) = if self.e >= rhs.e {
            (self, rhs)
        } else {
            (rhs, self)
        };
        let diff = hi.e.saturating_sub(lo.e);
        if diff > 60 {
            return hi;
        }
        Self::normalize(hi.m + scalbn_f64(lo.m, -diff), hi.e)
    }

    #[inline]
    fn le_nonneg(a: Self, b: Self) -> bool {
        if a.m == 0.0 {
            return true;
        }
        if b.m == 0.0 {
            return false;
        }
        if a.e != b.e {
            a.e < b.e
        } else {
            a.m <= b.m
        }
    }

    #[inline]
    fn to_scaled_rel(self, e_ref: i32) -> f64 {
        if self.m == 0.0 {
            return 0.0;
        }
        let de = self.e.saturating_sub(e_ref);
        if de < -100 {
            0.0
        } else {
            scalbn_f64(self.m, de)
        }
    }

    #[inline]
    fn to_f64_checked(self) -> Result<f64, VuxError> {
        if self.m == 0.0 {
            return Ok(0.0);
        }
        if !self.m.is_finite() || self.e > 1023 {
            return Err(VuxError::DomainOverflow);
        }
        if self.e < -1080 {
            return Ok(0.0);
        }
        let v = scalbn_f64(self.m, self.e);
        if v.is_finite() {
            Ok(v)
        } else {
            Err(VuxError::DomainOverflow)
        }
    }
}

#[inline]
fn diff_scaled(a: Vec3, b: Vec3) -> (Vec3, i32) {
    let r = a - b;
    if r.is_finite() {
        (r, 0)
    } else {
        (a * 0.5 - b * 0.5, -1)
    }
}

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
    let (delta, two_zeta_delta, delta_sc) = if z > 1.0e8 {
        let iz = 1.0 / z;
        let denom = 1.0 + iz * iz;
        let d = iz / denom;
        let d_sc = ScaledF64::from_f64(1.0)
            .div(ScaledF64::from_f64(z).mul(ScaledF64::from_f64(denom)));
        (d, 2.0 / denom, d_sc)
    } else {
        let d = z / (1.0 + z * z);
        (d, 2.0 * z * d, ScaledF64::from_f64(d))
    };

    // P = [[1 + 2*z*d, d], [d, 1]], strictly positive definite for all z > 0.
    let p11 = 1.0 + two_zeta_delta;
    let half_diff = 0.5 * two_zeta_delta;
    let rad = hypot_f64(half_diff, delta);
    let lam_max = 0.5 * (p11 + 1.0) + rad;
    // det(P) = p11 - delta^2 > 1.0; avoids any subtractive cancellation in lam_min.
    let det_p = p11 - delta * delta;
    let lam_min = det_p / lam_max;
    let gamma_sc = delta_sc.div(ScaledF64::from_f64(lam_max));

    // Dimensionless state y = (u, v / omega0), exponent-separated for overflow/underflow immunity.
    let w0_sc = ScaledF64::from_f64(params.omega0);
    let y0 = [
        ScaledF64::from_f64(init.pos.x),
        ScaledF64::from_f64(init.pos.y),
        ScaledF64::from_f64(init.pos.z),
    ];
    let y1 = [
        ScaledF64::from_f64(init.vel.x).div(w0_sc),
        ScaledF64::from_f64(init.vel.y).div(w0_sc),
        ScaledF64::from_f64(init.vel.z).div(w0_sc),
    ];
    let mut e_max: Option<i32> = None;
    for s in y0.iter().chain(y1.iter()) {
        if s.m != 0.0 {
            e_max = Some(match e_max {
                Some(cur) if cur >= s.e => cur,
                _ => s.e,
            });
        }
    }
    let Some(e_max) = e_max else {
        return Ok(0.0);
    };
    let y0s = Vec3::new(
        y0[0].to_scaled_rel(e_max),
        y0[1].to_scaled_rel(e_max),
        y0[2].to_scaled_rel(e_max),
    );
    let y1s = Vec3::new(
        y1[0].to_scaled_rel(e_max),
        y1[1].to_scaled_rel(e_max),
        y1[2].to_scaled_rel(e_max),
    );
    let v_scaled = (p11 * y0s.length_sq() + 2.0 * delta * y0s.dot(y1s) + y1s.length_sq()).max(0.0);
    let e0_sc = ScaledF64::normalize(sqrt_f64(v_scaled / lam_min), e_max);

    let eps_pos_sc = ScaledF64::from_f64(params.eps_pos);
    let eps_vel_dim_sc = ScaledF64::from_f64(params.eps_vel).div(w0_sc);
    let eps_eff_sc = if ScaledF64::le_nonneg(eps_pos_sc, eps_vel_dim_sc) {
        eps_pos_sc
    } else {
        eps_vel_dim_sc
    };
    if ScaledF64::le_nonneg(e0_sc, eps_eff_sc) {
        return Ok(0.0);
    }
    let de = e0_sc.e.saturating_sub(eps_eff_sc.e);
    let ln_ratio = if de <= 100 {
        let ratio = scalbn_f64(e0_sc.m / eps_eff_sc.m, de);
        ln_f64(ratio)
    } else {
        (de as f64) * LN_2 + ln_f64(e0_sc.m / eps_eff_sc.m)
    };
    if !ln_ratio.is_finite() || ln_ratio <= 0.0 {
        return Ok(0.0);
    }
    let t_sc = ScaledF64::from_f64(ln_ratio).div(w0_sc.mul(gamma_sc));
    if t_sc.e > 1023 {
        Ok(f64::INFINITY)
    } else {
        let t_val = scalbn_f64(t_sc.m, t_sc.e);
        Ok(if t_val.is_finite() {
            t_val
        } else {
            f64::INFINITY
        })
    }
}

/// Exact 3-branch overflow-free dimensionless Spring-Damper ODE evaluator (`VUX-SPEC-01` §7.1).
///
/// Handles all damping regimes (`zeta < 1`, near/exact `zeta == 1`, `zeta > 1` via `expm1`)
/// with zero `omega0^2` overflow (exact even at `omega0 = 1e160, zeta = 1, t = 1e-160` and
/// `zeta = 1e9, v0 = 10, t = 1e-12`). Accepts `t = +Inf` cleanly when `zeta > 0`, snapping to rest.
/// Evaluates intermediate state-transition matrices in `ScaledF64` and returns
/// `Err(VuxError::DomainOverflow)` if and only if the true physical output exceeds `f64::MAX`.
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
    let w0_sc = ScaledF64::from_f64(w0);
    let t_sc = ScaledF64::from_f64(t);
    let tau_sc = w0_sc.mul(t_sc);
    let tau = w0 * t;

    if z == 0.0 && !tau.is_finite() {
        return Err(VuxError::NonFiniteInput);
    }
    // For underdamped/critical springs (0 < z <= 1), exp(-alpha_t) underflows to exact 0.0
    // beyond alpha_t > 750; snap immediately before forming tau * w0 to avoid (+Inf) * 0 = NaN.
    if z > 0.0 && z <= 1.0 && (!tau.is_finite() || z * tau > 750.0) {
        return Ok(SpringState::default());
    }

    let eval_2x2 = |a: ScaledF64, b: ScaledF64, c: ScaledF64, d: ScaledF64| -> Result<SpringState, VuxError> {
        let eval_axis = |u: f64, v: f64| -> Result<(f64, f64), VuxError> {
            let u_sc = ScaledF64::from_f64(u);
            let v_sc = ScaledF64::from_f64(v);
            let pos = a.mul(u_sc).add(b.mul(v_sc)).to_f64_checked()?;
            let vel = c.mul(u_sc).add(d.mul(v_sc)).to_f64_checked()?;
            Ok((pos, vel))
        };
        let (px, vx) = eval_axis(u0.x, v0.x)?;
        let (py, vy) = eval_axis(u0.y, v0.y)?;
        let (pz, vz) = eval_axis(u0.z, v0.z)?;
        Ok(SpringState::new(Vec3::new(px, py, pz), Vec3::new(vx, vy, vz)))
    };

    // Determine whether |sigma * t^2| <= 1e-3 without squaring huge (tau * s).
    let near_critical = if z == 1.0 {
        true
    } else if z > 1.0e8 {
        let iz = 1.0 / z;
        let s_over_z = sqrt_f64((1.0 - iz) * (1.0 + iz));
        let wht_sc = tau_sc
            .mul(ScaledF64::from_f64(z))
            .mul(ScaledF64::from_f64(s_over_z));
        let omega_h_t = if wht_sc.e > 10 {
            f64::INFINITY
        } else {
            scalbn_f64(wht_sc.m, wht_sc.e)
        };
        omega_h_t <= 0.031_622_776_601_683_8 // sqrt(1e-3)
    } else if !tau.is_finite() {
        false
    } else {
        let diff = abs_f64((1.0 - z) * (1.0 + z));
        let mag = tau * sqrt_f64(diff);
        mag.is_finite() && mag * mag <= 1.0e-3
    };

    if near_critical {
        let alpha_t_sc = ScaledF64::from_f64(z).mul(tau_sc);
        let alpha_t = if alpha_t_sc.e > 10 {
            f64::INFINITY
        } else {
            scalbn_f64(alpha_t_sc.m, alpha_t_sc.e)
        };
        // When near-critical (|omega_h * t| <= 0.032) and damped with alpha_t > 750,
        // the slowest mode exp(-(alpha_t - omega_h * t)) is already exact 0.0.
        if z > 0.0 && (!alpha_t.is_finite() || alpha_t > 750.0) {
            return Ok(SpringState::default());
        }
        // Branch 1: Near-critical & exact critical (|sigma t^2| <= 1e-3, dimensionless, zero w0^2).
        let sigma_t2 = if z == 1.0 {
            0.0
        } else if z > 1.0e8 {
            let iz = 1.0 / z;
            let s_over_z = sqrt_f64((1.0 - iz) * (1.0 + iz));
            let wht_sc = tau_sc
                .mul(ScaledF64::from_f64(z))
                .mul(ScaledF64::from_f64(s_over_z));
            let wht = scalbn_f64(wht_sc.m, wht_sc.e);
            -(wht * wht)
        } else {
            let m = tau * sqrt_f64(abs_f64((1.0 - z) * (1.0 + z)));
            if z < 1.0 { m * m } else { -(m * m) }
        };
        let st2_2 = sigma_t2 * sigma_t2;
        let st2_3 = st2_2 * sigma_t2;
        let c0 = 1.0 - sigma_t2 / 2.0 + st2_2 / 24.0 - st2_3 / 720.0;
        let s1_hat = 1.0 - sigma_t2 / 6.0 + st2_2 / 120.0 - st2_3 / 5_040.0;
        let decay = exp_f64(-alpha_t);

        let a = ScaledF64::from_f64((c0 + alpha_t * s1_hat) * decay);
        let b = t_sc.mul(ScaledF64::from_f64(s1_hat * decay));
        let c = w0_sc
            .neg()
            .mul(tau_sc)
            .mul(ScaledF64::from_f64(s1_hat * decay));
        let d = ScaledF64::from_f64((c0 - alpha_t * s1_hat) * decay);
        return eval_2x2(a, b, c, d);
    }

    if z < 1.0 {
        // Branch 2: Underdamped (0 <= zeta < 1, |sigma t^2| > 1e-3).
        let q_tilde = sqrt_f64((1.0 - z) * (1.0 + z));
        let wd_t = tau * q_tilde;
        let (sin_w, cos_w) = sincos_f64(wd_t);
        let r_s = sin_w / q_tilde;
        let decay = exp_f64(-(z * tau));

        let a = ScaledF64::from_f64((cos_w + z * r_s) * decay);
        let b = ScaledF64::from_f64(r_s * decay).div(w0_sc);
        let c = w0_sc.neg().mul(ScaledF64::from_f64(r_s * decay));
        let d = ScaledF64::from_f64((cos_w - z * r_s) * decay);
        return eval_2x2(a, b, c, d);
    }

    // Branch 3: Overdamped (all zeta > 1, |sigma t^2| > 1e-3, overflow-safe & cancellation-free expm1).
    let (s_sc, zp_sc) = if z > 1.0e8 {
        let iz = 1.0 / z;
        let s_over_z = sqrt_f64((1.0 - iz) * (1.0 + iz));
        let z_plus_over_z = 1.0 + s_over_z;
        let z_sc = ScaledF64::from_f64(z);
        (
            z_sc.mul(ScaledF64::from_f64(s_over_z)),
            z_sc.mul(ScaledF64::from_f64(z_plus_over_z)),
        )
    } else {
        let sv = sqrt_f64((z - 1.0) * (z + 1.0));
        (ScaledF64::from_f64(sv), ScaledF64::from_f64(z + sv))
    };

    let r1_t_mag_sc = tau_sc.div(zp_sc);
    if r1_t_mag_sc.e > 10 {
        return Ok(SpringState::default());
    }
    let r1_t = -scalbn_f64(r1_t_mag_sc.m, r1_t_mag_sc.e);
    if r1_t < -750.0 {
        return Ok(SpringState::default());
    }
    let omega_h_t_sc = tau_sc.mul(s_sc);
    let (em1, exp_neg2) = if omega_h_t_sc.e > 9 {
        (-1.0, 0.0)
    } else {
        let wht = scalbn_f64(omega_h_t_sc.m, omega_h_t_sc.e);
        if wht > 400.0 {
            (-1.0, 0.0)
        } else {
            (expm1_f64(-2.0 * wht), exp_f64(-2.0 * wht))
        }
    };
    let exp_r1_sc = ScaledF64::from_f64(exp_f64(r1_t));
    let two_s = s_sc.mul(ScaledF64::from_f64(2.0));
    let coeff_u = ScaledF64::from_f64(em1).div(two_s);

    let a = ScaledF64::from_f64(1.0)
        .add(coeff_u.div(zp_sc).neg())
        .mul(exp_r1_sc);
    let b = coeff_u.neg().div(w0_sc).mul(exp_r1_sc);
    let c = w0_sc.mul(coeff_u).mul(exp_r1_sc);
    let d = ScaledF64::from_f64(exp_neg2)
        .add(coeff_u.div(zp_sc))
        .mul(exp_r1_sc);
    eval_2x2(a, b, c, d)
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
    pub fn evaluate(&self, t: f64) -> Result<(f64, f64), VuxError> {
        require_finite(t)?;
        let phase = self.omega * t + self.phase0;
        if !phase.is_finite() {
            return Err(VuxError::DomainOverflow);
        }
        let (s, c) = sincos_f64(phase);
        let pos = self.center + self.amplitude * c;
        if !pos.is_finite() {
            return Err(VuxError::DomainOverflow);
        }
        let vel = ScaledF64::from_f64(-self.amplitude)
            .mul(ScaledF64::from_f64(self.omega))
            .mul(ScaledF64::from_f64(s))
            .to_f64_checked()?;
        Ok((pos, vel))
    }
}

// ============================================================================
// Continuous Regularized Vector Fields & Stagnation-Guarded Adaptive RK4
// ============================================================================

/// Continuous 3D vector field interface.
pub trait VectorField3D {
    fn evaluate(&self, p: Vec3) -> Result<Vec3, VuxError>;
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
    fn evaluate(&self, p: Vec3) -> Result<Vec3, VuxError> {
        p.require_finite()?;
        if self.strength == 0.0 {
            return Ok(Vec3::ZERO);
        }
        let (r_raw, shift) = diff_scaled(p, self.center);
        if r_raw.max_abs() == 0.0 {
            return Ok(Vec3::ZERO);
        }
        let to_true = |x: f64| -> ScaledF64 {
            let s = ScaledF64::from_f64(x);
            if s.m == 0.0 {
                s
            } else {
                ScaledF64 {
                    m: s.m,
                    e: s.e.saturating_sub(shift),
                }
            }
        };
        let rx = to_true(r_raw.x);
        let ry = to_true(r_raw.y);
        let rz = to_true(r_raw.z);
        let r0_sc = ScaledF64::from_f64(self.softening_r0);

        let mut e_max = r0_sc.e;
        for s in [rx, ry, rz] {
            if s.m != 0.0 && s.e > e_max {
                e_max = s.e;
            }
        }
        let rs = Vec3::new(
            rx.to_scaled_rel(e_max),
            ry.to_scaled_rel(e_max),
            rz.to_scaled_rel(e_max),
        );
        let r0s = r0_sc.to_scaled_rel(e_max);
        let s_scaled = rs.length_sq() + r0s * r0s;
        let denom_scaled = s_scaled * sqrt_f64(s_scaled);
        let base_coeff = ScaledF64::from_f64(-self.strength / denom_scaled);
        let coeff_sc = if base_coeff.m == 0.0 {
            ScaledF64::ZERO
        } else {
            ScaledF64 {
                m: base_coeff.m,
                e: base_coeff.e.saturating_sub(2i32.saturating_mul(e_max)),
            }
        };
        let ox = coeff_sc.mul(ScaledF64::from_f64(rs.x)).to_f64_checked()?;
        let oy = coeff_sc.mul(ScaledF64::from_f64(rs.y)).to_f64_checked()?;
        let oz = coeff_sc.mul(ScaledF64::from_f64(rs.z)).to_f64_checked()?;
        Ok(Vec3::new(ox, oy, oz))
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
    fn evaluate(&self, p: Vec3) -> Result<Vec3, VuxError> {
        p.require_finite()?;
        if self.circulation == 0.0 {
            return Ok(Vec3::ZERO);
        }
        let (r_raw, shift) = diff_scaled(p, self.center);
        let m_r = r_raw.max_abs();
        if m_r == 0.0 {
            return Ok(Vec3::ZERO);
        }
        let r_unit = r_raw / m_r;
        let r_par_u = self.axis * r_unit.dot(self.axis);
        let r_perp_u = r_unit - r_par_u;
        if r_perp_u.max_abs() == 0.0 {
            return Ok(Vec3::ZERO);
        }
        let m_r_sc = ScaledF64::normalize(m_r, -shift);
        let rpx = ScaledF64::from_f64(r_perp_u.x).mul(m_r_sc);
        let rpy = ScaledF64::from_f64(r_perp_u.y).mul(m_r_sc);
        let rpz = ScaledF64::from_f64(r_perp_u.z).mul(m_r_sc);
        let r0_sc = ScaledF64::from_f64(self.core_r0);

        let mut e_max = r0_sc.e;
        for s in [rpx, rpy, rpz] {
            if s.m != 0.0 && s.e > e_max {
                e_max = s.e;
            }
        }
        let rps = Vec3::new(
            rpx.to_scaled_rel(e_max),
            rpy.to_scaled_rel(e_max),
            rpz.to_scaled_rel(e_max),
        );
        let r0s = r0_sc.to_scaled_rel(e_max);
        let denom_scaled = rps.length_sq() + r0s * r0s;
        let tang_scaled = self.axis.cross(rps);
        let base_coeff = ScaledF64::from_f64(self.circulation / (TAU * denom_scaled));
        let coeff_sc = if base_coeff.m == 0.0 {
            ScaledF64::ZERO
        } else {
            ScaledF64 {
                m: base_coeff.m,
                e: base_coeff.e.saturating_sub(e_max),
            }
        };
        let ox = coeff_sc
            .mul(ScaledF64::from_f64(tang_scaled.x))
            .to_f64_checked()?;
        let oy = coeff_sc
            .mul(ScaledF64::from_f64(tang_scaled.y))
            .to_f64_checked()?;
        let oz = coeff_sc
            .mul(ScaledF64::from_f64(tang_scaled.z))
            .to_f64_checked()?;
        Ok(Vec3::new(ox, oy, oz))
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
    fn evaluate(&self, p: Vec3) -> Result<Vec3, VuxError> {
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
    let dx = (field.evaluate(p + Vec3::X * h)?.x - field.evaluate(p - Vec3::X * h)?.x) * inv_2h;
    let dy = (field.evaluate(p + Vec3::Y * h)?.y - field.evaluate(p - Vec3::Y * h)?.y) * inv_2h;
    let dz = (field.evaluate(p + Vec3::Z * h)?.z - field.evaluate(p - Vec3::Z * h)?.z) * inv_2h;
    let res = dx + dy + dz;
    if !res.is_finite() {
        return Err(VuxError::DomainOverflow);
    }
    Ok(res)
}

/// Central finite-difference curl `curl F(p)` in `f64`.
pub fn fd_curl_f64<F: VectorField3D>(field: &F, p: Vec3) -> Result<Vec3, VuxError> {
    p.require_finite()?;
    let h = optimal_fd_step_f64(p);
    let inv_2h = 0.5 / h;
    let fx_p = field.evaluate(p + Vec3::X * h)?;
    let fx_m = field.evaluate(p - Vec3::X * h)?;
    let fy_p = field.evaluate(p + Vec3::Y * h)?;
    let fy_m = field.evaluate(p - Vec3::Y * h)?;
    let fz_p = field.evaluate(p + Vec3::Z * h)?;
    let fz_m = field.evaluate(p - Vec3::Z * h)?;

    let dfz_dy = (fy_p.z - fy_m.z) * inv_2h;
    let dfy_dz = (fz_p.y - fz_m.y) * inv_2h;
    let dfx_dz = (fz_p.x - fz_m.x) * inv_2h;
    let dfz_dx = (fx_p.z - fx_m.z) * inv_2h;
    let dfy_dx = (fx_p.y - fx_m.y) * inv_2h;
    let dfx_dy = (fy_p.x - fy_m.x) * inv_2h;

    let res = Vec3::new(dfz_dy - dfy_dz, dfx_dz - dfz_dx, dfy_dx - dfx_dy);
    if !res.is_finite() {
        return Err(VuxError::DomainOverflow);
    }
    Ok(res)
}

#[inline]
fn safe_unit_tangent<F: VectorField3D>(field: &F, q: Vec3) -> Result<Option<Vec3>, VuxError> {
    const EPS_F: f64 = 1.0e-12;
    let f = field.evaluate(q)?;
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
    if h_try <= 0.0 || delta_d <= 0.0 || 0.5 * h_try == 0.0 {
        return Err(VuxError::InvalidDimension);
    }

    let k1 = match safe_unit_tangent(field, p)? {
        Some(v) => v,
        None => return Ok(None),
    };

    let mut h = h_try;
    let mut attempt = 0u32;
    loop {
        let half_h = 0.5 * h;
        if half_h == 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        let p2 = p + k1 * half_h;
        let k2 = match safe_unit_tangent(field, p2)? {
            Some(v) => v,
            None => return Ok(None),
        };
        let p3 = p + k2 * half_h;
        let k3 = match safe_unit_tangent(field, p3)? {
            Some(v) => v,
            None => return Ok(None),
        };
        let p4 = p + k3 * h;
        let k4 = match safe_unit_tangent(field, p4)? {
            Some(v) => v,
            None => return Ok(None),
        };

        let l1 = (k2 - k1).length() / half_h;
        let l2 = (k4 - k1).length() / h;
        let l_loc = if l1 >= l2 { l1 } else { l2 };
        let a_hat = l2;

        let stable = h * l_loc <= 2.5;
        let accurate = a_hat.is_finite() && (0.125 * h * h) * a_hat <= 0.5 * delta_d;
        let next_half_underflows = 0.5 * half_h == 0.0;

        if (stable && accurate) || attempt >= 8 || next_half_underflows {
            let p_next = p + (k1 + k2 * 2.0 + k3 * 2.0 + k4) * (h / 6.0);
            if !p_next.is_finite() {
                return Err(VuxError::DomainOverflow);
            }
            let v_next = safe_unit_tangent(field, p_next)?.unwrap_or(k4);
            let q1 = p + k1 * (h / 3.0);
            let q2 = p_next - v_next * (h / 3.0);
            if !q1.is_finite() || !q2.is_finite() {
                return Err(VuxError::DomainOverflow);
            }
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
