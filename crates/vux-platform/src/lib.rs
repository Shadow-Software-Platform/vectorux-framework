#![forbid(unsafe_code)]
//! `vux-platform` — Local & SaaS VectorUX Platform Engine (`VUX-SPEC-12` Phases `P4`–`P6`).
//!
//! Architectural guarantees:
//! - `#![forbid(unsafe_code)]` across the entire crate.
//! - `.vuxproj/` atomic write-temp-fsync-rename storage with SHA-256 hash-chained `wal/journal.ndjson`
//!   and `< 50 ms` crash recovery (`verify_wal_chain` / `recover_from_crash`).
//! - Deterministic `.vuxbundle` archive codec using clean-room `vux-splat::gzip` with zip-slip
//!   (`../../`) and decompression bomb (`> 64 MiB`) protection writing `0` bytes to disk on rejection.
//! - Hardened HTTP/1.1 + bounded streaming `Transfer-Encoding: chunked` + strict `Host` DNS-rebinding
//!   and `Origin` CSWSH (`403`) WebSocket (RFC 6455) relay.
//! - SaaS control plane (`P5`): asymmetric Ed25519 (`RFC 8032`) capability auth (`kid` rotation, `jti` deny-list, `token_epoch` revocation, `±30 s` clock-skew bounds), 4-role RBAC (`Owner`/`Editor`/`Viewer`/`Agent`), convergent multiplayer Property-LWW + fractional indexing + structural tombstones + `is_ancestor` cycle rejection + per-user inverse-delta undo, `v1 -> v2` schema negotiation (`ERR_SCHEMA_MISMATCH`), and `/api/{health,ready,metrics}`.

pub mod asset_fetch;
pub mod auth;
pub mod bundle;
pub mod daemon;
pub mod health;
pub mod http_codec;
pub mod lww_state;
pub mod microvm_runner;
pub mod project_store;
pub mod quota;
pub mod rbac;
pub mod sandbox_wasi;
pub mod worker_pool;
pub mod ws_sync;

use core::fmt;

/// Unified error type across `.vuxproj/`, WAL, `.vuxbundle`, HTTP/WS, LWW sync, auth, and daemon.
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
    QuotaExceeded(String),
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
            Self::QuotaExceeded(m) => write!(f, "quota exceeded: {m}"),
        }
    }
}

impl std::error::Error for PlatformError {}

pub use asset_fetch::{
    AssetFetchPolicy, ValidatedAssetUri, is_forbidden_ipv4, is_forbidden_ipv6, validate_asset_uri,
    validate_spz_payload_bounded,
};
pub use auth::{
    AuthVerifier, Ed25519Issuer, KeyRing, MAX_CLOCK_SKEW_SECS, TokenClaims, hmac_sha256,
    now_epoch_secs,
};
pub use bundle::{
    BUNDLE_MAGIC, BUNDLE_SCHEMA_VERSION, BundleDiff, BundleEntry, BundleExportReport,
    BundleImportReport, MAX_BUNDLE_UNCOMPRESSED_BYTES, ParsedBundle, diff_bundles,
    encode_bundle_from_map, export_bundle, import_bundle, parse_bundle,
};
pub use daemon::{DaemonConfig, PlatformDaemonHandle, run_platform_daemon, spawn_platform_daemon};
pub use health::{HealthSnapshot, MetricsSnapshot};
pub use http_codec::{
    HttpReadError, HttpRequest, MAX_HTTP_BODY_BYTES, MAX_HTTP_HEADER_BYTES, MAX_WS_FRAME_BYTES,
    WsFrame, compute_ws_accept, decode_chunked_complete, is_allowed_host, is_allowed_origin,
    parse_http_request_bytes, read_http_request_stream, read_ws_frame, write_ws_frame,
};
pub use lww_state::{
    HlcStamp, LwwDocument, LwwNodeRecord, LwwRegister, PropField, PropValue, SyncOp,
};
pub use microvm_runner::{
    DEFAULT_ROOTFS_SIZE_MIB, MicroVmConfig, MicroVmWarmPool, SNAPSHOT_RESTORE_SLA_MS, WarmVmSlot,
};
pub use project_store::{
    PROJECT_SCHEMA_VERSION, ProjectManifest, ProjectStore, WAL_GENESIS_PREV_HASH, WalRecord,
    WalRecoveryReport, WalVerificationReport, atomic_write_file, sha256_hex, validate_rel_path,
};
pub use quota::{
    MAX_2DGS_DIM, MAX_2DGS_ITERS, MAX_SAAS_A2UI_SPLATS, MAX_SPLAT_COUNT,
    MAX_SPZ_UNCOMPRESSED_BYTES, MAX_VIZ3D_DATASET_SIZE, QuotaMeter, TenantQuotaPolicy, TenantUsage,
};
pub use rbac::{Permission, Role, authorize, is_permitted};
pub use sandbox_wasi::{
    WasiExportRequest, WasiExportResult, WasiExportTarget, WasiSandboxLimits,
    execute_wasi_sandboxed_export,
};
pub use worker_pool::{
    ExportJob, ExportJobKind, JobState, MAX_JOB_ATTEMPTS, MAX_QUEUE_DEPTH, ReapReport, WorkerPool,
};
pub use ws_sync::{SequencedOp, SyncRelayHub, SyncWireMsg};
