//! Structured Operator Health, Readiness & Metrics Endpoints (`VUX-SPEC-12` P5.2).
//!
//! Powers `GET /api/health`, `GET /api/ready`, and `GET /api/metrics` with deterministic JSON
//! schemas reporting `wal_head_sha256`, `active_ws_conns`, `schema_version`, and `z_buffer_bytes: 0`.

use serde::{Deserialize, Serialize};

use crate::project_store::PROJECT_SCHEMA_VERSION;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthSnapshot {
    pub status: String,
    pub ready: bool,
    pub server: String,
    pub schema_version: u16,
    pub min_supported_schema: u16,
    pub wal_valid: bool,
    pub wal_seq: u64,
    pub wal_head_sha256: String,
    pub active_ws_conns: usize,
    pub z_buffer_bytes: u64,
    pub unsafe_blocks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetricsSnapshot {
    pub server: String,
    pub schema_version: u16,
    pub wal_seq: u64,
    pub wal_head_sha256: String,
    pub active_http_conns: usize,
    pub active_ws_conns: usize,
    pub ws_upgrades_total: usize,
    pub http_requests_total: usize,
    pub auth_rejections_total: usize,
    pub rbac_rejections_total: usize,
    pub sync_ops_applied: u64,
    pub z_buffer_bytes: u64,
}

impl HealthSnapshot {
    pub fn build(
        min_supported_schema: u16,
        wal_valid: bool,
        wal_seq: u64,
        wal_head_sha256: String,
        active_ws_conns: usize,
    ) -> Self {
        Self {
            status: if wal_valid {
                String::from("ok")
            } else {
                String::from("degraded")
            },
            ready: wal_valid,
            server: String::from("vux-platform"),
            schema_version: PROJECT_SCHEMA_VERSION,
            min_supported_schema,
            wal_valid,
            wal_seq,
            wal_head_sha256,
            active_ws_conns,
            z_buffer_bytes: 0,
            unsafe_blocks: 0,
        }
    }
}
