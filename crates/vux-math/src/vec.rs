//! Host `f64` linear algebra primitives: `Vec2`, `Vec3`, `Vec4`, `Mat3`, `Mat4`/`Transform3D`,
//! `Aabb3`/`Aabb3D`, and `Plane3D`.
//!
//! Uses exclusively `crate::det_f64` transcendentals (zero OS CRT `libm` calls) and
//! provides finite-input validation returning `Err(VuxError::NonFiniteInput)`.

use core::ops::{Add, Div, Mul, Neg, Sub};

use crate::det_f64::{abs_f64, require_finite, sincos_f64, sqrt_f64, tan_f64};
use crate::error::VuxError;

/// 2D `f64` vector.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    #[inline]
    pub fn require_finite(self) -> Result<Self, VuxError> {
        if self.is_finite() {
            Ok(self)
        } else {
            Err(VuxError::NonFiniteInput)
        }
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f64 {
        self.x * rhs.x + self.y * rhs.y
    }

    #[inline]
    pub fn cross(self, rhs: Self) -> f64 {
        self.x * rhs.y - self.y * rhs.x
    }

    #[inline]
    pub fn length_sq(self) -> f64 {
        self.dot(self)
    }

    #[inline]
    pub fn length(self) -> f64 {
        crate::det_f64::hypot_f64(self.x, self.y)
    }

    #[inline]
    pub fn max_abs(self) -> f64 {
        if self.x.is_nan() || self.y.is_nan() {
            return f64::NAN;
        }
        let ax = abs_f64(self.x);
        let ay = abs_f64(self.y);
        if ax >= ay { ax } else { ay }
    }

    #[inline]
    pub fn abs(self) -> Self {
        Self::new(abs_f64(self.x), abs_f64(self.y))
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f64) -> Self {
        Self::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
        )
    }

    #[inline]
    pub fn normalized_or(self, fallback: Self) -> Self {
        let len = self.length();
        if len >= 1.0e-12 && len.is_finite() {
            Self::new(self.x / len, self.y / len)
        } else {
            fallback
        }
    }
}

impl Add for Vec2 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<f64> for Vec2 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f64) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Mul<Vec2> for f64 {
    type Output = Vec2;
    #[inline]
    fn mul(self, rhs: Vec2) -> Vec2 {
        Vec2::new(self * rhs.x, self * rhs.y)
    }
}

impl Div<f64> for Vec2 {
    type Output = Self;
    #[inline]
    fn div(self, rhs: f64) -> Self {
        Self::new(self.x / rhs, self.y / rhs)
    }
}

impl Neg for Vec2 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

