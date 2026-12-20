//! Disjoint Diagnostic Codes (`SEM-0001..SEM-0599`) and IEEE 754-2019 Numerical Conditioning Helpers.

use core::fmt;
use vux_math::VuxError;

/// Disjoint semantic diagnostic code namespace (`SEM-0001..SEM-0599`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum SemDiagCode {
    NonFiniteInput = 1,
    InvalidDimension = 2,
    InvalidGridConstraint = 101,
    EmptyGrid = 102,
    InvalidScaleBounds = 201,
    InvalidSeriesData = 202,
    InvalidCameraPose = 203,
    FormValidationFailed = 301,
    UnknownFormField = 302,
    InvalidWizardTransition = 303,
    DuplicateFieldId = 304,
    GraphEmpty = 401,
    CoordCollision = 402,
    Reach1Collapse = 403,
    Reach2Disconnected = 404,
    EdgeCycleDetected = 405,
    UnknownNode = 406,
    MotionProfileViolation = 501,
    ContrastViolation = 502,
    TargetSizeViolation = 503,
    GateCheckFailed = 599,
}

impl SemDiagCode {
    #[inline]
    pub const fn code(self) -> &'static str {
        match self {
            Self::NonFiniteInput => "SEM-0001",
            Self::InvalidDimension => "SEM-0002",
            Self::InvalidGridConstraint => "SEM-0101",
            Self::EmptyGrid => "SEM-0102",
            Self::InvalidScaleBounds => "SEM-0201",
            Self::InvalidSeriesData => "SEM-0202",
            Self::InvalidCameraPose => "SEM-0203",
            Self::FormValidationFailed => "SEM-0301",
            Self::UnknownFormField => "SEM-0302",
            Self::InvalidWizardTransition => "SEM-0303",
            Self::DuplicateFieldId => "SEM-0304",
            Self::GraphEmpty => "SEM-0401",
            Self::CoordCollision => "SEM-0402",
            Self::Reach1Collapse => "SEM-0403",
            Self::Reach2Disconnected => "SEM-0404",
            Self::EdgeCycleDetected => "SEM-0405",
            Self::UnknownNode => "SEM-0406",
            Self::MotionProfileViolation => "SEM-0501",
            Self::ContrastViolation => "SEM-0502",
            Self::TargetSizeViolation => "SEM-0503",
            Self::GateCheckFailed => "SEM-0599",
        }
    }
}

impl fmt::Display for SemDiagCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Structured error returned by all `vux-semantic` solvers and validators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemError {
    NonFiniteInput {
        code: SemDiagCode,
        detail: String,
    },
    InvalidDimension {
        code: SemDiagCode,
        detail: String,
    },
    InvalidConstraint {
        code: SemDiagCode,
        detail: String,
    },
    UnknownId {
        code: SemDiagCode,
        detail: String,
    },
    ReachabilityFailure {
        code: SemDiagCode,
        detail: String,
    },
    GateRejected {
        code: SemDiagCode,
        detail: String,
    },
}

impl SemError {
    #[inline]
    pub const fn diag_code(&self) -> SemDiagCode {
        match self {
            Self::NonFiniteInput { code, .. }
            | Self::InvalidDimension { code, .. }
            | Self::InvalidConstraint { code, .. }
            | Self::UnknownId { code, .. }
            | Self::ReachabilityFailure { code, .. }
            | Self::GateRejected { code, .. } => *code,
        }
    }

    #[inline]
    pub fn detail(&self) -> &str {
        match self {
            Self::NonFiniteInput { detail, .. }
            | Self::InvalidDimension { detail, .. }
            | Self::InvalidConstraint { detail, .. }
            | Self::UnknownId { detail, .. }
            | Self::ReachabilityFailure { detail, .. }
            | Self::GateRejected { detail, .. } => detail.as_str(),
        }
    }
}

impl fmt::Display for SemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.diag_code(), self.detail())
    }
}

impl std::error::Error for SemError {}

impl From<VuxError> for SemError {
    fn from(err: VuxError) -> Self {
        match err {
            VuxError::NonFiniteInput => Self::NonFiniteInput {
                code: SemDiagCode::NonFiniteInput,
                detail: String::from("Non-finite f64 input rejected by Tier-0 kernel"),
            },
            VuxError::InvalidDimension => Self::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: String::from("Invalid dimension rejected by Tier-0 kernel"),
            },
            other => Self::InvalidConstraint {
                code: SemDiagCode::GateCheckFailed,
                detail: format!("Tier-0 kernel error: {other:?}"),
            },
        }
    }
}

/// Normalizes IEEE 754 `-0.0` to `+0.0` for deterministic hashing and serialization.
#[inline]
pub fn norm_zero_f64(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

/// Normalizes IEEE 754 `-0.0f32` to `+0.0f32`.
#[inline]
pub fn norm_zero_f32(v: f32) -> f32 {
    if v == 0.0 { 0.0 } else { v }
}

/// Rejects `NaN` / `±Inf` with `SemError::NonFiniteInput` and normalizes `-0.0 -> +0.0`.
#[inline]
pub fn require_finite_f64(v: f64, ctx: &str) -> Result<f64, SemError> {
    if v.is_finite() {
        Ok(norm_zero_f64(v))
    } else {
        Err(SemError::NonFiniteInput {
            code: SemDiagCode::NonFiniteInput,
            detail: format!("{ctx}: expected finite f64, got {v}"),
        })
    }
}

/// Rejects `NaN` / `±Inf` on `f32` with `SemError::NonFiniteInput` and normalizes `-0.0 -> +0.0`.
#[inline]
pub fn require_finite_f32(v: f32, ctx: &str) -> Result<f32, SemError> {
    if v.is_finite() {
        Ok(norm_zero_f32(v))
    } else {
        Err(SemError::NonFiniteInput {
            code: SemDiagCode::NonFiniteInput,
            detail: format!("{ctx}: expected finite f32, got {v}"),
        })
    }
}
