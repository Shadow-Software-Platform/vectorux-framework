//! Comprehensive Non-Blocking Event Bus & Legacy Blocking Envelope with Correlation IDs
//! (`VUX-SPEC-08` FR-DSL-05 & FR-DSL-06).
//!
//! Architectural Guarantees:
//! - 100% NON-BLOCKING internal execution: publishing, scheduling, propagation (`Capture -> AtTarget -> Bubble`
//!   across all 5 scopes `Runtime -> Application -> Viewport -> Group* -> Element`), and correlation
//!   routing NEVER park threads, acquire OS mutexes, or stall UI frames.
//! - Every `EventEnvelope` is automatically enriched with `NavigationEnrichment` by the Global
//!   Navigation FSM producer before delivery, carries monotonic `event_id`, causal `causation_id`,
//!   and optional deterministic `CorrelationId`.
//! - Legacy blocking consumers wrap synchronous calls in `LegacyBlockingBridge`, which mints a
//!   unique deterministic `CorrelationId`, dispatches a strictly non-blocking internal event,
//!   supports concurrent out-of-order resolution, cancellation, and deterministic tick deadlines!

use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vux_math::Sha256Hasher;

use crate::ast::DslValue;
use crate::navigation::NavigationEnrichment;
use crate::scope::{ScopeKey, ScopePath};

/// Bounded non-blocking FIFO queue capacity preventing unbounded memory growth (`NFR-DSL-05`).
pub const MAX_EVENT_QUEUE: usize = 16_384;
/// Bounded audit history retained for headless VM assertions & debugging.
pub const MAX_EVENT_LOG: usize = 4_096;

/// Deterministic correlation identifier linking legacy blocking requests to non-blocking responses.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CorrelationId {
    pub seq: u64,
    pub token: String,
}

impl CorrelationId {
    pub fn mint(seq: u64, kind: &str, tick: u64) -> Self {
        let mut h = Sha256Hasher::new();
        h.update(&seq.to_le_bytes());
        h.update(kind.as_bytes());
        h.update(&tick.to_le_bytes());
        let d = h.finalize();
        let token = format!(
            "corr-{:04}-{:02x}{:02x}{:02x}{:02x}",
            seq, d[0], d[1], d[2], d[3]
        );
        Self { seq, token }
    }
}

/// Propagation phase across the 5-tier runtime scope hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PropagationPhase {
    Capture = 0,
    AtTarget = 1,
    Bubble = 2,
}

/// Comprehensive event taxonomy covering Construct, Interaction, System, Navigation & Correlation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EventKind {
    // Construct lifecycle & equations
    ConstructCreated,
    ConstructDestroyed,
    ConstructMutated,
    GeometryChanged,
    StateChanged,
    SpringSettled,
    ValueChanged,
    // User interactions
    PointerDown,
    PointerMove,
    PointerUp,
    Click,
    DoubleClick,
    ContextMenuRequest,
    HoverEnter,
    HoverLeave,
    Focus,
    Blur,
    KeyDown,
    KeyUp,
    TextInput,
    Wheel,
    DragStart,
    DragMove,
    DragEnd,
    // System events
    RuntimeBoot,
    Tick,
    ViewportResized,
    ThemeChanged,
    TargetChanged,
    DslRecompiled,
    DiagnosticEmitted,
    // Navigation FSM producer events
    NavBeforeTransition,
    NavEntered,
    NavLeft,
    NavBlocked,
    NavHistoryChanged,
    BreadcrumbUpdated,
    ContextMenuResolved,
    // Non-blocking correlation-ID response channel
    CorrelatedRequest(String),
    CorrelatedResponse,
    // Domain-defined custom events
    Custom(String),
}

