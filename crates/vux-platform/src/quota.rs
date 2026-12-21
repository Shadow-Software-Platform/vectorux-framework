//! Per-Tenant SaaS Quota Accounting & Compute DoS Ceilings (`VUX-SPEC-12` P6.2, `R-04`, `R-05`).
//!
//! Enforces strict per-tenant limits:
//! - Concurrent export jobs, daily export budget, and storage bytes.
//! - Hard compute ceilings: `2DGS` `iters <= 256`, `width/height <= 1024`,
//!   `viz3d` `dataset_size <= 50_000`, SaaS A2UI inline/declared splats `<= 50_000`
//!   (and `.spz` uncompressed `<= 64 MiB` / `<= 250_000` splats).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::PlatformError;

/// Normative `R-04` `.spz` uncompressed memory cap (`64 MiB`).
pub const MAX_SPZ_UNCOMPRESSED_BYTES: usize = 64 * 1024 * 1024;
/// Normative `R-04` `.spz` splat count cap (`250,000`).
pub const MAX_SPLAT_COUNT: usize = 250_000;
/// Normative `P6` SaaS A2UI splat payload cap (`50,000`; `50,001` rejected with `413`/`422`).
pub const MAX_SAAS_A2UI_SPLATS: usize = 50_000;
/// Normative `R-05` `2DGS` fitter iteration cap (`<= 256`).
pub const MAX_2DGS_ITERS: u32 = 256;
/// Normative `R-05` `2DGS` fitter width/height cap (`<= 1024`).
pub const MAX_2DGS_DIM: u32 = 1024;
/// Normative `R-05` `viz3d` dataset size cap (`<= 50,000`).
pub const MAX_VIZ3D_DATASET_SIZE: usize = 50_000;

/// Per-tenant quota policy enforced before admitting jobs or compute workloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TenantQuotaPolicy {
    pub max_concurrent_jobs: u32,
    pub max_daily_exports: u32,
    pub max_storage_bytes: u64,
    pub max_a2ui_splats: usize,
    pub max_2dgs_iters: u32,
    pub max_2dgs_dim: u32,
    pub max_viz3d_dataset_size: usize,
}

