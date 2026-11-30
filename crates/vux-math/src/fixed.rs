//! Pure-integer Q16.16 / Q2.30 / Q32.32 deterministic arithmetic kernel for Class 0 / Class 1A.
//!
//! Hard architectural invariants:
//! - Compiles unconditionally in `#![no_std]` with zero heap allocations.
//! - Contains zero floating-point types, constants, or operations.
//! - Portable unsigned-magnitude Round-to-Nearest-Even (RNE) with zero signed UB at
//!   `i32::MIN`, `i64::MIN`, `shift == 0`, `shift >= 64`, or zero denominators.
//! - Canonical pre-clipped local coordinate domain `D_Q = [-128, +128]`.

use crate::error::{VuxDiagnosticQ16, VuxError, VuxWarningCode};

/// Q16.16 fixed-point signed scalar (16 integer bits including sign, 16 fractional bits).
///
/// Canonical pre-clipped coordinate domain: `D_Q = [-128.0, +128.0]` (`[-8_388_608, +8_388_608]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Q16(pub i32);

/// Q2.30 fixed-point signed scalar on `[-2.0, +2.0)` for SO(3) matrices, BSP unit normals, and springs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Q30(pub i32);

/// Unshifted widened Q32.32 signed intermediate (`i64`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Q32(pub i64);

/// Maximum raw `i32` for canonical domain `D_Q = [-128, +128]` (`+128 << 16`).
pub const Q16_DOMAIN_MAX_RAW: i32 = 128 << 16;

/// Minimum raw `i32` for canonical domain `D_Q = [-128, +128]` (`-128 << 16`).
pub const Q16_DOMAIN_MIN_RAW: i32 = -(128 << 16);

/// Fixed finite-difference step `h = 2^-6` (`1 << 10` in Q16.16) for uniform-spacing Q16 derivatives.
pub const Q16_FD_STEP_RAW: i32 = 1 << 10;

/// Q16.16 representation of `0`.
pub const Q16_ZERO: Q16 = Q16(0);

/// Q16.16 representation of `1` (`1 << 16`).
pub const Q16_ONE: Q16 = Q16(1 << 16);

/// Q2.30 representation of `0`.
pub const Q30_ZERO: Q30 = Q30(0);

/// Q2.30 representation of `1` (`1 << 30`).
pub const Q30_ONE: Q30 = Q30(1 << 30);

/// Fixed-stack subdivision cap `D_max = 16` for Class 0/1A De Casteljau flattening.
pub const FLATTEN_MAX_DEPTH_Q16: u8 = 16;

impl Q16 {
    #[inline]
    pub const fn from_int(v: i32) -> Self {
        let wide = (v as i64) << 16;
        Self(sat_i32(wide))
    }

    #[inline]
    pub const fn raw(self) -> i32 {
        self.0
    }

    #[inline]
    pub const fn in_domain(self) -> bool {
        self.0 >= Q16_DOMAIN_MIN_RAW && self.0 <= Q16_DOMAIN_MAX_RAW
    }
}

/// 2D Q16.16 vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Vec2Q16 {
    pub x: Q16,
    pub y: Q16,
}

impl Vec2Q16 {
    #[inline]
    pub const fn new(x: Q16, y: Q16) -> Self {
        Self { x, y }
    }

    #[inline]
    pub const fn from_raw(x: i32, y: i32) -> Self {
        Self {
            x: Q16(x),
            y: Q16(y),
        }
    }

    #[inline]
    pub const fn in_domain(self) -> bool {
        self.x.in_domain() && self.y.in_domain()
    }
}

/// 3D Q16.16 vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Vec3Q16 {
    pub x: Q16,
    pub y: Q16,
    pub z: Q16,
}

impl Vec3Q16 {
    #[inline]
    pub const fn new(x: Q16, y: Q16, z: Q16) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn from_raw(x: i32, y: i32, z: i32) -> Self {
        Self {
            x: Q16(x),
            y: Q16(y),
            z: Q16(z),
        }
    }

    #[inline]
    pub const fn zero() -> Self {
        Self {
            x: Q16_ZERO,
            y: Q16_ZERO,
            z: Q16_ZERO,
        }
    }

    #[inline]
    pub const fn in_domain(self) -> bool {
        self.x.in_domain() && self.y.in_domain() && self.z.in_domain()
    }
}

/// 3x3 linear / rotation matrix stored in Q2.30 (`[-2, +2)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mat3Q30 {
    pub rows: [[Q30; 3]; 3],
}

impl Default for Mat3Q30 {
    #[inline]
    fn default() -> Self {
        Self::identity()
    }
}

impl Mat3Q30 {
    #[inline]
    pub const fn identity() -> Self {
        Self {
            rows: [
                [Q30_ONE, Q30_ZERO, Q30_ZERO],
                [Q30_ZERO, Q30_ONE, Q30_ZERO],
                [Q30_ZERO, Q30_ZERO, Q30_ONE],
            ],
        }
    }
}

/// 3D affine transform (`Mat3Q30` linear part + `Vec3Q16` translation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transform3DQ30 {
    pub linear: Mat3Q30,
    pub translation: Vec3Q16,
}

impl Default for Transform3DQ30 {
    #[inline]
    fn default() -> Self {
        Self::identity()
    }
}

impl Transform3DQ30 {
    #[inline]
    pub const fn identity() -> Self {
        Self {
            linear: Mat3Q30::identity(),
            translation: Vec3Q16::zero(),
        }
    }
}

