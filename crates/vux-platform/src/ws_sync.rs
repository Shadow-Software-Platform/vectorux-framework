//! Multiplayer WebSocket Sync Relay & Schema `v1 -> v2` Negotiation (`VUX-SPEC-12` P5.1/P5.2).
//!
//! Enforces:
//! - Strict `HELLO { client_schema }` negotiation rejecting outdated `v1` clients against
//!   `min_supported_schema: 2` with `ERR_SCHEMA_MISMATCH` and `0` partial mutations.
//! - Monotonic sequenced operation history enabling offline disconnect/reconnect delta replay.
//! - Per-op RBAC authorization (`Viewer` and `Agent` denied direct raw LWW mutations).

use serde::{Deserialize, Serialize};

use crate::PlatformError;
use crate::lww_state::{HlcStamp, LwwDocument, SyncOp};
use crate::project_store::PROJECT_SCHEMA_VERSION;
use crate::rbac::{Permission, Role, authorize};

/// Wire envelope exchanged over `/ws/sync` (JSON inside RFC 6455 text frames).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SyncWireMsg {
    Hello {
        client_schema: u16,
        actor_id: String,
        last_seen_seq: u64,
    },
    HelloAck {
        server_schema: u16,
        min_supported_schema: u16,
        head_seq: u64,
        graph_sha256: String,
        replay_ops: Vec<SequencedOp>,
    },
    PushOp {
        op: SyncOp,
    },
    OpAck {
        seq: u64,
        applied: bool,
        graph_sha256: String,
        op: SyncOp,
    },
    PullSince {
        last_seen_seq: u64,
    },
    ReplayBatch {
        head_seq: u64,
        graph_sha256: String,
        ops: Vec<SequencedOp>,
    },
    UndoRequest {
        actor_id: String,
        stamp: HlcStamp,
    },
    Error {
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SequencedOp {
    pub seq: u64,
    pub op: SyncOp,
}

/// Single-writer-per-project multiplayer sync coordinator.
#[derive(Debug, Clone)]
pub struct SyncRelayHub {
    screen_id: String,
    min_supported_schema: u16,
    doc: LwwDocument,
    next_seq: u64,
    history: Vec<SequencedOp>,
}

impl SyncRelayHub {
    pub fn new(screen_id: impl Into<String>, min_supported_schema: u16) -> Self {
        Self {
            screen_id: screen_id.into(),
            min_supported_schema,
            doc: LwwDocument::new(),
            next_seq: 0,
            history: Vec::new(),
        }
    }

    pub fn min_supported_schema(&self) -> u16 {
        self.min_supported_schema
    }

    pub fn head_seq(&self) -> u64 {
        self.next_seq
    }

    pub fn document(&self) -> &LwwDocument {
        &self.doc
    }

    pub fn screen_graph_sha256(&self) -> Result<String, PlatformError> {
        self.doc.screen_graph_sha256(&self.screen_id)
    }

    /// Handles a client `HELLO` handshake, rejecting `client_schema < min_supported_schema`
    /// with `ERR_SCHEMA_MISMATCH` and `0` mutations.
    pub fn handle_hello(
        &self,
        client_schema: u16,
        _actor_id: &str,
        last_seen_seq: u64,
    ) -> SyncWireMsg {
        if client_schema < self.min_supported_schema {
            return SyncWireMsg::Error {
                code: String::from("ERR_SCHEMA_MISMATCH"),
                message: format!(
                    "client_schema v{client_schema} < min_supported_schema v{}",
                    self.min_supported_schema
                ),
            };
        }
        let replay_ops: Vec<SequencedOp> = self
            .history
            .iter()
            .filter(|item| item.seq > last_seen_seq)
            .cloned()
            .collect();
        let sha = self.screen_graph_sha256().unwrap_or_default();
        SyncWireMsg::HelloAck {
            server_schema: PROJECT_SCHEMA_VERSION,
            min_supported_schema: self.min_supported_schema,
            head_seq: self.next_seq,
            graph_sha256: sha,
            replay_ops,
        }
    }

    /// Validates RBAC, applies one `SyncOp` to the canonical document, and records it in sequence order.
    pub fn submit_op(&mut self, role: Role, op: SyncOp) -> Result<SyncWireMsg, PlatformError> {
        authorize(role, Permission::SyncWebSocketWrite)?;
        let applied = self.doc.apply_op(&op)?;
        if applied {
            self.next_seq = self.next_seq.saturating_add(1);
            self.history.push(SequencedOp {
                seq: self.next_seq,
                op: op.clone(),
            });
        }
        let sha = self.screen_graph_sha256()?;
        Ok(SyncWireMsg::OpAck {
            seq: self.next_seq,
            applied,
            graph_sha256: sha,
            op,
        })
    }

    /// Executes per-user inverse-delta undo on the relay hub and appends the compensating op to history.
    pub fn submit_undo(
        &mut self,
        role: Role,
        actor_id: &str,
        stamp: HlcStamp,
    ) -> Result<Option<SyncWireMsg>, PlatformError> {
        authorize(role, Permission::SyncWebSocketWrite)?;
        let Some(comp) = self.doc.undo_actor(actor_id, stamp)? else {
            return Ok(None);
        };
        self.next_seq = self.next_seq.saturating_add(1);
        self.history.push(SequencedOp {
            seq: self.next_seq,
            op: comp.clone(),
        });
        let sha = self.screen_graph_sha256()?;
        Ok(Some(SyncWireMsg::OpAck {
            seq: self.next_seq,
            applied: true,
            graph_sha256: sha,
            op: comp,
        }))
    }

    /// Returns all sequenced operations strictly after `last_seen_seq` for offline reconnect replay.
    pub fn pull_since(&self, last_seen_seq: u64) -> SyncWireMsg {
        let ops: Vec<SequencedOp> = self
            .history
            .iter()
            .filter(|item| item.seq > last_seen_seq)
            .cloned()
            .collect();
        let sha = self.screen_graph_sha256().unwrap_or_default();
        SyncWireMsg::ReplayBatch {
            head_seq: self.next_seq,
            graph_sha256: sha,
            ops,
        }
    }
}