impl EventKind {
    pub fn as_event_name(&self) -> &str {
        match self {
            Self::ConstructCreated => "construct.created",
            Self::ConstructDestroyed => "construct.destroyed",
            Self::ConstructMutated => "construct.mutated",
            Self::GeometryChanged => "geometry.changed",
            Self::StateChanged => "state.changed",
            Self::SpringSettled => "spring.settled",
            Self::ValueChanged => "change",
            Self::PointerDown => "pointer_down",
            Self::PointerMove => "pointer_move",
            Self::PointerUp => "pointer_up",
            Self::Click => "click",
            Self::DoubleClick => "dblclick",
            Self::ContextMenuRequest => "context_menu",
            Self::HoverEnter => "hover",
            Self::HoverLeave => "hover_leave",
            Self::Focus => "focus",
            Self::Blur => "blur",
            Self::KeyDown => "key",
            Self::KeyUp => "key_up",
            Self::TextInput => "input",
            Self::Wheel => "wheel",
            Self::DragStart => "drag_start",
            Self::DragMove => "drag",
            Self::DragEnd => "drag_end",
            Self::RuntimeBoot => "runtime.boot",
            Self::Tick => "tick",
            Self::ViewportResized => "viewport.resized",
            Self::ThemeChanged => "theme.changed",
            Self::TargetChanged => "target.changed",
            Self::DslRecompiled => "dsl.recompiled",
            Self::DiagnosticEmitted => "diagnostic",
            Self::NavBeforeTransition => "nav.before",
            Self::NavEntered => "nav.enter",
            Self::NavLeft => "nav.leave",
            Self::NavBlocked => "nav.blocked",
            Self::NavHistoryChanged => "nav.history",
            Self::BreadcrumbUpdated => "nav.breadcrumb",
            Self::ContextMenuResolved => "context_menu.resolved",
            Self::CorrelatedRequest(name) => name.as_str(),
            Self::CorrelatedResponse => "correlated.response",
            Self::Custom(name) => name.as_str(),
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name {
            "click" => Self::Click,
            "dblclick" => Self::DoubleClick,
            "context_menu" => Self::ContextMenuRequest,
            "hover" => Self::HoverEnter,
            "hover_leave" => Self::HoverLeave,
            "focus" => Self::Focus,
            "blur" => Self::Blur,
            "key" | "keydown" => Self::KeyDown,
            "keyup" | "key_up" => Self::KeyUp,
            "input" => Self::TextInput,
            "change" => Self::ValueChanged,
            "wheel" => Self::Wheel,
            "drag" => Self::DragMove,
            "tick" => Self::Tick,
            "nav.enter" => Self::NavEntered,
            "nav.leave" => Self::NavLeft,
            "nav.before" => Self::NavBeforeTransition,
            "nav.blocked" => Self::NavBlocked,
            "nav.breadcrumb" => Self::BreadcrumbUpdated,
            other => Self::Custom(String::from(other)),
        }
    }
}

/// Complete non-blocking event envelope carrying navigation enrichment, scope chain & correlation IDs.
#[derive(Debug, Clone)]
pub struct EventEnvelope {
    pub event_id: u64,
    pub correlation_id: Option<CorrelationId>,
    pub causation_id: Option<u64>,
    pub timestamp_tick: u64,
    pub sim_time_s: f64,
    pub kind: EventKind,
    pub target_entity_id: Option<u32>,
    pub target_dom_id: Option<String>,
    pub scope_path: ScopePath,
    pub payload: BTreeMap<String, DslValue>,
    pub nav_enrichment: NavigationEnrichment,
    pub propagation_stopped: bool,
    pub default_prevented: bool,
}

/// Single propagation delivery record logged deterministically for trace & VM verification.
#[derive(Debug, Clone, PartialEq)]
pub struct DeliveryRecord {
    pub event_id: u64,
    pub event_name: String,
    pub phase: PropagationPhase,
    pub scope: ScopeKey,
    pub correlation_token: Option<String>,
    pub viewport_id: String,
    pub breadcrumbs: Vec<String>,
}

/// Scheduled delayed event waiting for `deliver_at_tick`.
#[derive(Debug, Clone)]
struct DelayedEvent {
    deliver_at_tick: u64,
    envelope: EventEnvelope,
}

/// Non-blocking deterministic event queue & audit trace.
#[derive(Debug, Clone)]
pub struct EventBus {
    next_event_id: u64,
    pub current_tick: u64,
    pub sim_time_s: f64,
    queue: VecDeque<EventEnvelope>,
    delayed: Vec<DelayedEvent>,
    pub history: Vec<EventEnvelope>,
    pub deliveries: Vec<DeliveryRecord>,
    pub dropped_backpressure: u64,
    pub total_published: u64,
    pub total_dispatched: u64,
    /// Explicitly tracks that internal dispatch never blocked (`== 0` invariant).
    pub internal_blocking_stalls: u64,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub fn new() -> Self {
        Self {
            next_event_id: 1,
            current_tick: 0,
            sim_time_s: 0.0,
            queue: VecDeque::new(),
            delayed: Vec::new(),
            history: Vec::new(),
            deliveries: Vec::new(),
            dropped_backpressure: 0,
            total_published: 0,
            total_dispatched: 0,
            internal_blocking_stalls: 0,
        }
    }

