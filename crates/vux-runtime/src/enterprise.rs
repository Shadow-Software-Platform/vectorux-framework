//! Enterprise RBAC Layout Invariance (`PermissionPolicy`) & Deterministic Optimistic UI
//! Overlay (`Optimistic<T>`) for `vux-runtime` (`VUX-SPEC-13` §4.2.3).
//!
//! Enforces two critical enterprise UI guarantees with zero external dependencies:
//! 1. **RBAC Layout Invariance:** [`PermissionPolicy`] gates interaction, AccessKit state
//!    (`read_only` / `disabled`), and vector lock affordances — NEVER Taffy box geometry
//!    (`0.0 px` layout delta across `Allowed` / `ReadOnly` / `Denied`).
//! 2. **Bounded Optimistic Updates:** [`Optimistic<T>`] displays local edits immediately while
//!    tracking authoritative state and deterministically rolling back via [`ClockPort`] after
//!    `timeout_ms` (default `5_000 ms`) if unconfirmed.

use serde::{Deserialize, Serialize};

use crate::io::ClockPort;

/// Default bounded optimistic rollback timeout in milliseconds (`5 s`).
pub const DEFAULT_OPTIMISTIC_TIMEOUT_MS: u64 = 5_000;

/// UI-level authorization state enforcing **RBAC Layout Invariance**:
/// Permission changes interaction/affordance — NEVER layout geometry (`LayoutRect` delta == 0.0 px).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PermissionPolicy {
    #[default]
    Allowed,
    ReadOnly {
        reason: String,
    },
    Denied {
        reason: String,
    },
}

impl PermissionPolicy {
    /// Constructs a `ReadOnly` policy with an operator-facing rationale.
    pub fn read_only(reason: impl Into<String>) -> Self {
        Self::ReadOnly {
            reason: reason.into(),
        }
    }

    /// Constructs a `Denied` policy with an operator-facing rationale.
    pub fn denied(reason: impl Into<String>) -> Self {
        Self::Denied {
            reason: reason.into(),
        }
    }

    /// Returns `true` iff interactive mutations (click, toggle, edit, drag) are authorized.
    #[inline]
    pub const fn allows_mutation(&self) -> bool {
        matches!(self, Self::Allowed)
    }

    /// Returns `true` iff this policy is `ReadOnly`.
    #[inline]
    pub const fn is_read_only(&self) -> bool {
        matches!(self, Self::ReadOnly { .. })
    }

    /// Returns `true` iff this policy is `Denied`.
    #[inline]
    pub const fn is_denied(&self) -> bool {
        matches!(self, Self::Denied { .. })
    }

    /// Returns the human-readable denial/read-only rationale when mutation is blocked.
    #[inline]
    pub fn denial_reason(&self) -> Option<&str> {
        match self {
            Self::Allowed => None,
            Self::ReadOnly { reason } | Self::Denied { reason } => Some(reason.as_str()),
        }
    }
}

/// Active unconfirmed optimistic transaction state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingOptimistic<T> {
    pub tx_id: u64,
    pub value: T,
    pub started_at_ms: u64,
}

/// Structured rollback receipt emitted when an optimistic update is reverted or times out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptimisticRollback<T> {
    pub tx_id: u64,
    pub reverted_to: T,
    pub reason: String,
}

/// Deterministic local optimistic-update overlay with bounded rollback timeout (`ClockPort`-driven).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Optimistic<T: Clone + PartialEq> {
    committed: T,
    pending: Option<PendingOptimistic<T>>,
    timeout_ms: u64,
    next_tx_id: u64,
}

impl<T: Clone + PartialEq> Optimistic<T> {
    /// Creates an optimistic cell seeded with `initial` and bounded `timeout_ms`.
    pub fn new(initial: T, timeout_ms: u64) -> Self {
        Self {
            committed: initial,
            pending: None,
            timeout_ms: timeout_ms.max(1),
            next_tx_id: 1,
        }
    }

    /// Creates an optimistic cell with the canonical `5_000 ms` rollback ceiling.
    pub fn with_default_timeout(initial: T) -> Self {
        Self::new(initial, DEFAULT_OPTIMISTIC_TIMEOUT_MS)
    }

    /// Returns the currently displayed value (pending overlay if active, else committed value).
    #[inline]
    pub fn display_value(&self) -> &T {
        match &self.pending {
            Some(p) => &p.value,
            None => &self.committed,
        }
    }

    /// Returns the last server/authoritatively committed value.
    #[inline]
    pub fn committed_value(&self) -> &T {
        &self.committed
    }

