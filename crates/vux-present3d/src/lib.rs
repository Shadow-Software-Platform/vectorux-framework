//! `vux-present3d` — Domain 3: Sequenced 3D Multidimensional Graph Presentation Authoring
//! & Cinematic Playback Engine (`VUX-SPEC-11` §4.3, Rubric E).
//!
//! Architectural guarantees:
//! - `#![forbid(unsafe_code)]` unconditionally.
//! - Zero third-party dependencies in `Cargo.toml` and zero sibling domain imports
//!   (`vux-web` / `vux-viz3d`).
//! - Delegates graph topology (`SpatialGraph`, `PresentronSlideGraph`), navigation, undo/redo,
//!   command palette, focus traps, camera choreography, perceptual diffumination/parallax,
//!   and embedded 3D dataviz/forms directly to `vux-semantic`.
//! - `0 B` hardware Z-buffer pure-vector rendering + full `RenderMode::Wireframe` X-ray.

#![forbid(unsafe_code)]

pub mod app;
pub mod choreography;
pub mod graph;
pub mod playback;

pub use app::{InspectorTab, Present3dApp, Present3dMsg};
pub use choreography::PresentationChoreographer;
pub use graph::{
    AuthorCommand, EmbeddedSceneKind, NodePayload, PresentationDeckGraph, PresentationNode,
    build_embedded_3d_scene, graph_coord_index, verify_presentation_graph,
};
pub use playback::{
    StageRenderParams, pick_minimap_node, pick_stage_node, render_minimap_commands,
    render_presentation_stage,
};
