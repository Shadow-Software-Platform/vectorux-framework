#![forbid(unsafe_code)]
//! `vux-platform` — Local & SaaS VectorUX Platform Engine (`VUX-SPEC-12` Phases `P4`–`P6`).
//!
//! Architectural guarantees:
//! - `#![forbid(unsafe_code)]`, strictly zero external crates in protocol, WAL, and `.vuxbundle` core.
//! - `.vuxproj/` atomic write-temp-fsync-rename storage with SHA-256 hash-chained `wal/journal.ndjson`
//!   and `< 50 ms` crash recovery (`verify_wal_chain` / `recover_from_crash`).
//! - Deterministic `.vuxbundle` archive codec using clean-room `vux-splat::gzip` with zip-slip
//!   (`../../`) and decompression bomb (`> 64 MiB`) protection writing `0` bytes to disk on rejection.
//! - Hardened HTTP/1.1 + bounded streaming `Transfer-Encoding: chunked` + strict `Host` DNS-rebinding
//!   and `Origin` CSWSH (`403`) WebSocket (RFC 6455) relay.

pub mod bundle;
pub mod daemon;
pub mod http_codec;
pub mod project_store;

use core::fmt;

/// Unified error type across `.vuxproj/`, WAL, `.vuxbundle`, HTTP/WS, and platform daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformError {
    Io(String),
    InvalidPath(String),
    InvalidFormat(String),
    PayloadTooLarge(String),
    WalHashMismatch {
        seq: u64,
        expected: String,
        actual: String,
    },
    WalSequenceGap {
        expected: u64,
        actual: u64,
    },
    BundleDowngradeUnsupported {
        bundle_schema: u16,
        target_schema: u16,
    },
    Forbidden(String),
    Unauthorized(String),
    NotFound(String),
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(m) => write!(f, "I/O error: {m}"),
            Self::InvalidPath(m) => write!(f, "invalid/unsafe path: {m}"),
            Self::InvalidFormat(m) => write!(f, "invalid format: {m}"),
            Self::PayloadTooLarge(m) => write!(f, "payload too large: {m}"),
            Self::WalHashMismatch {
                seq,
                expected,
                actual,
            } => write!(
                f,
                "WAL SHA-256 hash mismatch at seq {seq}: expected {expected}, got {actual}"
            ),
            Self::WalSequenceGap { expected, actual } => {
                write!(f, "WAL sequence gap: expected {expected}, got {actual}")
            }
            Self::BundleDowngradeUnsupported {
                bundle_schema,
                target_schema,
            } => write!(
                f,
                "ERR_BUNDLE_DOWNGRADE_UNSUPPORTED: bundle schema v{bundle_schema} -> v{target_schema} requires --compat-export-v1"
            ),
            Self::Forbidden(m) => write!(f, "forbidden: {m}"),
            Self::Unauthorized(m) => write!(f, "unauthorized: {m}"),
            Self::NotFound(m) => write!(f, "not found: {m}"),
        }
    }
}

impl std::error::Error for PlatformError {}

pub use bundle::{
    BUNDLE_MAGIC, BUNDLE_SCHEMA_VERSION, BundleDiff, BundleEntry, BundleExportReport,
    BundleImportReport, MAX_BUNDLE_ENTRIES, MAX_BUNDLE_UNCOMPRESSED_BYTES, diff_bundles,
    export_bundle, import_bundle, parse_bundle, validate_bundle_rel_path,
};
pub use daemon::{DaemonConfig, PlatformDaemonHandle, run_platform_daemon, spawn_platform_daemon};
pub use http_codec::{
    HttpRequest, MAX_HTTP_HEADER_BYTES, MAX_WS_FRAME_BYTES, WsFrame, compute_ws_accept,
    decode_chunked_complete, is_allowed_host, is_allowed_origin, parse_http_request_bytes,
    read_ws_frame, write_ws_frame,
};
pub use project_store::{
    PROJECT_SCHEMA_VERSION, ProjectManifest, ProjectStore, WalRecord, WalRecoveryReport,
    WalVerificationReport, atomic_write_file,
};