    /// Returns `true` while an unconfirmed optimistic overlay is active.
    #[inline]
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Returns the active pending transaction ID, if any.
    #[inline]
    pub fn pending_tx_id(&self) -> Option<u64> {
        self.pending.as_ref().map(|p| p.tx_id)
    }

    /// Configured rollback timeout in milliseconds.
    #[inline]
    pub const fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    /// Applies an immediate optimistic value at `now_ms`, returning its monotonic `tx_id`.
    pub fn apply(&mut self, optimistic_next: T, now_ms: u64) -> u64 {
        let tx_id = self.next_tx_id;
        self.next_tx_id = self.next_tx_id.saturating_add(1).max(1);
        self.pending = Some(PendingOptimistic {
            tx_id,
            value: optimistic_next,
            started_at_ms: now_ms,
        });
        tx_id
    }

    /// Applies an immediate optimistic value stamped from any [`ClockPort`] (e.g. `VirtualClock`).
    pub fn apply_with_clock<C: ClockPort>(&mut self, optimistic_next: T, clock: &C) -> u64 {
        self.apply(optimistic_next, clock.now_ms())
    }

    /// Confirms transaction `tx_id` with `authoritative` state.
    ///
    /// Returns `true` iff `tx_id` matches the active pending transaction (stale out-of-order
    /// ACKs from superseded transactions are ignored and return `false`).
    pub fn commit(&mut self, tx_id: u64, authoritative: T) -> bool {
        if self.pending.as_ref().is_some_and(|p| p.tx_id == tx_id) {
            self.committed = authoritative;
            self.pending = None;
            true
        } else {
            false
        }
    }

    /// Explicitly rolls back transaction `tx_id` to the last committed value.
    pub fn rollback(
        &mut self,
        tx_id: u64,
        reason: impl Into<String>,
    ) -> Option<OptimisticRollback<T>> {
        if self.pending.as_ref().is_some_and(|p| p.tx_id == tx_id) {
            self.pending = None;
            Some(OptimisticRollback {
                tx_id,
                reverted_to: self.committed.clone(),
                reason: reason.into(),
            })
        } else {
            None
        }
    }

    /// Deterministic timeout enforcement via `ClockPort` / `VirtualClock`.
    ///
    /// If `now_ms - started_at_ms >= timeout_ms`, clears the pending overlay and returns
    /// [`OptimisticRollback`] reverting [`Self::display_value`] to [`Self::committed_value`].
    pub fn tick(&mut self, now_ms: u64) -> Option<OptimisticRollback<T>> {
        let timed_out_tx = self.pending.as_ref().and_then(|p| {
            if now_ms.saturating_sub(p.started_at_ms) >= self.timeout_ms {
                Some(p.tx_id)
            } else {
                None
            }
        })?;
        self.pending = None;
        Some(OptimisticRollback {
            tx_id: timed_out_tx,
            reverted_to: self.committed.clone(),
            reason: format!(
                "optimistic transaction {timed_out_tx} timed out after {} ms",
                self.timeout_ms
            ),
        })
    }

    /// Convenience wrapper advancing timeout checks against any [`ClockPort`].
    pub fn tick_with_clock<C: ClockPort>(&mut self, clock: &C) -> Option<OptimisticRollback<T>> {
        self.tick(clock.now_ms())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::io::VirtualClock;

    #[test]
    fn optimistic_apply_commit_and_deterministic_5s_timeout_rollback() {
        let clock = VirtualClock::new(1_000);
        let mut opt = Optimistic::with_default_timeout(String::from("draft"));
        assert_eq!(opt.display_value(), "draft");
        assert!(!opt.is_pending());

        let tx1 = opt.apply_with_clock(String::from("pending"), &clock);
        assert_eq!(opt.display_value(), "pending");
        assert_eq!(opt.committed_value(), "draft");
        assert!(opt.is_pending());

        clock.advance(Duration::from_millis(4_999));
        assert!(opt.tick_with_clock(&clock).is_none());
        assert_eq!(opt.display_value(), "pending");

        clock.advance(Duration::from_millis(1));
        let rb = opt.tick_with_clock(&clock).expect("must roll back at 5000 ms");
        assert_eq!(rb.tx_id, tx1);
        assert_eq!(rb.reverted_to, "draft");
        assert_eq!(opt.display_value(), "draft");
        assert!(!opt.is_pending());

        // Commit happy path & stale tx rejection
        let tx2 = opt.apply(String::from("staging"), clock.now_ms());
        assert!(!opt.commit(tx1, String::from("stale")));
        assert!(opt.commit(tx2, String::from("published")));
        assert_eq!(opt.display_value(), "published");
        assert_eq!(opt.committed_value(), "published");
        assert!(!opt.is_pending());
    }
}
