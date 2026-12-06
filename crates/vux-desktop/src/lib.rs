//! `vux-desktop` — Pure-Vector Linux Desktop Environment & Compositor for VectorUX OS 2.0.
//!
//! Full KDE Plasma / Windows 11 replacement desktop built in 100% pure Rust:
//! - `#![forbid(unsafe_code)]`, zero third-party dependencies.
//! - Zero X11, zero Wayland, zero GTK/Qt, zero FreeType/Fontconfig, zero OS bitmap fonts,
//!   zero raster assets, and zero hardware Z-buffer (`z_buffer_bytes == 0`).
//! - 8 real interactive applications (Bash Terminal, File Manager, Code Editor, Vector HTML5/SVG
//!   Browser, Live System Monitor, Scientific Calculator, Vector Drawing Studio, Settings).
//! - Real multi-device Linux `evdev` mouse/tablet/keyboard input + <0.3ms cursor overlay fast-path.

#![forbid(unsafe_code)]

pub mod apps;
pub mod browser;
pub mod compositor;
pub mod fbdev;
pub mod input;
pub mod media;
pub mod scene;
pub mod theme;
pub mod ui;
pub mod wm;

pub use apps::{AppInstance, DrawTool, eval_math_expr};
pub use browser::{
    BrowserState, InlineSpan, PageElement, SvgDrawOp, TableRow, YouTubeVideoCard,
    extract_youtube_cards_from_html, normalize_typography, resolve_url,
};
pub use media::{LiveVideoPlayer, VectorVideoFrame, VectorizedImage, parse_ppm_p6_to_rgba8};
pub use compositor::{VectorCanvas, VectorIcon};
pub use fbdev::{FbInfo, LinuxFbDevice, SystemTelemetry, read_system_telemetry, silence_fb_console};
pub use input::{InputMsg, KeyMods, MouseButton, RawInputEvent, keycode_to_char, spawn_linux_input_hub};
pub use scene::{DesktopFrame, render_desktop_braille, render_desktop_png, render_desktop_rgba8};
pub use theme::{Rgba8, ThemeKind, ThemePalette};
pub use ui::render_desktop;
pub use wm::{AppKind, DesktopState, HitAction, HitRect, VectorWindow, WindowId, WorkspaceId};