impl Default for TenantQuotaPolicy {
    fn default() -> Self {
        Self {
            max_concurrent_jobs: 4,
            max_daily_exports: 100,
            max_storage_bytes: 256 * 1024 * 1024,
            max_a2ui_splats: MAX_SAAS_A2UI_SPLATS,
            max_2dgs_iters: MAX_2DGS_ITERS,
            max_2dgs_dim: MAX_2DGS_DIM,
            max_viz3d_dataset_size: MAX_VIZ3D_DATASET_SIZE,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TenantUsage {
    pub active_jobs: u32,
    pub daily_exports: u32,
    pub storage_bytes: u64,
}

/// Multi-tenant quota meter rejecting resource exhaustion deterministically.
#[derive(Debug, Clone, Default)]
pub struct QuotaMeter {
    default_policy: TenantQuotaPolicy,
    overrides: BTreeMap<String, TenantQuotaPolicy>,
    usage: BTreeMap<String, TenantUsage>,
}

impl QuotaMeter {
    pub fn new(default_policy: TenantQuotaPolicy) -> Self {
        Self {
            default_policy,
            overrides: BTreeMap::new(),
            usage: BTreeMap::new(),
        }
    }

    pub fn set_tenant_policy(&mut self, tenant_id: impl Into<String>, policy: TenantQuotaPolicy) {
        self.overrides.insert(tenant_id.into(), policy);
    }

    pub fn policy_for(&self, tenant_id: &str) -> &TenantQuotaPolicy {
        self.overrides.get(tenant_id).unwrap_or(&self.default_policy)
    }

    pub fn usage_for(&self, tenant_id: &str) -> TenantUsage {
        self.usage.get(tenant_id).cloned().unwrap_or_default()
    }

    /// Acquires one concurrent export job slot and increments daily export counter.
    pub fn try_acquire_export_slot(&mut self, tenant_id: &str) -> Result<TenantUsage, PlatformError> {
        let pol = self.policy_for(tenant_id).clone();
        let u = self.usage.entry(tenant_id.to_string()).or_default();
        if u.active_jobs >= pol.max_concurrent_jobs {
            return Err(PlatformError::QuotaExceeded(format!(
                "tenant '{tenant_id}' concurrent jobs {} >= cap {}",
                u.active_jobs, pol.max_concurrent_jobs
            )));
        }
        if u.daily_exports >= pol.max_daily_exports {
            return Err(PlatformError::QuotaExceeded(format!(
                "tenant '{tenant_id}' daily exports {} >= cap {}",
                u.daily_exports, pol.max_daily_exports
            )));
        }
        u.active_jobs = u.active_jobs.saturating_add(1);
        u.daily_exports = u.daily_exports.saturating_add(1);
        Ok(u.clone())
    }

    /// Releases one active concurrent export job slot (on completion, failure, or lease reap).
    pub fn release_export_slot(&mut self, tenant_id: &str) {
        if let Some(u) = self.usage.get_mut(tenant_id) {
            u.active_jobs = u.active_jobs.saturating_sub(1);
        }
    }

    /// Checks and accounts for additional persistent storage bytes.
    pub fn try_reserve_storage(
        &mut self,
        tenant_id: &str,
        add_bytes: u64,
    ) -> Result<u64, PlatformError> {
        let pol = self.policy_for(tenant_id).clone();
        let u = self.usage.entry(tenant_id.to_string()).or_default();
        let next = u.storage_bytes.saturating_add(add_bytes);
        if next > pol.max_storage_bytes {
            return Err(PlatformError::QuotaExceeded(format!(
                "tenant '{tenant_id}' storage {next} B > cap {} B",
                pol.max_storage_bytes
            )));
        }
        u.storage_bytes = next;
        Ok(next)
    }

    /// Validates `2DGS` fitter parameters against `R-05` hard ceilings (`iters <= 256`, `w/h <= 1024`).
    pub fn validate_2dgs_params(
        &self,
        tenant_id: &str,
        iters: u32,
        width: u32,
        height: u32,
    ) -> Result<(), PlatformError> {
        let pol = self.policy_for(tenant_id);
        let max_it = pol.max_2dgs_iters.min(MAX_2DGS_ITERS);
        let max_d = pol.max_2dgs_dim.min(MAX_2DGS_DIM);
        if iters == 0 || iters > max_it {
            return Err(PlatformError::PayloadTooLarge(format!(
                "R-05 violation: 2DGS iters={iters} outside [1, {max_it}]"
            )));
        }
        if width == 0 || height == 0 || width > max_d || height > max_d {
            return Err(PlatformError::PayloadTooLarge(format!(
                "R-05 violation: 2DGS dimensions {width}x{height} exceed {max_d}x{max_d}"
            )));
        }
        Ok(())
    }

    /// Validates `viz3d` dataset size against `R-05` (`<= 50,000` points).
    pub fn validate_viz3d_dataset(
        &self,
        tenant_id: &str,
        dataset_size: usize,
    ) -> Result<(), PlatformError> {
        let pol = self.policy_for(tenant_id);
        let cap = pol.max_viz3d_dataset_size.min(MAX_VIZ3D_DATASET_SIZE);
        if dataset_size > cap {
            return Err(PlatformError::PayloadTooLarge(format!(
                "R-05 violation: viz3d dataset_size={dataset_size} exceeds cap {cap}"
            )));
        }
        Ok(())
    }

    /// Validates A2UI splat payload count against `P6` SaaS cap (`<= 50,000`).
    pub fn validate_a2ui_splat_count(
        &self,
        tenant_id: &str,
        splat_count: usize,
    ) -> Result<(), PlatformError> {
        let pol = self.policy_for(tenant_id);
        let cap = pol.max_a2ui_splats.min(MAX_SAAS_A2UI_SPLATS);
        if splat_count > cap {
            return Err(PlatformError::PayloadTooLarge(format!(
                "INV-SPLAT-SAAS: A2UI splat count {splat_count} exceeds cap {cap}"
            )));
        }
        Ok(())
    }
}