    #[inline]
    pub fn pending_count(&self) -> usize {
        self.queue.len()
    }

    #[inline]
    pub fn delayed_count(&self) -> usize {
        self.delayed.len()
    }

    /// Publishes an event immediately (non-blocking O(1) push). Returns assigned `event_id`.
    #[allow(clippy::too_many_arguments)]
    pub fn publish(
        &mut self,
        kind: EventKind,
        target_entity_id: Option<u32>,
        target_dom_id: Option<String>,
        scope_path: ScopePath,
        payload: BTreeMap<String, DslValue>,
        nav_enrichment: NavigationEnrichment,
        correlation_id: Option<CorrelationId>,
        causation_id: Option<u64>,
    ) -> u64 {
        let id = self.next_event_id;
        self.next_event_id = self.next_event_id.saturating_add(1);
        self.total_published = self.total_published.saturating_add(1);

        let env = EventEnvelope {
            event_id: id,
            correlation_id,
            causation_id,
            timestamp_tick: self.current_tick,
            sim_time_s: self.sim_time_s,
            kind,
            target_entity_id,
            target_dom_id,
            scope_path,
            payload,
            nav_enrichment,
            propagation_stopped: false,
            default_prevented: false,
        };
        if self.queue.len() >= MAX_EVENT_QUEUE {
            self.dropped_backpressure = self.dropped_backpressure.saturating_add(1);
            let _ = self.queue.pop_front();
        }
        self.queue.push_back(env);
        id
    }

    /// Schedules a non-blocking event to enter the dispatch queue after `delay_ticks` ticks.
    #[allow(clippy::too_many_arguments)]
    pub fn schedule_after_ticks(
        &mut self,
        delay_ticks: u64,
        kind: EventKind,
        target_entity_id: Option<u32>,
        target_dom_id: Option<String>,
        scope_path: ScopePath,
        payload: BTreeMap<String, DslValue>,
        nav_enrichment: NavigationEnrichment,
        correlation_id: Option<CorrelationId>,
        causation_id: Option<u64>,
    ) -> u64 {
        let id = self.next_event_id;
        self.next_event_id = self.next_event_id.saturating_add(1);
        self.total_published = self.total_published.saturating_add(1);
        let deliver_at_tick = self.current_tick.saturating_add(delay_ticks);
        let env = EventEnvelope {
            event_id: id,
            correlation_id,
            causation_id,
            timestamp_tick: deliver_at_tick,
            sim_time_s: self.sim_time_s,
            kind,
            target_entity_id,
            target_dom_id,
            scope_path,
            payload,
            nav_enrichment,
            propagation_stopped: false,
            default_prevented: false,
        };
        if delay_ticks == 0 {
            if self.queue.len() >= MAX_EVENT_QUEUE {
                self.dropped_backpressure = self.dropped_backpressure.saturating_add(1);
                let _ = self.queue.pop_front();
            }
            self.queue.push_back(env);
        } else {
            if self.delayed.len() >= MAX_EVENT_QUEUE {
                self.dropped_backpressure = self.dropped_backpressure.saturating_add(1);
                let _ = self.delayed.remove(0);
            }
            self.delayed.push(DelayedEvent {
                deliver_at_tick,
                envelope: env,
            });
        }
        id
    }

    /// Advances the bus clock and promotes any due delayed events into the non-blocking FIFO queue.
    pub fn advance_tick(&mut self, dt_s: f64) {
        self.current_tick = self.current_tick.saturating_add(1);
        self.sim_time_s += dt_s.max(0.0);
        let now = self.current_tick;
        let mut remaining = Vec::new();
        let mut due = Vec::new();
        for item in self.delayed.drain(..) {
            if item.deliver_at_tick <= now {
                due.push(item.envelope);
            } else {
                remaining.push(item);
            }
        }
        self.delayed = remaining;
        for env in due {
            if self.queue.len() < MAX_EVENT_QUEUE {
                self.queue.push_back(env);
            } else {
                self.dropped_backpressure = self.dropped_backpressure.saturating_add(1);
            }
        }
    }