/// 3D `f64` vector.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub const X: Self = Self {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    pub const Y: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };
    pub const Z: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    #[inline]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    #[inline]
    pub fn require_finite(self) -> Result<Self, VuxError> {
        if self.is_finite() {
            Ok(self)
        } else {
            Err(VuxError::NonFiniteInput)
        }
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f64 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    #[inline]
    pub fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
    }

    #[inline]
    pub fn length_sq(self) -> f64 {
        self.dot(self)
    }

    /// Overflow/underflow-safe Euclidean norm in `f64`.
    #[inline]
    pub fn length(self) -> f64 {
        if self.x.is_infinite() || self.y.is_infinite() || self.z.is_infinite() {
            return f64::INFINITY;
        }
        let m = self.max_abs();
        if m == 0.0 || !m.is_finite() {
            return m;
        }
        let sx = self.x / m;
        let sy = self.y / m;
        let sz = self.z / m;
        m * sqrt_f64(sx * sx + sy * sy + sz * sz)
    }

    #[inline]
    pub fn max_abs(self) -> f64 {
        if self.x.is_nan() || self.y.is_nan() || self.z.is_nan() {
            return f64::NAN;
        }
        let ax = abs_f64(self.x);
        let ay = abs_f64(self.y);
        let az = abs_f64(self.z);
        let m = if ax >= ay { ax } else { ay };
        if m >= az { m } else { az }
    }

    #[inline]
    pub fn abs(self) -> Self {
        Self::new(abs_f64(self.x), abs_f64(self.y), abs_f64(self.z))
    }

    #[inline]
    pub fn min(self, other: Self) -> Self {
        Self::new(
            if self.x <= other.x { self.x } else { other.x },
            if self.y <= other.y { self.y } else { other.y },
            if self.z <= other.z { self.z } else { other.z },
        )
    }

    #[inline]
    pub fn max(self, other: Self) -> Self {
        Self::new(
            if self.x >= other.x { self.x } else { other.x },
            if self.y >= other.y { self.y } else { other.y },
            if self.z >= other.z { self.z } else { other.z },
        )
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f64) -> Self {
        Self::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
            self.z + (other.z - self.z) * t,
        )
    }

    #[inline]
    pub fn normalized_or(self, fallback: Self) -> Self {
        let len = self.length();
        if len >= 1.0e-12 && len.is_finite() {
            Self::new(self.x / len, self.y / len, self.z / len)
        } else {
            fallback
        }
    }

    #[inline]
    pub fn try_normalize(self) -> Result<Self, VuxError> {
        self.require_finite()?;
        let len = self.length();
        if len < 1.0e-15 || !len.is_finite() {
            return Err(VuxError::SingularTransform);
        }
        Ok(Self::new(self.x / len, self.y / len, self.z / len))
    }

    #[inline]
    pub const fn xy(self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }
}

impl Add for Vec3 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f64) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl Mul<Vec3> for f64 {
    type Output = Vec3;
    #[inline]
    fn mul(self, rhs: Vec3) -> Vec3 {
        Vec3::new(self * rhs.x, self * rhs.y, self * rhs.z)
    }
}

impl Div<f64> for Vec3 {
    type Output = Self;
    #[inline]
    fn div(self, rhs: f64) -> Self {
        Self::new(self.x / rhs, self.y / rhs, self.z / rhs)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// 4D homogeneous `f64` vector.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec4 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Vec4 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 0.0,
    };

    #[inline]
    pub const fn new(x: f64, y: f64, z: f64, w: f64) -> Self {
        Self { x, y, z, w }
    }

    #[inline]
    pub const fn from_point(p: Vec3) -> Self {
        Self::new(p.x, p.y, p.z, 1.0)
    }

    #[inline]
    pub const fn from_vector(v: Vec3) -> Self {
        Self::new(v.x, v.y, v.z, 0.0)
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.w.is_finite()
    }

    #[inline]
    pub fn require_finite(self) -> Result<Self, VuxError> {
        if self.is_finite() {
            Ok(self)
        } else {
            Err(VuxError::NonFiniteInput)
        }
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f64 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z + self.w * rhs.w
    }

    #[inline]
    pub const fn xyz(self) -> Vec3 {
        Vec3::new(self.x, self.y, self.z)
    }
}

/// Row-major 3x3 `f64` matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat3 {
    pub m: [[f64; 3]; 3],
}

impl Default for Mat3 {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat3 {
    pub const IDENTITY: Self = Self {
        m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };

    #[inline]
    pub const fn from_rows(m: [[f64; 3]; 3]) -> Self {
        Self { m }
    }

    #[inline]
    pub fn is_finite(&self) -> bool {
        self.m
            .iter()
            .all(|row| row.iter().all(|v| v.is_finite()))
    }

    #[inline]
    pub fn require_finite(&self) -> Result<&Self, VuxError> {
        if self.is_finite() {
            Ok(self)
        } else {
            Err(VuxError::NonFiniteInput)
        }
    }

