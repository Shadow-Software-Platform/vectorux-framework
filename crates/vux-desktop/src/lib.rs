//! `vux-desktop` — Pure-Vector Linux Desktop Environment & Compositor for VectorUX OS.
//!
//! Architectural guarantees (DIR-01, DIR-02, DIR-05):
//! - `#![forbid(unsafe_code)]` unconditionally.
//! - Zero third-party dependencies (`std` + workspace `vux-*` crates only).
//! - Zero OS bitmap fonts, zero X11/Wayland/GTK/Qt/FreeType/Cairo/Skia, zero raster assets,
//!   and zero hardware Z-buffer (`z_buffer_bytes == 0`).
//! - Renders directly to Linux `/dev/fb0` (via safe `std::fs::File` seek+write), serial/VT
//!   Braille TTY (`BrailleTtyBackend`), or deterministic headless PNG/RGBA8 (`RgbRasterBackend`).

#![forbid(unsafe_code)]

pub mod fbdev;
pub mod scene;
pub mod wm;

pub use fbdev::{FbInfo, InputEvent, LinuxFbDevice, SystemTelemetry, read_system_telemetry};
pub use scene::{DesktopFrame, render_desktop_braille, render_desktop_png, render_desktop_rgba8};
pub use wm::{
    AppKind, DesktopEvent, DesktopState, VectorWindow, WindowId, WorkspaceId,
};
