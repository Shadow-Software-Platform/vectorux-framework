//! Bounded Multi-Tenant Export Worker Pool, Lease Reaper & Dead-Letter Queue (`VUX-SPEC-12` P6.1).
//!
//! Guarantees:
//! - Bounded queue depth (`MAX_QUEUE_DEPTH`) with per-tenant quota accounting (`QuotaMeter`).
//! - Worker lease expiry reaper (`reap_expired_leases`) re-queues crashed/hung jobs up to
//!   `MAX_JOB_ATTEMPTS = 3` and transitions poisoned jobs to `JobState::DeadLetter` within
//!   `<= 2 * lease_ttl_ms` with `0` orphaned sandboxes!

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::PlatformError;
use crate::quota::QuotaMeter;

pub const MAX_QUEUE_DEPTH: usize = 256;
pub const MAX_JOB_ATTEMPTS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportJobKind {
    WasiSvg,
    WasiPng,
    WasiVuxb,
    WasiDslJunit,
    MicroVmThumbv6mElf,
    MicroVmWgpuSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Leased {
        worker_id: String,
        sandbox_id: String,
        leased_at_ms: u64,
        lease_expires_at_ms: u64,
    },
    Completed {
        artifact_sha256: String,
        artifact_bytes: usize,
        completed_at_ms: u64,
    },
    DeadLetter {
        reason: String,
        attempts: u32,
        dead_lettered_at_ms: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportJob {
    pub job_id: u64,
    pub tenant_id: String,
    pub kind: ExportJobKind,
    pub payload_bytes: usize,
    pub attempts: u32,
    pub created_at_ms: u64,
    pub state: JobState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReapReport {
    pub requeued_jobs: Vec<u64>,
    pub dead_lettered_jobs: Vec<u64>,
    pub sandboxes_reaped: usize,
    pub remaining_orphaned_sandboxes: usize,
}

/// Deterministic bounded worker pool with lease-expiry reaping and dead-letter transition.
#[derive(Debug, Clone)]
pub struct WorkerPool {
    max_queue_depth: usize,
    lease_ttl_ms: u64,
    max_attempts: u32,
    next_job_id: u64,
    next_sandbox_id: u64,
    queue: VecDeque<u64>,
    jobs: BTreeMap<u64, ExportJob>,
    active_sandboxes: BTreeSet<String>,
    quota: QuotaMeter,
}

impl WorkerPool {
    pub fn new(max_queue_depth: usize, lease_ttl_ms: u64, quota: QuotaMeter) -> Self {
        Self {
            max_queue_depth: max_queue_depth.clamp(1, MAX_QUEUE_DEPTH),
            lease_ttl_ms: lease_ttl_ms.max(1),
            max_attempts: MAX_JOB_ATTEMPTS,
            next_job_id: 1,
            next_sandbox_id: 1,
            queue: VecDeque::new(),
            jobs: BTreeMap::new(),
            active_sandboxes: BTreeSet::new(),
            quota,
        }
    }

    pub fn lease_ttl_ms(&self) -> u64 {
        self.lease_ttl_ms
    }

    pub fn queued_len(&self) -> usize {
        self.queue.len()
    }

    pub fn active_sandbox_count(&self) -> usize {
        self.active_sandboxes.len()
    }

    pub fn get_job(&self, job_id: u64) -> Option<&ExportJob> {
        self.jobs.get(&job_id)
    }

    pub fn quota(&self) -> &QuotaMeter {
        &self.quota
    }

    pub fn quota_mut(&mut self) -> &mut QuotaMeter {
        &mut self.quota
    }

    /// Admits a tenant export job into the bounded queue after enforcing quota & queue depth caps.
    pub fn enqueue(
        &mut self,
        tenant_id: impl Into<String>,
        kind: ExportJobKind,
        payload_bytes: usize,
        now_ms: u64,
    ) -> Result<u64, PlatformError> {
        if self.queue.len() >= self.max_queue_depth {
            return Err(PlatformError::QuotaExceeded(format!(
                "worker pool queue depth {} reached cap {}",
                self.queue.len(),
                self.max_queue_depth
            )));
        }
        let tenant = tenant_id.into();
        let _ = self.quota.try_acquire_export_slot(&tenant)?;
        let job_id = self.next_job_id;
        self.next_job_id = self.next_job_id.saturating_add(1);
        self.jobs.insert(
            job_id,
            ExportJob {
                job_id,
                tenant_id: tenant,
                kind,
                payload_bytes,
                attempts: 0,
                created_at_ms: now_ms,
                state: JobState::Queued,
            },
        );
        self.queue.push_back(job_id);
        Ok(job_id)
    }

    /// Leases the next queued job to `worker_id` with an isolated sandbox handle and TTL.
    pub fn lease_next(&mut self, worker_id: &str, now_ms: u64) -> Option<ExportJob> {
        while let Some(job_id) = self.queue.pop_front() {
            let Some(job) = self.jobs.get_mut(&job_id) else {
                continue;
            };
            if !matches!(job.state, JobState::Queued) {
                continue;
            }
            job.attempts = job.attempts.saturating_add(1);
            let sb_id = format!("sbx_{}_{}", job.job_id, self.next_sandbox_id);
            self.next_sandbox_id = self.next_sandbox_id.saturating_add(1);
            self.active_sandboxes.insert(sb_id.clone());
            job.state = JobState::Leased {
                worker_id: worker_id.to_string(),
                sandbox_id: sb_id,
                leased_at_ms: now_ms,
                lease_expires_at_ms: now_ms.saturating_add(self.lease_ttl_ms),
            };
            return Some(job.clone());
        }
        None
    }

    /// Marks a leased job completed, tears down its sandbox, and releases the tenant's concurrent slot.
    pub fn complete_job(
        &mut self,
        job_id: u64,
        worker_id: &str,
        artifact_sha256: String,
        artifact_bytes: usize,
        now_ms: u64,
    ) -> Result<(), PlatformError> {
        let Some(job) = self.jobs.get_mut(&job_id) else {
            return Err(PlatformError::NotFound(format!("job {job_id} not found")));
        };
        let sandbox_id = match &job.state {
            JobState::Leased {
                worker_id: w,
                sandbox_id,
                ..
            } if w == worker_id => sandbox_id.clone(),
            _ => {
                return Err(PlatformError::Forbidden(format!(
                    "worker '{worker_id}' does not hold active lease for job {job_id}"
                )));
            }
        };
        self.active_sandboxes.remove(&sandbox_id);
        let tenant = job.tenant_id.clone();
        job.state = JobState::Completed {
            artifact_sha256,
            artifact_bytes,
            completed_at_ms: now_ms,
        };
        self.quota.release_export_slot(&tenant);
        Ok(())
    }

    /// Reaps all expired worker leases (e.g., after worker SIGKILL/crash):
    /// destroys every expired sandbox (`0` orphans), re-queues jobs with `attempts < max_attempts`,
    /// and moves exhausted poisoned jobs into `JobState::DeadLetter` (releasing tenant slot).
    pub fn reap_expired_leases(&mut self, now_ms: u64) -> ReapReport {
        let mut rep = ReapReport::default();
        let expired_ids: Vec<u64> = self
            .jobs
            .iter()
            .filter_map(|(&id, job)| match job.state {
                JobState::Leased {
                    lease_expires_at_ms,
                    ..
                } if now_ms >= lease_expires_at_ms => Some(id),
                _ => None,
            })
            .collect();

        for id in expired_ids {
            let Some(job) = self.jobs.get_mut(&id) else {
                continue;
            };
            let sandbox_id = match &job.state {
                JobState::Leased { sandbox_id, .. } => sandbox_id.clone(),
                _ => continue,
            };
            if self.active_sandboxes.remove(&sandbox_id) {
                rep.sandboxes_reaped += 1;
            }
            if job.attempts < self.max_attempts {
                job.state = JobState::Queued;
                self.queue.push_back(id);
                rep.requeued_jobs.push(id);
            } else {
                let tenant = job.tenant_id.clone();
                job.state = JobState::DeadLetter {
                    reason: format!(
                        "worker lease expired {} times (max_attempts={})",
                        job.attempts, self.max_attempts
                    ),
                    attempts: job.attempts,
                    dead_lettered_at_ms: now_ms,
                };
                self.quota.release_export_slot(&tenant);
                rep.dead_lettered_jobs.push(id);
            }
        }
        // Count any active sandboxes not owned by a currently Leased job (invariant: ALWAYS 0!)
        let leased_sbxs: BTreeSet<&str> = self
            .jobs
            .values()
            .filter_map(|j| match &j.state {
                JobState::Leased { sandbox_id, .. } => Some(sandbox_id.as_str()),
                _ => None,
            })
            .collect();
        rep.remaining_orphaned_sandboxes = self
            .active_sandboxes
            .iter()
            .filter(|s| !leased_sbxs.contains(s.as_str()))
            .count();
        rep
    }
}