/// Compact 3x4 affine alias matching Wave 0 contract.
pub type Mat3x4Q30 = Transform3DQ30;

/// Weighted ARMv6-M (Cortex-M0+) ALU cycle counter for Class 1A verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AluCycleCounter {
    /// 32-bit ALU operation (1 cycle on Cortex-M0+).
    pub alu_32: u64,
    /// Memory load/store operation (2 cycles).
    pub mem_op: u64,
    /// Branch operation (3 cycles).
    pub branch: u64,
    /// Software 64-bit multiply (`__aeabi_lmul`, 45 cycles).
    pub mul_64: u64,
    /// Software 64-bit divide (`__aeabi_uldivmod`, 200 cycles).
    pub div_64: u64,
    /// Software 64-bit integer square root (250 cycles).
    pub isqrt_64: u64,
    /// Must remain `0` inside Class 1A `mono_1bit` DDA / scanline inner loops.
    pub inner_loop_64bit_ops: u64,
}

impl AluCycleCounter {
    #[inline]
    pub const fn new() -> Self {
        Self {
            alu_32: 0,
            mem_op: 0,
            branch: 0,
            mul_64: 0,
            div_64: 0,
            isqrt_64: 0,
            inner_loop_64bit_ops: 0,
        }
    }

    #[inline]
    pub const fn weighted_armv6m_cycles(&self) -> u64 {
        self.alu_32
            + 2 * self.mem_op
            + 3 * self.branch
            + 45 * self.mul_64
            + 200 * self.div_64
            + 250 * self.isqrt_64
    }

    #[inline]
    pub const fn total_raw_ops(&self) -> u64 {
        self.alu_32 + self.mem_op + self.branch + self.mul_64 + self.div_64 + self.isqrt_64
    }
}

/// Saturates an `i64` to the `i32` range.
#[inline]
pub const fn sat_i32(x: i64) -> i32 {
    if x > i32::MAX as i64 {
        i32::MAX
    } else if x < i32::MIN as i64 {
        i32::MIN
    } else {
        x as i32
    }
}

/// Portable unsigned-magnitude Round-to-Nearest-Even (RNE) arithmetic right shift.
///
/// Safe across every `i64` value including `i64::MIN`, `i64::MAX`, `shift == 0`, and `shift >= 64`.
#[inline]
pub const fn round_rne_shift_i64(x: i64, shift: u32) -> i64 {
    if shift == 0 {
        return x;
    }
    if shift >= 64 {
        return 0;
    }
    let neg = x < 0;
    let mag: u64 = if neg {
        0u64.wrapping_sub(x as u64)
    } else {
        x as u64
    };
    let mut q: u64 = mag >> shift;
    let mask: u64 = (1u64 << shift) - 1u64;
    let rem: u64 = mag & mask;
    let half: u64 = 1u64 << (shift - 1u32);
    if rem > half || (rem == half && (q & 1u64) != 0u64) {
        q += 1u64;
    }
    if neg {
        0i64.wrapping_sub(q as i64)
    } else {
        q as i64
    }
}

/// Alias matching `VUX-SPEC-03` §3.1.2.
#[inline]
pub const fn round_rne_shift(x: i64, shift: u32) -> i64 {
    round_rne_shift_i64(x, shift)
}

/// Saturating Q16.16 addition.
#[inline]
pub const fn q16_add(a: Q16, b: Q16) -> Q16 {
    Q16(sat_i32((a.0 as i64) + (b.0 as i64)))
}

/// Saturating Q16.16 subtraction.
#[inline]
pub const fn q16_sub(a: Q16, b: Q16) -> Q16 {
    Q16(sat_i32((a.0 as i64) - (b.0 as i64)))
}

/// Saturating Q16.16 negation (maps `Q16(i32::MIN)` to `Q16(i32::MAX)` without overflow).
#[inline]
pub const fn q16_neg(a: Q16) -> Q16 {
    Q16(sat_i32(-(a.0 as i64)))
}

/// Saturating Q16.16 absolute value (maps `Q16(i32::MIN)` to `Q16(i32::MAX)` without overflow).
#[inline]
pub const fn q16_abs(a: Q16) -> Q16 {
    if a.0 < 0 { q16_neg(a) } else { a }
}

/// Q16.16 minimum.
#[inline]
pub const fn q16_min(a: Q16, b: Q16) -> Q16 {
    if a.0 <= b.0 { a } else { b }
}

/// Q16.16 maximum.
#[inline]
pub const fn q16_max(a: Q16, b: Q16) -> Q16 {
    if a.0 >= b.0 { a } else { b }
}

/// Q16.16 clamp to `[lo, hi]`.
#[inline]
pub const fn q16_clamp(x: Q16, lo: Q16, hi: Q16) -> Q16 {
    q16_min(q16_max(x, lo), hi)
}

/// Saturating Q16.16 multiply with portable RNE rounding (`<= 2^-17` error).
#[inline]
pub const fn q16_mul(a: Q16, b: Q16) -> Q16 {
    let prod = (a.0 as i64) * (b.0 as i64);
    Q16(sat_i32(round_rne_shift_i64(prod, 16)))
}