    #[inline]
    pub fn mul_vec(&self, v: Vec3) -> Vec3 {
        Vec3::new(
            self.m[0][0] * v.x + self.m[0][1] * v.y + self.m[0][2] * v.z,
            self.m[1][0] * v.x + self.m[1][1] * v.y + self.m[1][2] * v.z,
            self.m[2][0] * v.x + self.m[2][1] * v.y + self.m[2][2] * v.z,
        )
    }

    #[inline]
    pub fn mul_mat(&self, rhs: &Self) -> Self {
        let mut out = [[0.0; 3]; 3];
        let mut r = 0;
        while r < 3 {
            let mut c = 0;
            while c < 3 {
                out[r][c] = self.m[r][0] * rhs.m[0][c]
                    + self.m[r][1] * rhs.m[1][c]
                    + self.m[r][2] * rhs.m[2][c];
                c += 1;
            }
            r += 1;
        }
        Self { m: out }
    }

    #[inline]
    pub fn transpose(&self) -> Self {
        Self {
            m: [
                [self.m[0][0], self.m[1][0], self.m[2][0]],
                [self.m[0][1], self.m[1][1], self.m[2][1]],
                [self.m[0][2], self.m[1][2], self.m[2][2]],
            ],
        }
    }

    #[inline]
    pub fn determinant(&self) -> f64 {
        let a = self.m;
        a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
            - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
    }

    /// Exact 3x3 matrix inverse, rejecting non-finite or singular matrices.
    ///
    /// Uses scale-invariant max-abs normalization before determinant/cofactor evaluation so
    /// well-conditioned scaled matrices (e.g. `1e-6 * I`) are inverted cleanly while truly
    /// singular or ill-conditioned matrices (`|det(M / ||M||_max)| <= 1e-15`) are rejected.
    pub fn try_inverse(&self) -> Result<Self, VuxError> {
        self.require_finite()?;
        let a = self.m;
        let mut scale = 0.0f64;
        let mut r = 0;
        while r < 3 {
            let mut c = 0;
            while c < 3 {
                let v = abs_f64(a[r][c]);
                if v > scale {
                    scale = v;
                }
                c += 1;
            }
            r += 1;
        }
        if scale == 0.0 || !scale.is_finite() {
            return Err(VuxError::SingularTransform);
        }
        let s = [
            [a[0][0] / scale, a[0][1] / scale, a[0][2] / scale],
            [a[1][0] / scale, a[1][1] / scale, a[1][2] / scale],
            [a[2][0] / scale, a[2][1] / scale, a[2][2] / scale],
        ];
        let det_s = s[0][0] * (s[1][1] * s[2][2] - s[1][2] * s[2][1])
            - s[0][1] * (s[1][0] * s[2][2] - s[1][2] * s[2][0])
            + s[0][2] * (s[1][0] * s[2][1] - s[1][1] * s[2][0]);
        if !det_s.is_finite() || abs_f64(det_s) <= 1.0e-15 {
            return Err(VuxError::SingularTransform);
        }
        let inv_det_s = 1.0 / det_s;
        let res = Self {
            m: [
                [
                    ((s[1][1] * s[2][2] - s[1][2] * s[2][1]) * inv_det_s) / scale,
                    ((s[0][2] * s[2][1] - s[0][1] * s[2][2]) * inv_det_s) / scale,
                    ((s[0][1] * s[1][2] - s[0][2] * s[1][1]) * inv_det_s) / scale,
                ],
                [
                    ((s[1][2] * s[2][0] - s[1][0] * s[2][2]) * inv_det_s) / scale,
                    ((s[0][0] * s[2][2] - s[0][2] * s[2][0]) * inv_det_s) / scale,
                    ((s[0][2] * s[1][0] - s[0][0] * s[1][2]) * inv_det_s) / scale,
                ],
                [
                    ((s[1][0] * s[2][1] - s[1][1] * s[2][0]) * inv_det_s) / scale,
                    ((s[0][1] * s[2][0] - s[0][0] * s[2][1]) * inv_det_s) / scale,
                    ((s[0][0] * s[1][1] - s[0][1] * s[1][0]) * inv_det_s) / scale,
                ],
            ],
        };
        if !res.is_finite() {
            return Err(VuxError::SingularTransform);
        }
        Ok(res)
    }

