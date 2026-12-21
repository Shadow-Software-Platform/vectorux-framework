//! Canonical error, warning, diagnostic, display-class, and viewport contracts.
//!
//! All core Class 0/1A types (`VuxError`, `VuxWarningCode`, `VuxDiagnosticQ16`,
//! `DisplayClass`, `ViewportQ16`) compile unconditionally in `#![no_std]` with
//! zero heap allocations and zero floating-point instructions.

use core::fmt;

use crate::fixed::Q16;

/// Canonical error codes across all VectorUXFramework crates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VuxError {
    /// `NaN` or `±Inf` rejected at API boundary.
    NonFiniteInput,
    /// Coordinate outside pre-clipped Q16.16 domain `D_Q = [-128, +128]`.
    OutOfDomainQ16,
    /// Fixed-point intermediate overflow precondition breached.
    DomainOverflow,
    /// `N == 0`, non-power-of-2 FFT length, invalid radius/extent, or dimension mismatch.
    InvalidDimension,
    /// NURBS knot vector multiplicity or monotonicity violation.
    InvalidKnotVector,
    /// Singular 2x2/3x3/4x4 matrix inversion or zero scale factor.
    SingularTransform,
    /// Output buffer capacity insufficient.
    BufferTooSmall { required: usize, provided: usize },
    /// `DecodeBudget` or OOM bomb defense limit exceeded.
    ResourceLimitExceeded { limit: usize, requested: usize },
    /// Binary magic/version, WAV header, or container framing invalid.
    InvalidFormat,
    /// Unknown critical bit set in binary header flags.
    UnsupportedFlags(u16),
    /// Header CRC32, payload CRC32, or SHA-256 checksum mismatch.
    ChecksumMismatch,
    /// Malformed binary stream offset, bit width, reserved bit, or truncation.
    CorruptStream,
    /// Cyclic portal or `<use>`/`<template>` reference detected.
    CyclicReference,
    /// Nesting cap exceeded (`iframe > 8`, SVG `<use> > 16`, BSP depth `> 64`).
    MaxNestingExceeded { limit: u16 },
    /// Unrecoverable syntax or UTF-8 parse failure.
    ParseFailure,
    /// Requested display backend or Cargo feature is disabled.
    BackendDisabled,
}

impl fmt::Display for VuxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::NonFiniteInput => f.write_str("non-finite floating-point input rejected"),
            Self::OutOfDomainQ16 => {
                f.write_str("coordinate outside canonical Q16.16 domain [-128, +128]")
            }
            Self::DomainOverflow => f.write_str("fixed-point intermediate domain overflow"),
            Self::InvalidDimension => f.write_str("invalid dimension or geometric parameter"),
            Self::InvalidKnotVector => f.write_str("invalid clamped NURBS knot vector"),
            Self::SingularTransform => f.write_str("singular affine or projective transform"),
            Self::BufferTooSmall { required, provided } => write!(
                f,
                "output buffer too small: required {required} bytes, provided {provided} bytes"
            ),
            Self::ResourceLimitExceeded { limit, requested } => write!(
                f,
                "resource limit exceeded: limit {limit}, requested {requested}"
            ),
            Self::InvalidFormat => f.write_str("invalid binary or container format"),
            Self::UnsupportedFlags(flags) => write!(f, "unsupported critical flags: 0x{flags:04x}"),
            Self::ChecksumMismatch => f.write_str("checksum verification failed"),
            Self::CorruptStream => f.write_str("corrupt or truncated binary stream"),
            Self::CyclicReference => f.write_str("cyclic reference detected"),
            Self::MaxNestingExceeded { limit } => {
                write!(f, "maximum nesting depth exceeded (limit: {limit})")
            }
            Self::ParseFailure => f.write_str("parse failure"),
            Self::BackendDisabled => f.write_str("requested backend is disabled"),
        }
    }
}

impl core::error::Error for VuxError {}

/// Non-fatal deterministic diagnostic warning codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VuxWarningCode {
    DepthCapExceeded,
    UnsupportedPixelFilter,
    UnsupportedCssProperty,
    CanvasRingEviction,
    PixelMutationRejected,
    IncompressibleEntropyFloor,
    NyquistBrailleFallback,
    ZalgoCombiningClamped,
    BidiDepthClamped,
    AnalyticalFilterApproximation,
    HostCapabilityRequired,
    NonRigidQ16Transform,
    ClosedContourRebaseApproximated,
}

/// Zero-float Class 0/1A diagnostic struct (unconditionally compiled without `f64`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VuxDiagnosticQ16 {
    pub code: VuxWarningCode,
    pub node_id: u32,
    pub metric_a: Q16,
    pub metric_b: Q16,
}

/// Host `f64` diagnostic struct (gated behind Cargo feature `f64`).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VuxDiagnostic {
    pub code: VuxWarningCode,
    pub node_id: u32,
    pub metric_a: f64,
    pub metric_b: f64,
}

/// Canonical 5-tier Vector-Law display hardware taxonomy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayClass {
    Class0BrailleTty,
    Class1AMono1Bit,
    Class1BRgbRaster,
    Class2Vector,
    Class3GpuSdf,
}

/// Zero-float Class 0/1A viewport descriptor (6 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportQ16 {
    pub width: u16,
    pub height: u16,
    /// Effective luminance bit depth (`1`, `2`, or `4`).
    pub bit_depth: u8,
}

impl ViewportQ16 {
    #[inline]
    pub const fn new(width: u16, height: u16, bit_depth: u8) -> Self {
        Self {
            width,
            height,
            bit_depth,
        }
    }

    #[inline]
    pub const fn is_degenerate_zero(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    #[inline]
    pub const fn is_semantic_only(&self) -> bool {
        !self.is_degenerate_zero() && (self.width < 2 || self.height < 2)
    }

    #[inline]
    pub const fn is_admissible(&self) -> bool {
        self.width >= 2 && self.height >= 2
    }
}

/// Host `f64` viewport specification (gated behind Cargo feature `f64`).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportSpec {
    pub width: u32,
    pub height: u32,
    pub dpi_scale: f64,
    /// Effective channel/luminance bit depth (`1`, `2`, `4`, or `8`).
    pub bit_depth: u8,
}

#[cfg(feature = "f64")]
impl ViewportSpec {
    #[inline]
    pub const fn new(width: u32, height: u32, dpi_scale: f64, bit_depth: u8) -> Self {
        Self {
            width,
            height,
            dpi_scale,
            bit_depth,
        }
    }

    #[inline]
    pub const fn is_degenerate_zero(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    #[inline]
    pub const fn is_semantic_only(&self) -> bool {
        !self.is_degenerate_zero() && (self.width < 2 || self.height < 2)
    }

    #[inline]
    pub const fn is_admissible(&self) -> bool {
        self.width >= 2 && self.height >= 2
    }
}

/// Alias for `ViewportSpec` matching compact scene primitive naming.
#[cfg(feature = "f64")]
pub type Viewport = ViewportSpec;