/// UB-free Q16.16 division with portable RNE rounding.
///
/// Division by zero saturates deterministically (`a >= 0 => Q16(i32::MAX)`, `a < 0 => Q16(i32::MIN)`).
#[inline]
pub const fn round_div_q16(a: Q16, b: Q16) -> Q16 {
    if b.0 == 0 {
        return if a.0 >= 0 {
            Q16(i32::MAX)
        } else {
            Q16(i32::MIN)
        };
    }
    let neg = (a.0 < 0) ^ (b.0 < 0);
    let ua: u64 = a.0.unsigned_abs() as u64;
    let den: u64 = b.0.unsigned_abs() as u64;
    let num: u64 = ua << 16;
    let mut q: u64 = num / den;
    let rem: u64 = num % den;
    let two_rem: u64 = rem << 1;
    if two_rem > den || (two_rem == den && (q & 1u64) != 0u64) {
        q += 1u64;
    }
    if neg {
        if q >= (1u64 << 31) {
            Q16(i32::MIN)
        } else {
            Q16(-(q as i32))
        }
    } else if q >= (i32::MAX as u64) {
        Q16(i32::MAX)
    } else {
        Q16(q as i32)
    }
}

/// Alias matching `VUX-SPEC-03` §3.1.2.
#[inline]
pub const fn q16_div(a: Q16, b: Q16) -> Q16 {
    round_div_q16(a, b)
}

/// Validates that a `Vec3Q16` lies within canonical `D_Q = [-128, +128]`.
#[inline]
pub const fn check_domain_vec3_q16(v: Vec3Q16) -> Result<Vec3Q16, VuxError> {
    if v.in_domain() {
        Ok(v)
    } else {
        Err(VuxError::OutOfDomainQ16)
    }
}

/// Unshifted widened `i64` Q32.32 dot product.
///
/// Exact across `D_Q = [-128, +128]` (max magnitude `3 * 2^46 << 2^63 - 1`); uses
/// `saturating_add` so out-of-domain extreme `i32::MIN` inputs never panic or wrap.
#[inline]
pub const fn dot64_q32(u: Vec3Q16, v: Vec3Q16) -> Q32 {
    let px = (u.x.0 as i64) * (v.x.0 as i64);
    let py = (u.y.0 as i64) * (v.y.0 as i64);
    let pz = (u.z.0 as i64) * (v.z.0 as i64);
    Q32(px.saturating_add(py).saturating_add(pz))
}

/// Domain-checked (`D_Q = [-128, +128]`) widened `i64` Q32.32 dot product.
#[inline]
pub const fn dot64_q32_checked(u: Vec3Q16, v: Vec3Q16) -> Result<Q32, VuxError> {
    if !u.in_domain() || !v.in_domain() {
        return Err(VuxError::OutOfDomainQ16);
    }
    Ok(dot64_q32(u, v))
}

/// Unshifted widened `i64` Q32.32 cross product.
///
/// Exact across `D_Q = [-128, +128]` and overflow-safe even at `i32::MIN`.
#[inline]
pub const fn cross64_q32(u: Vec3Q16, v: Vec3Q16) -> [Q32; 3] {
    let cx = ((u.y.0 as i64) * (v.z.0 as i64)).saturating_sub((u.z.0 as i64) * (v.y.0 as i64));
    let cy = ((u.z.0 as i64) * (v.x.0 as i64)).saturating_sub((u.x.0 as i64) * (v.z.0 as i64));
    let cz = ((u.x.0 as i64) * (v.y.0 as i64)).saturating_sub((u.y.0 as i64) * (v.x.0 as i64));
    [Q32(cx), Q32(cy), Q32(cz)]
}

/// Exact integer floor square root `floor(sqrt(n))` for all `n: u64`.
#[inline]
pub const fn isqrt_u64(n: u64) -> u32 {
    if n == 0 {
        return 0;
    }
    let mut x = n;
    let mut res: u64 = 0;
    let shift = (63 - n.leading_zeros()) & !1;
    let mut bit: u64 = 1u64 << shift;
    while bit != 0 {
        if x >= res + bit {
            x -= res + bit;
            res = (res >> 1) + bit;
        } else {
            res >>= 1;
        }
        bit >>= 2;
    }
    res as u32
}

/// Exact Euclidean norm in Q16.16 using unsigned `u64` square accumulation and
/// exact `isqrt` rounding `q + (S - q^2 > q)`.
///
/// Zero overflow even at `(i32::MIN, i32::MIN, i32::MIN)` since `3 * 2^62 < u64::MAX`,
/// and strictly `< 2^-17` error down to 1 ULP across `D_Q`.
#[inline]
pub const fn norm_q16(p: Vec3Q16) -> Q16 {
    let ax = p.x.0.unsigned_abs() as u64;
    let ay = p.y.0.unsigned_abs() as u64;
    let az = p.z.0.unsigned_abs() as u64;
    let sum: u64 = ax * ax + ay * ay + az * az;
    let q: u64 = isqrt_u64(sum) as u64;
    let rem: u64 = sum - q * q;
    let rounded: u64 = if rem > q { q + 1 } else { q };
    if rounded >= i32::MAX as u64 {
        Q16(i32::MAX)
    } else {
        Q16(rounded as i32)
    }
}