    /// Rotation around arbitrary unit axis (Rodrigues formula).
    pub fn from_axis_angle(axis: Vec3, angle_rad: f64) -> Result<Self, VuxError> {
        require_finite(angle_rad)?;
        let u = axis.try_normalize()?;
        let (s, c) = sincos_f64(angle_rad);
        let t = 1.0 - c;
        Ok(Self {
            m: [
                [
                    c + u.x * u.x * t,
                    u.x * u.y * t - u.z * s,
                    u.x * u.z * t + u.y * s,
                ],
                [
                    u.y * u.x * t + u.z * s,
                    c + u.y * u.y * t,
                    u.y * u.z * t - u.x * s,
                ],
                [
                    u.z * u.x * t - u.y * s,
                    u.z * u.y * t + u.x * s,
                    c + u.z * u.z * t,
                ],
            ],
        })
    }
}

/// Row-major 4x4 homogeneous `f64` matrix (`Transform3D` / `Mat4`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform3D {
    pub m: [[f64; 4]; 4],
}

/// Alias matching linear algebra naming (`Mat4 == Transform3D`).
pub type Mat4 = Transform3D;

impl Default for Transform3D {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform3D {
    pub const IDENTITY: Self = Self {
        m: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    #[inline]
    pub const fn from_rows(m: [[f64; 4]; 4]) -> Self {
        Self { m }
    }

    #[inline]
    pub fn is_finite(&self) -> bool {
        self.m
            .iter()
            .all(|row| row.iter().all(|v| v.is_finite()))
    }

    #[inline]
    pub fn require_finite(&self) -> Result<&Self, VuxError> {
        if self.is_finite() {
            Ok(self)
        } else {
            Err(VuxError::NonFiniteInput)
        }
    }

    #[inline]
    pub fn translation(t: Vec3) -> Result<Self, VuxError> {
        t.require_finite()?;
        Ok(Self {
            m: [
                [1.0, 0.0, 0.0, t.x],
                [0.0, 1.0, 0.0, t.y],
                [0.0, 0.0, 1.0, t.z],
                [0.0, 0.0, 0.0, 1.0],
            ],
        })
    }

    #[inline]
    pub fn scaling(s: Vec3) -> Result<Self, VuxError> {
        s.require_finite()?;
        Ok(Self {
            m: [
                [s.x, 0.0, 0.0, 0.0],
                [0.0, s.y, 0.0, 0.0],
                [0.0, 0.0, s.z, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        })
    }

    #[inline]
    pub fn from_mat3_translation(rot: &Mat3, t: Vec3) -> Result<Self, VuxError> {
        rot.require_finite()?;
        t.require_finite()?;
        Ok(Self {
            m: [
                [rot.m[0][0], rot.m[0][1], rot.m[0][2], t.x],
                [rot.m[1][0], rot.m[1][1], rot.m[1][2], t.y],
                [rot.m[2][0], rot.m[2][1], rot.m[2][2], t.z],
                [0.0, 0.0, 0.0, 1.0],
            ],
        })
    }

    #[inline]
    pub fn mul_vec4(&self, v: Vec4) -> Vec4 {
        Vec4::new(
            self.m[0][0] * v.x + self.m[0][1] * v.y + self.m[0][2] * v.z + self.m[0][3] * v.w,
            self.m[1][0] * v.x + self.m[1][1] * v.y + self.m[1][2] * v.z + self.m[1][3] * v.w,
            self.m[2][0] * v.x + self.m[2][1] * v.y + self.m[2][2] * v.z + self.m[2][3] * v.w,
            self.m[3][0] * v.x + self.m[3][1] * v.y + self.m[3][2] * v.z + self.m[3][3] * v.w,
        )
    }

    #[inline]
    pub fn transform_point(&self, p: Vec3) -> Vec3 {
        let v = self.mul_vec4(Vec4::from_point(p));
        if abs_f64(v.w - 1.0) > 1.0e-15 && abs_f64(v.w) > 1.0e-15 {
            Vec3::new(v.x / v.w, v.y / v.w, v.z / v.w)
        } else {
            v.xyz()
        }
    }

    #[inline]
    pub fn transform_vector(&self, v: Vec3) -> Vec3 {
        self.mul_vec4(Vec4::from_vector(v)).xyz()
    }

    #[inline]
    pub fn mul_mat(&self, rhs: &Self) -> Self {
        let mut out = [[0.0; 4]; 4];
        let mut r = 0;
        while r < 4 {
            let mut c = 0;
            while c < 4 {
                out[r][c] = self.m[r][0] * rhs.m[0][c]
                    + self.m[r][1] * rhs.m[1][c]
                    + self.m[r][2] * rhs.m[2][c]
                    + self.m[r][3] * rhs.m[3][c];
                c += 1;
            }
            r += 1;
        }
        Self { m: out }
    }

    /// Right-handed perspective projection (`+Y` up, camera looks along `-Z`, `z_near > 0`).
    pub fn perspective_rh(
        fov_y_rad: f64,
        aspect: f64,
        z_near: f64,
        z_far: f64,
    ) -> Result<Self, VuxError> {
        require_finite(fov_y_rad)?;
        require_finite(aspect)?;
        require_finite(z_near)?;
        require_finite(z_far)?;
        if fov_y_rad <= 0.0
            || fov_y_rad >= crate::det_f64::PI
            || aspect <= 0.0
            || z_near <= 0.0
            || z_far <= z_near
        {
            return Err(VuxError::InvalidDimension);
        }
        let f = 1.0 / tan_f64(0.5 * fov_y_rad);
        let inv_nf = 1.0 / (z_near - z_far);
        let res = Self {
            m: [
                [f / aspect, 0.0, 0.0, 0.0],
                [0.0, f, 0.0, 0.0],
                [
                    0.0,
                    0.0,
                    z_far * inv_nf + z_near * inv_nf,
                    2.0 * z_far * (z_near * inv_nf),
                ],
                [0.0, 0.0, -1.0, 0.0],
            ],
        };
        if !res.is_finite() {
            return Err(VuxError::DomainOverflow);
        }
        Ok(res)
    }

    /// Right-handed look-at view matrix (`+Y` up).
    pub fn look_at_rh(eye: Vec3, target: Vec3, up: Vec3) -> Result<Self, VuxError> {
        eye.require_finite()?;
        target.require_finite()?;
        up.require_finite()?;
        let f = (target - eye).try_normalize()?;
        let s = f.cross(up).try_normalize()?;
        let u = s.cross(f);
        let res = Self {
            m: [
                [s.x, s.y, s.z, -s.dot(eye)],
                [u.x, u.y, u.z, -u.dot(eye)],
                [-f.x, -f.y, -f.z, f.dot(eye)],
                [0.0, 0.0, 0.0, 1.0],
            ],
        };
        if !res.is_finite() {
            return Err(VuxError::DomainOverflow);
        }
        Ok(res)
    }

    /// General 4x4 Gauss-Jordan inverse with scale-invariant partial pivoting.
    pub fn try_inverse(&self) -> Result<Self, VuxError> {
        self.require_finite()?;
        let mut scale = 0.0f64;
        let mut r = 0;
        while r < 4 {
            let mut c = 0;
            while c < 4 {
                let v = abs_f64(self.m[r][c]);
                if v > scale {
                    scale = v;
                }
                c += 1;
            }
            r += 1;
        }
        if scale == 0.0 || !scale.is_finite() {
            return Err(VuxError::SingularTransform);
        }

        let mut a = self.m;
        let mut r0 = 0;
        while r0 < 4 {
            let mut c0 = 0;
            while c0 < 4 {
                a[r0][c0] /= scale;
                c0 += 1;
            }
            r0 += 1;
        }
        let mut inv = Self::IDENTITY.m;

        let mut col = 0;
        while col < 4 {
            let mut pivot_row = col;
            let mut max_val = abs_f64(a[col][col]);
            let mut rr = col + 1;
            while rr < 4 {
                let v = abs_f64(a[rr][col]);
                if v > max_val {
                    max_val = v;
                    pivot_row = rr;
                }
                rr += 1;
            }
            if max_val <= 1.0e-15 || !max_val.is_finite() {
                return Err(VuxError::SingularTransform);
            }
            if pivot_row != col {
                a.swap(col, pivot_row);
                inv.swap(col, pivot_row);
            }
            let pivot = a[col][col];
            let mut c = 0;
            while c < 4 {
                a[col][c] /= pivot;
                inv[col][c] /= pivot;
                if !a[col][c].is_finite() || !inv[col][c].is_finite() {
                    return Err(VuxError::SingularTransform);
                }
                c += 1;
            }
            let mut row = 0;
            while row < 4 {
                if row != col {
                    let factor = a[row][col];
                    if factor != 0.0 {
                        let mut k = 0;
                        while k < 4 {
                            a[row][k] -= factor * a[col][k];
                            inv[row][k] -= factor * inv[col][k];
                            if !a[row][k].is_finite() || !inv[row][k].is_finite() {
                                return Err(VuxError::SingularTransform);
                            }
                            k += 1;
                        }
                    }
                }
                row += 1;
            }
            col += 1;
        }
        let mut rr2 = 0;
        while rr2 < 4 {
            let mut cc2 = 0;
            while cc2 < 4 {
                inv[rr2][cc2] /= scale;
                cc2 += 1;
            }
            rr2 += 1;
        }
        let res = Self { m: inv };
        if !res.is_finite() {
            return Err(VuxError::SingularTransform);
        }
        Ok(res)
    }
}

/// 3D Axis-Aligned Bounding Box (`Aabb3` / `Aabb3D`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb3 {
    pub min: Vec3,
    pub max: Vec3,
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
pub type Aabb3D = Aabb3;

impl Aabb3 {
    #[inline]
    pub fn new(min: Vec3, max: Vec3) -> Result<Self, VuxError> {
        min.require_finite()?;
        max.require_finite()?;
        if min.x > max.x || min.y > max.y || min.z > max.z {
            return Err(VuxError::InvalidDimension);
        }
        Ok(Self { min, max })
    }

    #[inline]
    pub fn from_point(p: Vec3) -> Self {
        Self { min: p, max: p }
    }

    #[inline]
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    #[inline]
    pub fn expand_point(&self, p: Vec3) -> Self {
        Self {
            min: self.min.min(p),
            max: self.max.max(p),
        }
    }

    #[inline]
    pub fn center(&self) -> Vec3 {
        self.min * 0.5 + self.max * 0.5
    }

    #[inline]
    pub fn half_extents(&self) -> Vec3 {
        self.max * 0.5 - self.min * 0.5
    }

    #[inline]
    pub fn contains_point(&self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }

    #[inline]
    pub fn intersects(&self, other: &Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }
}

/// Canonical oriented plane in R^3: `H = { p : n . p - d = 0 }`, `||n||_2 = 1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane3D {
    pub normal: Vec3,
    pub dist: f64,
}

impl Plane3D {
    #[inline]
    pub fn new(normal: Vec3, dist: f64) -> Result<Self, VuxError> {
        let n = normal.try_normalize()?;
        require_finite(dist)?;
        Ok(Self { normal: n, dist })
    }

    #[inline]
    pub fn signed_distance(&self, p: Vec3) -> f64 {
        self.normal.dot(p) - self.dist
    }
}
