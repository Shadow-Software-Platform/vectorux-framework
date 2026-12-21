//! 4-Role SaaS Role-Based Access Control (`VUX-SPEC-12` Phase `P5.2`, `R-08`).
//!
//! Enforces strict least privilege across `Owner`, `Editor`, `Viewer`, and `Agent`:
//! - `Viewer`: read-only across all project, file, and bundle endpoints (`403` on any mutation).
//! - `Agent`: strictly restricted to `GenUiVerificationGate`-verified A2UI/AG-UI endpoints;
//!   cannot invoke direct `DELETE /api/projects/:id`, un-gated raw SoR writes, or raw file overwrites.

use serde::{Deserialize, Serialize};

use crate::PlatformError;

/// Canonical 4-role RBAC principal model (`VUX-SPEC-12` §3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Editor,
    Viewer,
    Agent,
}

impl Role {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Editor => "editor",
            Self::Viewer => "viewer",
            Self::Agent => "agent",
        }
    }
}

/// Fine-grained platform action checked on every authenticated SaaS route and WS frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    ReadProject,
    WriteProjectFile,
    WriteScreenSurfaceRaw,
    ApplyVerifiedGenUi,
    ExportBundle,
    ImportBundle,
    DeleteProject,
    SyncWebSocketRead,
    SyncWebSocketWrite,
    ManageKeys,
}

impl Permission {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadProject => "project:read",
            Self::WriteProjectFile => "project:file:write",
            Self::WriteScreenSurfaceRaw => "surface:raw:write",
            Self::ApplyVerifiedGenUi => "surface:genui:apply_verified",
            Self::ExportBundle => "bundle:export",
            Self::ImportBundle => "bundle:import",
            Self::DeleteProject => "project:delete",
            Self::SyncWebSocketRead => "sync:ws:read",
            Self::SyncWebSocketWrite => "sync:ws:write",
            Self::ManageKeys => "keys:manage",
        }
    }
}

/// Returns `true` iff `role` holds `permission` under `VUX-SPEC-12` RBAC invariants.
#[must_use]
pub const fn is_permitted(role: Role, permission: Permission) -> bool {
    match (role, permission) {
        // Owner: full project control.
        (Role::Owner, _) => true,

        // Editor: read/write files, raw surfaces, GenUI, bundles, and WS sync; cannot delete project or manage keys.
        (
            Role::Editor,
            Permission::ReadProject
            | Permission::WriteProjectFile
            | Permission::WriteScreenSurfaceRaw
            | Permission::ApplyVerifiedGenUi
            | Permission::ExportBundle
            | Permission::ImportBundle
            | Permission::SyncWebSocketRead
            | Permission::SyncWebSocketWrite,
        ) => true,
        (Role::Editor, Permission::DeleteProject | Permission::ManageKeys) => false,

        // Viewer: strictly read-only.
        (
            Role::Viewer,
            Permission::ReadProject | Permission::ExportBundle | Permission::SyncWebSocketRead,
        ) => true,
        (Role::Viewer, _) => false,

        // Agent: read + GenUiVerificationGate-enforced surface submissions ONLY (R-08).
        (
            Role::Agent,
            Permission::ReadProject
            | Permission::ApplyVerifiedGenUi
            | Permission::SyncWebSocketRead,
        ) => true,
        (Role::Agent, _) => false,
    }
}

/// Enforces RBAC permission, returning `PlatformError::Forbidden` (`403`) on denial.
pub fn authorize(role: Role, permission: Permission) -> Result<(), PlatformError> {
    if is_permitted(role, permission) {
        Ok(())
    } else {
        Err(PlatformError::Forbidden(format!(
            "RBAC denied: role '{}' lacks permission '{}'",
            role.as_str(),
            permission.as_str()
        )))
    }
}