/// Overflow-free 30-step `u64` binary restoring division computing clamped `h = clamp(num / den, 0, 1)`
/// in Q2.30 (zero `u128` arithmetic).
///
/// Guards: `den <= 0 => Q30(0)`, `num <= 0 => Q30(0)`, `num >= den => Q30(1 << 30)`.
#[inline]
pub const fn capsule_h_q30(num: Q32, den: Q32) -> Q30 {
    if den.0 <= 0 || num.0 <= 0 {
        return Q30_ZERO;
    }
    if num.0 >= den.0 {
        return Q30_ONE;
    }
    let mut rem: u64 = num.0 as u64;
    let d: u64 = den.0 as u64;
    let mut q: u64 = 0;
    let mut step: u32 = 0;
    while step < 30 {
        // Invariant: rem < d <= 2^63 - 1, so rem << 1 <= 2^64 - 4 (zero u64 overflow).
        rem <<= 1;
        q <<= 1;
        if rem >= d {
            rem -= d;
            q |= 1;
        }
        step += 1;
    }
    // Bit-31 portable RNE rounding.
    let two_rem = rem << 1;
    if two_rem > d || (two_rem == d && (q & 1) != 0) {
        q += 1;
    }
    Q30(q as i32)
}

/// Applies a Q2.30 linear/rotation matrix and Q16.16 translation to a Q16.16 vector.
#[inline]
pub const fn mat3_q30_vec(m: &Mat3Q30, t: Vec3Q16, p: Vec3Q16) -> Vec3Q16 {
    let x = mat3_q30_row(m.rows[0], t.x, p);
    let y = mat3_q30_row(m.rows[1], t.y, p);
    let z = mat3_q30_row(m.rows[2], t.z, p);
    Vec3Q16 { x, y, z }
}

#[inline]
const fn mat3_q30_row(row: [Q30; 3], trans: Q16, p: Vec3Q16) -> Q16 {
    let t0 = (row[0].0 as i64) * (p.x.0 as i64);
    let t1 = (row[1].0 as i64) * (p.y.0 as i64);
    let t2 = (row[2].0 as i64) * (p.z.0 as i64);
    let tt = (trans.0 as i64).saturating_mul(1i64 << 30);
    let acc = t0.saturating_add(t1).saturating_add(t2).saturating_add(tt);
    Q16(sat_i32(round_rne_shift_i64(acc, 30)))
}

/// Un-truncated `i64` Q46 BSP half-space predicate `n . p - d`.
///
/// Exact across `D_Q = [-128, +128]`; uses saturating arithmetic so extreme `i32::MIN`
/// coordinates never panic or wrap around.
#[inline]
pub const fn bsp_eval_q46(normal: [Q30; 3], dist: Q16, p: Vec3Q16) -> i64 {
    let t0 = (normal[0].0 as i64) * (p.x.0 as i64);
    let t1 = (normal[1].0 as i64) * (p.y.0 as i64);
    let t2 = (normal[2].0 as i64) * (p.z.0 as i64);
    let d_q46 = (dist.0 as i64).saturating_mul(1i64 << 30);
    t0.saturating_add(t1)
        .saturating_add(t2)
        .saturating_sub(d_q46)
}

/// Exact Q16.16 sphere SDF `||p||_2 - r`.
#[inline]
pub const fn q16_sdf_sphere(p: Vec3Q16, r: Q16) -> Q16 {
    q16_sub(norm_q16(p), r)
}

/// Alias matching `VUX-SPEC-03` §3.1.2.
#[inline]
pub const fn sdf_sphere_q16(p: Vec3Q16, r: Q16) -> Q16 {
    q16_sdf_sphere(p, r)
}

/// Exact Q16.16 rounded box SDF (reduces to sharp box when `radius == Q16(0)`).
#[inline]
pub const fn q16_sdf_box(p: Vec3Q16, half_extents: Vec3Q16, radius: Q16) -> Q16 {
    let min_b = q16_min(half_extents.x, q16_min(half_extents.y, half_extents.z));
    let r = q16_clamp(radius, Q16_ZERO, q16_max(min_b, Q16_ZERO));
    let qx = q16_sub(q16_abs(p.x), q16_sub(half_extents.x, r));
    let qy = q16_sub(q16_abs(p.y), q16_sub(half_extents.y, r));
    let qz = q16_sub(q16_abs(p.z), q16_sub(half_extents.z, r));

    let out_v = Vec3Q16::new(
        q16_max(qx, Q16_ZERO),
        q16_max(qy, Q16_ZERO),
        q16_max(qz, Q16_ZERO),
    );
    let outside = norm_q16(out_v);
    let inside = q16_min(q16_max(qx, q16_max(qy, qz)), Q16_ZERO);
    q16_sub(q16_add(outside, inside), r)
}

/// Alias matching `VUX-SPEC-03` §3.1.2.
#[inline]
pub const fn sdf_rounded_box_q16(p: Vec3Q16, half_extents: Vec3Q16, radius: Q16) -> Q16 {
    q16_sdf_box(p, half_extents, radius)
}