    /// Pops the next queued event for non-blocking dispatch.
    pub fn pop_next(&mut self) -> Option<EventEnvelope> {
        let env = self.queue.pop_front()?;
        self.total_dispatched = self.total_dispatched.saturating_add(1);
        Some(env)
    }

    /// Records a dispatched envelope in the bounded audit history.
    pub fn record_history(&mut self, env: EventEnvelope) {
        if self.history.len() >= MAX_EVENT_LOG {
            self.history.remove(0);
        }
        self.history.push(env);
    }

    /// Records a scope delivery step during `Capture -> AtTarget -> Bubble` propagation.
    pub fn record_delivery(&mut self, env: &EventEnvelope, phase: PropagationPhase, scope: &ScopeKey) {
        if self.deliveries.len() >= MAX_EVENT_LOG {
            self.deliveries.remove(0);
        }
        self.deliveries.push(DeliveryRecord {
            event_id: env.event_id,
            event_name: String::from(env.kind.as_event_name()),
            phase,
            scope: scope.clone(),
            correlation_token: env.correlation_id.as_ref().map(|c| c.token.clone()),
            viewport_id: env.nav_enrichment.current_viewport_id.clone(),
            breadcrumbs: env
                .nav_enrichment
                .breadcrumbs
                .iter()
                .map(|b| b.label.clone())
                .collect(),
        });
    }
}

// ============================================================================
// Legacy Blocking Envelope Wrapped in Non-Blocking Correlation IDs (FR-DSL-06)
// ============================================================================

/// Status of an in-flight legacy blocking request envelope.
#[derive(Debug, Clone, PartialEq)]
pub enum CorrelationStatus {
    Pending,
    Completed {
        ok: bool,
        payload: BTreeMap<String, DslValue>,
        resolved_tick: u64,
    },
    TimedOut {
        deadline_tick: u64,
    },
    Cancelled,
}

/// Ticket returned to a legacy blocking consumer (keyed by deterministic `CorrelationId`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrelationTicket {
    pub correlation_id: CorrelationId,
    pub request_kind: String,
    pub created_tick: u64,
    pub deadline_tick: u64,
}

/// Internal tracking slot inside `LegacyBlockingBridge`.
#[derive(Debug, Clone)]
pub struct PendingEnvelope {
    pub ticket: CorrelationTicket,
    pub status: CorrelationStatus,
}

/// Hard memory bound on retained correlation envelopes inside [`LegacyBlockingBridge`]
/// (`VUX-STRESS-04` bounded-memory backpressure invariant).
pub const MAX_CORRELATION_ENVELOPES: usize = 4_096;

/// Wraps legacy blocking request-response semantics inside a strictly non-blocking correlation-ID
/// envelope so internal VectorUX execution NEVER blocks and memory stays strictly bounded!
#[derive(Debug, Clone, Default)]
pub struct LegacyBlockingBridge {
    next_corr_seq: u64,
    envelopes: BTreeMap<String, PendingEnvelope>,
    pub total_requests: u64,
    pub total_completed: u64,
    pub total_timed_out: u64,
    pub total_cancelled: u64,
    pub evicted_envelopes: u64,
    pub rejected_overflow: u64,
}

impl LegacyBlockingBridge {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reclaims resolved envelopes first (oldest `created_tick`), then optionally the oldest pending
    /// envelope when `allow_evict_pending` is true, enforcing `envelopes.len() < MAX_CORRELATION_ENVELOPES`.
    fn reclaim_slot_if_full(&mut self, allow_evict_pending: bool) -> bool {
        if self.envelopes.len() < MAX_CORRELATION_ENVELOPES {
            return true;
        }
        // 1. Prefer evicting oldest resolved (Completed / TimedOut / Cancelled) envelope
        let oldest_resolved = self
            .envelopes
            .iter()
            .filter(|(_, e)| !matches!(e.status, CorrelationStatus::Pending))
            .min_by_key(|(k, e)| (e.ticket.created_tick, *k))
            .map(|(k, _)| k.clone());
        if let Some(key) = oldest_resolved {
            self.envelopes.remove(&key);
            self.evicted_envelopes = self.evicted_envelopes.saturating_add(1);
            return true;
        }
        if !allow_evict_pending {
            self.rejected_overflow = self.rejected_overflow.saturating_add(1);
            return false;
        }
        // 2. Fallback: evict oldest pending envelope so memory remains strictly O(MAX_CORRELATION_ENVELOPES)
        if let Some(key) = self
            .envelopes
            .iter()
            .min_by_key(|(k, e)| (e.ticket.created_tick, *k))
            .map(|(k, _)| k.clone())
        {
            self.envelopes.remove(&key);
            self.evicted_envelopes = self.evicted_envelopes.saturating_add(1);
            return true;
        }
        false
    }

