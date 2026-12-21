//! Firecracker microVM Runner Contract & Snapshot-Restore Warm Pool (`VUX-SPEC-12` P6.1, `R-07`).
//!
//! Governs isolated native/GPU/bare-metal SaaS export builds (`thumbv6m-none-eabi` ELF,
//! Lavapipe/SwiftShader headless snapshots):
//! - Immutable `~1.2 GiB` SquashFS rootfs (`rootfs_read_only: true`, `rustc 1.89`,
//!   `thumbv6m-none-eabi`, `rust-lld`, Lavapipe/SwiftShader).
//! - Strictly `0` outbound NICs (`network_interfaces == 0`) — zero egress exfiltration surface.
//! - `<= 125 ms` warm snapshot-restore SLA (`snapshot_restore_sla_ms <= 125`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::PlatformError;

pub const DEFAULT_ROOTFS_SIZE_MIB: u32 = 1228; // ~1.2 GiB immutable SquashFS
pub const SNAPSHOT_RESTORE_SLA_MS: u64 = 125;

/// Immutable Firecracker microVM guest specification (`deploy/microvm/firecracker_rootfs.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MicroVmConfig {
    pub rootfs_image: String,
    pub rootfs_format: String,
    pub rootfs_read_only: bool,
    pub rootfs_size_mib: u32,
    pub toolchain_packages: Vec<String>,
    pub vcpu_count: u8,
    pub mem_size_mib: u32,
    /// MUST ALWAYS be `0` (`R-07`: zero outbound NICs inside untrusted export microVMs).
    pub network_interfaces: u8,
    pub snapshot_restore_sla_ms: u64,
    pub wall_timeout_ms: u64,
}

impl Default for MicroVmConfig {
    fn default() -> Self {
        Self {
            rootfs_image: String::from("/var/lib/vux-microvm/vux-export-rootfs-v2.squashfs"),
            rootfs_format: String::from("squashfs"),
            rootfs_read_only: true,
            rootfs_size_mib: DEFAULT_ROOTFS_SIZE_MIB,
            toolchain_packages: vec![
                String::from("rustc-1.89.0"),
                String::from("target-thumbv6m-none-eabi"),
                String::from("rust-lld"),
                String::from("mesa-lavapipe"),
                String::from("swiftshader-vk"),
            ],
            vcpu_count: 2,
            mem_size_mib: 512,
            network_interfaces: 0,
            snapshot_restore_sla_ms: SNAPSHOT_RESTORE_SLA_MS,
            wall_timeout_ms: 30_000,
        }
    }
}

impl MicroVmConfig {
    /// Enforces `R-07` security invariants on the Firecracker microVM configuration.
    pub fn validate(&self) -> Result<(), PlatformError> {
        if !self.rootfs_read_only || !self.rootfs_format.eq_ignore_ascii_case("squashfs") {
            return Err(PlatformError::Forbidden(String::from(
                "Firecracker R-07 violation: rootfs MUST be immutable read-only SquashFS",
            )));
        }
        if self.network_interfaces != 0 {
            return Err(PlatformError::Forbidden(format!(
                "Firecracker R-07 violation: network_interfaces={} MUST be 0 (zero outbound NIC)",
                self.network_interfaces
            )));
        }
        if self.snapshot_restore_sla_ms > SNAPSHOT_RESTORE_SLA_MS {
            return Err(PlatformError::InvalidFormat(format!(
                "snapshot_restore_sla_ms {} exceeds {SNAPSHOT_RESTORE_SLA_MS} ms SLA",
                self.snapshot_restore_sla_ms
            )));
        }
        if self.vcpu_count == 0 || self.mem_size_mib < 128 || self.mem_size_mib > 4096 {
            return Err(PlatformError::InvalidFormat(String::from(
                "invalid Firecracker vCPU or memory sizing",
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarmVmSlot {
    pub slot_id: String,
    pub restored_ms: u64,
    pub network_interfaces: u8,
}

/// Deterministic Firecracker warm snapshot pool tracker guaranteeing zero leaked VMs.
#[derive(Debug, Clone)]
pub struct MicroVmWarmPool {
    config: MicroVmConfig,
    max_slots: usize,
    next_id: u64,
    active_slots: BTreeSet<String>,
}

impl MicroVmWarmPool {
    pub fn new(config: MicroVmConfig, max_slots: usize) -> Result<Self, PlatformError> {
        config.validate()?;
        Ok(Self {
            config,
            max_slots: max_slots.max(1),
            next_id: 1,
            active_slots: BTreeSet::new(),
        })
    }

    pub fn config(&self) -> &MicroVmConfig {
        &self.config
    }

    pub fn active_slot_count(&self) -> usize {
        self.active_slots.len()
    }

    /// Acquires a warm snapshot-restored microVM slot within the `<= 125 ms` SLA.
    pub fn acquire_warm_slot(&mut self, simulated_restore_ms: u64) -> Result<WarmVmSlot, PlatformError> {
        if self.active_slots.len() >= self.max_slots {
            return Err(PlatformError::QuotaExceeded(format!(
                "Firecracker warm pool saturated ({}/{})",
                self.active_slots.len(),
                self.max_slots
            )));
        }
        if simulated_restore_ms > self.config.snapshot_restore_sla_ms {
            return Err(PlatformError::QuotaExceeded(format!(
                "Firecracker snapshot restore {simulated_restore_ms} ms exceeded SLA {} ms",
                self.config.snapshot_restore_sla_ms
            )));
        }
        let slot_id = format!("fc_vm_{}", self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.active_slots.insert(slot_id.clone());
        Ok(WarmVmSlot {
            slot_id,
            restored_ms: simulated_restore_ms,
            network_interfaces: self.config.network_interfaces,
        })
    }

    /// Destroys a microVM slot cleanly (preventing orphaned VM leaks).
    pub fn destroy_slot(&mut self, slot_id: &str) -> bool {
        self.active_slots.remove(slot_id)
    }
}