/// Exact Q16.16 capsule SDF using unshifted `dot64_q32` and 30-step `u64` restoring division.
#[inline]
pub const fn q16_sdf_capsule(p: Vec3Q16, a: Vec3Q16, b: Vec3Q16, r: Q16) -> Q16 {
    let pa = Vec3Q16::new(q16_sub(p.x, a.x), q16_sub(p.y, a.y), q16_sub(p.z, a.z));
    let ba = Vec3Q16::new(q16_sub(b.x, a.x), q16_sub(b.y, a.y), q16_sub(b.z, a.z));
    let num = dot64_q32(pa, ba);
    let den = dot64_q32(ba, ba);
    let h_q30 = capsule_h_q30(num, den);

    let dx = q16_sub(
        pa.x,
        Q16(sat_i32(round_rne_shift_i64(
            (h_q30.0 as i64) * (ba.x.0 as i64),
            30,
        ))),
    );
    let dy = q16_sub(
        pa.y,
        Q16(sat_i32(round_rne_shift_i64(
            (h_q30.0 as i64) * (ba.y.0 as i64),
            30,
        ))),
    );
    let dz = q16_sub(
        pa.z,
        Q16(sat_i32(round_rne_shift_i64(
            (h_q30.0 as i64) * (ba.z.0 as i64),
            30,
        ))),
    );
    q16_sub(norm_q16(Vec3Q16::new(dx, dy, dz)), r)
}

/// Alias matching `VUX-SPEC-03` §3.1.2.
#[inline]
pub const fn sdf_capsule_q16(p: Vec3Q16, a: Vec3Q16, b: Vec3Q16, r: Q16) -> Q16 {
    q16_sdf_capsule(p, a, b, r)
}

/// Exact Q16.16 ring/horn torus SDF (`0 < minor_r <= major_r`, axis along Z).
#[inline]
pub const fn q16_sdf_torus(p: Vec3Q16, major_r: Q16, minor_r: Q16) -> Q16 {
    let radial = norm_q16(Vec3Q16::new(p.x, p.y, Q16_ZERO));
    let q = Vec3Q16::new(q16_sub(radial, major_r), p.z, Q16_ZERO);
    q16_sub(norm_q16(q), minor_r)
}

/// Alias matching `VUX-SPEC-03` §3.1.2.
#[inline]
pub const fn sdf_torus_q16(p: Vec3Q16, major_r: Q16, minor_r: Q16) -> Q16 {
    q16_sdf_torus(p, major_r, minor_r)
}

/// Guarded Q16.16 quadratic smooth-minimum (`C^1`, 1-Lipschitz).
///
/// Computes `|a - b|` in widened 64-bit integer arithmetic so extreme pairs such as
/// `(Q16(+16384 << 16), Q16(-16384 << 16))` never wrap around `i32::MIN`.
#[inline]
pub const fn smin_quad_q16(a: Q16, b: Q16, k: Q16) -> Q16 {
    let m = q16_min(a, b);
    if k.0 <= 0 {
        return m;
    }
    let diff_u64: u64 = ((a.0 as i64) - (b.0 as i64)).unsigned_abs();
    let k_u64: u64 = k.0 as u64;
    if diff_u64 >= k_u64 {
        return m;
    }
    let t: u64 = k_u64 - diff_u64;
    let num: u64 = t * t;
    let den: u64 = 4u64 * k_u64;
    let mut q: u64 = num / den;
    let rem: u64 = num % den;
    let two_rem: u64 = rem << 1;
    if two_rem > den || (two_rem == den && (q & 1u64) != 0u64) {
        q += 1u64;
    }
    q16_sub(m, Q16(sat_i32(q as i64)))
}

/// Internal Q32.32 2D point for lossless fixed-stack De Casteljau midpoint subdivision.
#[derive(Debug, Clone, Copy, Default)]
struct Vec2Q32 {
    x: i64,
    y: i64,
}

impl Vec2Q32 {
    #[inline]
    const fn from_q16(v: Vec2Q16) -> Self {
        Self {
            x: (v.x.0 as i64) << 16,
            y: (v.y.0 as i64) << 16,
        }
    }

    #[inline]
    const fn to_q16(self) -> Vec2Q16 {
        Vec2Q16 {
            x: Q16(sat_i32(round_rne_shift_i64(self.x, 16))),
            y: Q16(sat_i32(round_rne_shift_i64(self.y, 16))),
        }
    }

    #[inline]
    const fn mid(self, other: Self) -> Self {
        // Exact overflow-free Round-to-Nearest-Even (RNE) half-sum (a + b) / 2.
        // `fl = floor((a + b) / 2)`; when `a + b` is odd (`(a ^ b) & 1 == 1`),
        // adding `fl & 1` rounds the half-way tie `fl + 0.5` to the unique even neighbor.
        let fl_x = (self.x >> 1) + (other.x >> 1) + ((self.x & other.x) & 1);
        let mx = fl_x + ((self.x ^ other.x) & fl_x & 1);
        let fl_y = (self.y >> 1) + (other.y >> 1) + ((self.y & other.y) & 1);
        let my = fl_y + ((self.y ^ other.y) & fl_y & 1);
        Self { x: mx, y: my }
    }
}