    /// Submits a legacy blocking request into a non-blocking correlation envelope.
    /// Caller publishes the returned `CorrelationId` onto `EventBus` without blocking!
    pub fn open_envelope(
        &mut self,
        request_kind: impl Into<String>,
        current_tick: u64,
        timeout_ticks: u64,
    ) -> CorrelationTicket {
        let _ = self.reclaim_slot_if_full(true);
        self.next_corr_seq = self.next_corr_seq.saturating_add(1);
        self.total_requests = self.total_requests.saturating_add(1);
        let req_kind = request_kind.into();
        let cid = CorrelationId::mint(self.next_corr_seq, &req_kind, current_tick);
        let ticket = CorrelationTicket {
            correlation_id: cid.clone(),
            request_kind: req_kind,
            created_tick: current_tick,
            deadline_tick: current_tick.saturating_add(timeout_ticks.max(1)),
        };
        self.envelopes.insert(
            cid.token.clone(),
            PendingEnvelope {
                ticket: ticket.clone(),
                status: CorrelationStatus::Pending,
            },
        );
        ticket
    }

    /// Strict backpressure variant: returns `None` (incrementing `rejected_overflow`) if all
    /// `MAX_CORRELATION_ENVELOPES` slots are currently active (`Pending`).
    pub fn try_open_envelope(
        &mut self,
        request_kind: impl Into<String>,
        current_tick: u64,
        timeout_ticks: u64,
    ) -> Option<CorrelationTicket> {
        if !self.reclaim_slot_if_full(false) {
            return None;
        }
        Some(self.open_envelope(request_kind, current_tick, timeout_ticks))
    }

    /// Total retained envelopes (bounded strictly by [`MAX_CORRELATION_ENVELOPES`]).
    pub fn retained_count(&self) -> usize {
        self.envelopes.len()
    }

    /// Resolves a pending correlation envelope non-blockingly when `EventKind::CorrelatedResponse` arrives.
    pub fn complete_envelope(
        &mut self,
        correlation_token: &str,
        ok: bool,
        payload: BTreeMap<String, DslValue>,
        current_tick: u64,
    ) -> bool {
        if let Some(env) = self.envelopes.get_mut(correlation_token)
            && matches!(env.status, CorrelationStatus::Pending) {
                env.status = CorrelationStatus::Completed {
                    ok,
                    payload,
                    resolved_tick: current_tick,
                };
                self.total_completed = self.total_completed.saturating_add(1);
                return true;
            }
        false
    }

    /// Cancels an in-flight correlation envelope cleanly.
    pub fn cancel_envelope(&mut self, correlation_token: &str) -> bool {
        if let Some(env) = self.envelopes.get_mut(correlation_token)
            && matches!(env.status, CorrelationStatus::Pending) {
                env.status = CorrelationStatus::Cancelled;
                self.total_cancelled = self.total_cancelled.saturating_add(1);
                return true;
            }
        false
    }

    /// Expires any pending envelopes whose deterministic `deadline_tick <= current_tick`.
    pub fn expire_deadlines(&mut self, current_tick: u64) -> Vec<CorrelationId> {
        let mut expired = Vec::new();
        for env in self.envelopes.values_mut() {
            if matches!(env.status, CorrelationStatus::Pending)
                && current_tick >= env.ticket.deadline_tick
            {
                env.status = CorrelationStatus::TimedOut {
                    deadline_tick: env.ticket.deadline_tick,
                };
                self.total_timed_out = self.total_timed_out.saturating_add(1);
                expired.push(env.ticket.correlation_id.clone());
            }
        }
        expired
    }

    /// Non-blocking poll for the exact status of a correlation ticket.
    pub fn poll(&self, correlation_token: &str) -> Option<&CorrelationStatus> {
        self.envelopes.get(correlation_token).map(|e| &e.status)
    }

    /// Number of currently pending in-flight correlated requests.
    pub fn in_flight_count(&self) -> usize {
        self.envelopes
            .values()
            .filter(|e| matches!(e.status, CorrelationStatus::Pending))
            .count()
    }
}
