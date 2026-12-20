//! `vux-web` — Domain 1: Native VectorUX Web Replacement (`VUX-SPEC-11`, R3.1).
//!
//! Provides Bootstrap-class 8-column responsive grid builders, constraint-validated forms,
//! conditional multi-step wizards, and a pure-vector responsive workbench application,
//! delegating all layout solving, validation, navigation, motion gating, and semantic audits
//! directly to `vux-semantic`.

#![forbid(unsafe_code)]

pub mod app;
pub mod forms;
pub mod grid;

pub use app::{WebMsg, WebReplacementApp, WizardUndoStep};
pub use forms::{WebWizardController, build_web_wizard_form};
pub use grid::{WebBreakpoint, WebColumn, WebContainer, WebContainerKind, WebRow};