/// Fixed-stack (`D_max = 16`, zero heap, zero floats) De Casteljau quadratic Bézier flattener.
///
/// Emits contiguous line segments `(a, b)` in strictly increasing parameter order.
/// When `use_l1_fastpath` is true, stops via multiply-free Manhattan bound `||d||_1 <= 4 * tol`
/// (zero 64-bit multiplies on ARMv6-M). If depth reaches `16` before convergence, emits
/// `Some(VuxDiagnosticQ16 { code: DepthCapExceeded, .. })` carrying the residual error bound.
pub fn flatten_quad_q16<F: FnMut(Vec2Q16, Vec2Q16)>(
    p: [Vec2Q16; 3],
    tol: Q16,
    use_l1_fastpath: bool,
    mut counter: Option<&mut AluCycleCounter>,
    mut emit: F,
) -> (usize, Option<VuxDiagnosticQ16>) {
    let tol_raw: i64 = if tol.0 <= 0 { 1 } else { tol.0 as i64 };
    let tol_4_q32: u64 = (tol_raw as u64) << 18; // 4 * tol in Q32.32
    // Use u128 in L2 mode so neither `16 * tol_raw^2` (< 2^66) nor `dx16^2 + dy16^2` (< 2^67)
    // can ever saturate to u64::MAX and trigger false-flatness for large tol >= 16384.
    let tol_16_sq_q32: u128 = 16u128 * (tol_raw as u128) * (tol_raw as u128);

    let mut stack: [([Vec2Q32; 3], u8); 17] = [([Vec2Q32::default(); 3], 0); 17];
    stack[0] = (
        [
            Vec2Q32::from_q16(p[0]),
            Vec2Q32::from_q16(p[1]),
            Vec2Q32::from_q16(p[2]),
        ],
        0,
    );
    let mut sp: usize = 1;
    let mut emitted: usize = 0;
    let mut diag: Option<VuxDiagnosticQ16> = None;

    while sp > 0 {
        sp -= 1;
        let (c, depth) = stack[sp];
        // Second difference d = p0 - 2*p1 + p2 in Q32.32.
        let dx = c[0]
            .x
            .saturating_sub(c[1].x.saturating_mul(2))
            .saturating_add(c[2].x);
        let dy = c[0]
            .y
            .saturating_sub(c[1].y.saturating_mul(2))
            .saturating_add(c[2].y);

        let is_flat = if use_l1_fastpath {
            if let Some(cnt) = counter.as_deref_mut() {
                cnt.alu_32 += 8;
                cnt.branch += 1;
            }
            let l1 = dx.unsigned_abs().saturating_add(dy.unsigned_abs());
            l1 <= tol_4_q32
        } else {
            if let Some(cnt) = counter.as_deref_mut() {
                cnt.alu_32 += 8;
                cnt.mul_64 += 2;
                cnt.branch += 1;
            }
            let dx16 = round_rne_shift_i64(dx, 16).unsigned_abs() as u128;
            let dy16 = round_rne_shift_i64(dy, 16).unsigned_abs() as u128;
            let norm_sq = dx16 * dx16 + dy16 * dy16;
            norm_sq <= tol_16_sq_q32
        };

        if is_flat || depth >= FLATTEN_MAX_DEPTH_Q16 {
            if !is_flat {
                let dx16 = Q16(sat_i32(round_rne_shift_i64(dx, 18))); // ||d||/4 in Q16
                let dy16 = Q16(sat_i32(round_rne_shift_i64(dy, 18)));
                let res_err = norm_q16(Vec3Q16::new(dx16, dy16, Q16_ZERO));
                let prev_max = match diag {
                    Some(d0) => q16_max(d0.metric_a, res_err),
                    None => res_err,
                };
                diag = Some(VuxDiagnosticQ16 {
                    code: VuxWarningCode::DepthCapExceeded,
                    node_id: 0,
                    metric_a: prev_max,
                    metric_b: Q16((FLATTEN_MAX_DEPTH_Q16 as i32) << 16),
                });
            }
            emit(c[0].to_q16(), c[2].to_q16());
            emitted += 1;
        } else {
            let m01 = c[0].mid(c[1]);
            let m12 = c[1].mid(c[2]);
            let m012 = m01.mid(m12);
            // Push right first so left is popped first (monotonic parameter order).
            stack[sp] = ([m012, m12, c[2]], depth + 1);
            sp += 1;
            stack[sp] = ([c[0], m01, m012], depth + 1);
            sp += 1;
            if let Some(cnt) = counter.as_deref_mut() {
                cnt.alu_32 += 12;
                cnt.mem_op += 6;
            }
        }
    }

    (emitted, diag)
}

/// Fixed-stack (`D_max = 16`, zero heap, zero floats) De Casteljau cubic Bézier flattener.
///
/// Uses the parametric flatness vector `u = 3*p1 - 2*p0 - p3`, `v = 3*p2 - p0 - 2*p3`,
/// detecting collinear fold-backs and cusps. When `use_l1_fastpath` is true, executes zero
/// 64-bit multiplies (ARMv6-M fast path).
pub fn flatten_cubic_q16<F: FnMut(Vec2Q16, Vec2Q16)>(
    p: [Vec2Q16; 4],
    tol: Q16,
    use_l1_fastpath: bool,
    mut counter: Option<&mut AluCycleCounter>,
    mut emit: F,
) -> (usize, Option<VuxDiagnosticQ16>) {
    let tol_raw: i64 = if tol.0 <= 0 { 1 } else { tol.0 as i64 };
    let tol_4_q32: u64 = (tol_raw as u64) << 18; // 4 * tol in Q32.32
    // Use u128 in L2 mode so neither `16 * tol_raw^2` (< 2^66) nor `dx16^2 + dy16^2` (< 2^67)
    // can ever saturate to u64::MAX and trigger false-flatness for large tol >= 16384.
    let tol_16_sq_q32: u128 = 16u128 * (tol_raw as u128) * (tol_raw as u128);

    let mut stack: [([Vec2Q32; 4], u8); 17] = [([Vec2Q32::default(); 4], 0); 17];
    stack[0] = (
        [
            Vec2Q32::from_q16(p[0]),
            Vec2Q32::from_q16(p[1]),
            Vec2Q32::from_q16(p[2]),
            Vec2Q32::from_q16(p[3]),
        ],
        0,
    );
    let mut sp: usize = 1;
    let mut emitted: usize = 0;
    let mut diag: Option<VuxDiagnosticQ16> = None;

    while sp > 0 {
        sp -= 1;
        let (c, depth) = stack[sp];

        // u = 3*p1 - 2*p0 - p3; v = 3*p2 - p0 - 2*p3
        let ux = c[1]
            .x
            .saturating_mul(3)
            .saturating_sub(c[0].x.saturating_mul(2))
            .saturating_sub(c[3].x);
        let uy = c[1]
            .y
            .saturating_mul(3)
            .saturating_sub(c[0].y.saturating_mul(2))
            .saturating_sub(c[3].y);
        let vx = c[2]
            .x
            .saturating_mul(3)
            .saturating_sub(c[0].x)
            .saturating_sub(c[3].x.saturating_mul(2));
        let vy = c[2]
            .y
            .saturating_mul(3)
            .saturating_sub(c[0].y)
            .saturating_sub(c[3].y.saturating_mul(2));

        let is_flat = if use_l1_fastpath {
            if let Some(cnt) = counter.as_deref_mut() {
                cnt.alu_32 += 16;
                cnt.branch += 1;
            }
            let lu = ux.unsigned_abs().saturating_add(uy.unsigned_abs());
            let lv = vx.unsigned_abs().saturating_add(vy.unsigned_abs());
            lu <= tol_4_q32 && lv <= tol_4_q32
        } else {
            if let Some(cnt) = counter.as_deref_mut() {
                cnt.alu_32 += 16;
                cnt.mul_64 += 4;
                cnt.branch += 1;
            }
            let ux16 = round_rne_shift_i64(ux, 16).unsigned_abs() as u128;
            let uy16 = round_rne_shift_i64(uy, 16).unsigned_abs() as u128;
            let vx16 = round_rne_shift_i64(vx, 16).unsigned_abs() as u128;
            let vy16 = round_rne_shift_i64(vy, 16).unsigned_abs() as u128;
            let nu = ux16 * ux16 + uy16 * uy16;
            let nv = vx16 * vx16 + vy16 * vy16;
            nu <= tol_16_sq_q32 && nv <= tol_16_sq_q32
        };

        if is_flat || depth >= FLATTEN_MAX_DEPTH_Q16 {
            if !is_flat {
                let err_u = norm_q16(Vec3Q16::new(
                    Q16(sat_i32(round_rne_shift_i64(ux, 18))),
                    Q16(sat_i32(round_rne_shift_i64(uy, 18))),
                    Q16_ZERO,
                ));
                let err_v = norm_q16(Vec3Q16::new(
                    Q16(sat_i32(round_rne_shift_i64(vx, 18))),
                    Q16(sat_i32(round_rne_shift_i64(vy, 18))),
                    Q16_ZERO,
                ));
                let res_err = q16_max(err_u, err_v);
                let prev_max = match diag {
                    Some(d0) => q16_max(d0.metric_a, res_err),
                    None => res_err,
                };
                diag = Some(VuxDiagnosticQ16 {
                    code: VuxWarningCode::DepthCapExceeded,
                    node_id: 0,
                    metric_a: prev_max,
                    metric_b: Q16((FLATTEN_MAX_DEPTH_Q16 as i32) << 16),
                });
            }
            emit(c[0].to_q16(), c[3].to_q16());
            emitted += 1;
        } else {
            let m01 = c[0].mid(c[1]);
            let m12 = c[1].mid(c[2]);
            let m23 = c[2].mid(c[3]);
            let m012 = m01.mid(m12);
            let m123 = m12.mid(m23);
            let m0123 = m012.mid(m123);
            stack[sp] = ([m0123, m123, m23, c[3]], depth + 1);
            sp += 1;
            stack[sp] = ([c[0], m01, m012, m0123], depth + 1);
            sp += 1;
            if let Some(cnt) = counter.as_deref_mut() {
                cnt.alu_32 += 24;
                cnt.mem_op += 8;
            }
        }
    }

    (emitted, diag)
}

/// Pure-integer Class 0/1A Q2.30 spring-damper discrete state-transition stepper.
///
/// Advances `(u_n, y_n = v_n / omega_0)` using 4 `i64` multiplies + portable RNE shift `>> 30`.
/// Enforces deterministic snap to `(0, 0)` once `tick >= settle_ticks` when `settle_ticks < u32::MAX`;
/// setting `settle_ticks == u32::MAX` guards undamped cyclic oscillators so they never snap to zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpringStepperQ30 {
    pub phi: [[Q30; 2]; 2],
    pub settle_ticks: u32,
    pub tick: u32,
}

impl SpringStepperQ30 {
    /// Zero-float Class 1A constructor from a precomputed Q2.30 state-transition matrix.
    ///
    /// Pass `settle_ticks = u32::MAX` for bounded cyclic oscillators (never snaps to zero).
    #[inline]
    pub const fn new_precomputed(phi: [[Q30; 2]; 2], settle_ticks: u32) -> Self {
        Self {
            phi,
            settle_ticks,
            tick: 0,
        }
    }

    /// Advances `(u, y_scaled)` by one fixed tick `dt`.
    ///
    /// Snaps deterministically to `(Q16(0), Q16(0))` for all `tick >= settle_ticks`
    /// whenever `settle_ticks < u32::MAX`.
    #[inline]
    pub fn step(&mut self, u: Q16, y_scaled: Q16) -> (Q16, Q16) {
        self.tick = self.tick.saturating_add(1);
        if self.settle_ticks < u32::MAX && self.tick >= self.settle_ticks {
            return (Q16_ZERO, Q16_ZERO);
        }
        let next_u = ((self.phi[0][0].0 as i64) * (u.0 as i64))
            .saturating_add((self.phi[0][1].0 as i64) * (y_scaled.0 as i64));
        let next_y = ((self.phi[1][0].0 as i64) * (u.0 as i64))
            .saturating_add((self.phi[1][1].0 as i64) * (y_scaled.0 as i64));
        (
            Q16(sat_i32(round_rne_shift_i64(next_u, 30))),
            Q16(sat_i32(round_rne_shift_i64(next_y, 30))),
        )
    }

    /// Resets the internal tick counter to `0`.
    #[inline]
    pub fn reset(&mut self) {
        self.tick = 0;
    }
}

/// Exact central finite difference on Q16.16 using the canonical fixed step `h = 2^-6`
/// (`Q16_FD_STEP_RAW`, never scaled by `max(1, |x|)`).
#[inline]
pub fn q16_central_diff<F: FnMut(Q16) -> Q16>(x: Q16, mut f: F) -> Q16 {
    let h = Q16(Q16_FD_STEP_RAW);
    let fp = f(q16_add(x, h));
    let fm = f(q16_sub(x, h));
    // Divide by 2*h = 2^-5 => multiply raw difference by 32 (left shift by 5).
    let diff = (fp.0 as i64) - (fm.0 as i64);
    Q16(sat_i32(diff.saturating_mul(32)))
}

/// Canonical 4x4 Bayer ordered dithering rank matrix (`0..=15`).
const BAYER_4X4: [[u8; 4]; 4] = [
    [0, 8, 2, 10],
    [12, 4, 14, 6],
    [3, 11, 1, 9],
    [15, 7, 13, 5],
];

/// Exact multi-level 4x4 Bayer ordered ditherer (`bit_depth` in `{1, 2, 4}`).
///
/// Guarantees exact black (`0 -> 0`), exact white (`65535 -> 2^b - 1`), and exact
/// `2^b` quantization levels for all supported bit depths.
#[inline]
pub const fn bayer_dither_4x4(luma_u16: u16, x: u32, y: u32, bit_depth: u8) -> u8 {
    let b = if bit_depth == 0 {
        1
    } else if bit_depth > 4 {
        4
    } else {
        bit_depth
    };
    let l_max: u32 = (1u32 << b) - 1;
    if luma_u16 == 0 {
        return 0;
    }
    if luma_u16 == u16::MAX {
        return l_max as u8;
    }
    let u: u32 = (luma_u16 as u32) * l_max;
    let q: u32 = u / 65_535;
    let rem: u32 = u % 65_535;
    let rank: u32 = BAYER_4X4[(y & 3) as usize][(x & 3) as usize] as u32;
    let thresh: u32 = ((2 * rank + 1) * 65_535) / 32;
    let out = if rem > thresh { q + 1 } else { q };
    if out > l_max { l_max as u8 } else { out as u8 }
}

#[cfg(test)]
mod internal_fixed_tests {
    use super::*;

    #[test]
    fn regression_def_w0_12_vec2q32_mid_exact_rne_and_no_overflow() {
        // Verify exact RNE half-way ties for positive, negative, and zero crossings.
        let cases: [(i64, i64, i64); 12] = [
            (2, 3, 2),   // +2.5 -> +2 (even)
            (3, 4, 4),   // +3.5 -> +4 (even)
            (-2, -3, -2), // -2.5 -> -2 (even)
            (-3, -4, -4), // -3.5 -> -4 (even)
            (0, 1, 0),   // +0.5 -> 0 (even)
            (0, -1, 0),  // -0.5 -> 0 (even)
            (1, 2, 2),   // +1.5 -> +2 (even)
            (-1, -2, -2), // -1.5 -> -2 (even)
            (4, 6, 5),   // exact even sum
            (-4, -6, -5),
            (i64::MAX, i64::MAX, i64::MAX),
            (i64::MIN, i64::MIN, i64::MIN),
        ];
        for (a, b, expected) in cases {
            let m = Vec2Q32 { x: a, y: b }.mid(Vec2Q32 { x: b, y: a });
            assert_eq!(m.x, expected, "mid({a}, {b}) = {}, expected {expected}", m.x);
            assert_eq!(m.y, expected, "mid({b}, {a}) = {}, expected {expected}", m.y);
            if let Some(sum) = a.checked_add(b) {
                assert_eq!(m.x, round_rne_shift_i64(sum, 1));
            }
        }
        // Extreme odd sums near i64::MAX / i64::MIN (zero overflow!)
        let ext = Vec2Q32 {
            x: i64::MAX,
            y: i64::MIN,
        }
        .mid(Vec2Q32 {
            x: i64::MAX - 1,
            y: i64::MIN + 1,
        });
        assert_eq!((ext.x, ext.y), (i64::MAX - 1, i64::MIN));
    }
}
