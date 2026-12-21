//! Multi-Hardware Live Simulator & Embedded Code Exporter (`VUX-SPEC-07` Epic E15).
//!
//! Executes the real VectorUX analytical rendering backends (`Mono1BitBackend`, `BrailleTtyBackend`,
//! `PlotterHpglBackend`, `RgbRasterBackend`, `SvgPathBackend`, `Webgl2SdfBackend`) across **13
//! physical and spatial hardware targets**, from **Flipper Zero (`128x64` 1-bit Class 1A minimum)**
//! up to **VectorUX OS Linux (`/dev/fb0`)**, **Windows 11 Fluent 2**, **Web HTML5/WASM32**,
//! **Android Material 3**, **iOS HIG**, **visionOS AR**, **OpenXR VR**, **Star Trek LCARS**,
//! **Circular Smartwatch**, **E-Ink Slate**, **Braille TTY (Class 0)**, and **HPGL-2 Pen Plotter**.
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` + `f64`, `#![forbid(unsafe_code)]`, strictly zero third-party crates.
//! - Every rendered hardware simulation enforces `z_buffer_bytes == 0` (`DIR-01`).
//! - Deterministic RGBA8/PNG preview & native target artifact outputs with bit-exact SHA-256.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write as _;

use vux_font::NyquistStatus;
use vux_math::{ConformanceTier, DisplayClass, Viewport, VuxError, sha256};

use crate::backend::{DisplayBackend, RenderInput};
use crate::braille_tty::BrailleTtyBackend;
use crate::mono_1bit::Mono1BitBackend;
use crate::plotter_hpgl::PlotterHpglBackend;
use crate::png_encoder::encode_rgba8_png;
use crate::rgb_raster::RgbRasterBackend;
use crate::screen_sor::{ProjectionResult, RuntimeTarget, VuxScreenGraph, project_screen};

/// Schema identifier for machine-readable multi-hardware simulator receipts.
pub const HARDWARE_SIM_SCHEMA_VERSION: &str = "vux-hardware-sim/1.0";

// ============================================================================
// 1. 13 Hardware Profiles (Flipper Zero Minimum -> Desktop / XR / Industrial)
// ============================================================================

/// Strongly typed identifier for all 13 supported simulated hardware profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HardwareProfileId {
    FlipperZero,
    VectorUxLinux,
    WindowsDesktop,
    WebBrowser,
    AndroidPhone,
    IosIphone,
    VisionOsAr,
    OpenXrVr,
    LcarsConsole,
    WearableWatch,
    EinkSlate,
    BrailleTty,
    HpglPlotter,
}

impl HardwareProfileId {
    pub const ALL: [Self; 13] = [
        Self::FlipperZero,
        Self::VectorUxLinux,
        Self::WindowsDesktop,
        Self::WebBrowser,
        Self::AndroidPhone,
        Self::IosIphone,
        Self::VisionOsAr,
        Self::OpenXrVr,
        Self::LcarsConsole,
        Self::WearableWatch,
        Self::EinkSlate,
        Self::BrailleTty,
        Self::HpglPlotter,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FlipperZero => "flipper-zero",
            Self::VectorUxLinux => "vectorux-linux",
            Self::WindowsDesktop => "windows-desktop",
            Self::WebBrowser => "web-browser",
            Self::AndroidPhone => "android-phone",
            Self::IosIphone => "ios-iphone",
            Self::VisionOsAr => "visionos-ar",
            Self::OpenXrVr => "openxr-vr",
            Self::LcarsConsole => "lcars-console",
            Self::WearableWatch => "wearable-watch",
            Self::EinkSlate => "eink-slate",
            Self::BrailleTty => "braille-tty",
            Self::HpglPlotter => "hpgl-plotter",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "flipper" | "flipper-zero" | "flipper_zero" | "f0" => Some(Self::FlipperZero),
            "linux" | "vux-linux" | "vectorux-linux" | "vectorux_linux" | "fbdev" => {
                Some(Self::VectorUxLinux)
            }
            "win" | "windows" | "windows-desktop" | "windows_desktop" | "win11" => {
                Some(Self::WindowsDesktop)
            }
            "web" | "browser" | "web-browser" | "web_browser" | "html5" => Some(Self::WebBrowser),
            "android" | "android-phone" | "android_phone" | "m3" => Some(Self::AndroidPhone),
            "ios" | "iphone" | "ios-iphone" | "ios_iphone" => Some(Self::IosIphone),
            "ar" | "visionos" | "visionos-ar" | "visionos_ar" => Some(Self::VisionOsAr),
            "vr" | "openxr" | "openxr-vr" | "openxr_vr" | "quest" => Some(Self::OpenXrVr),
            "lcars" | "lcars-console" | "lcars_console" => Some(Self::LcarsConsole),
            "watch" | "wearable" | "wearable-watch" | "wearable_watch" => Some(Self::WearableWatch),
            "eink" | "e-ink" | "eink-slate" | "eink_slate" => Some(Self::EinkSlate),
            "braille" | "tty" | "braille-tty" | "braille_tty" => Some(Self::BrailleTty),
            "plotter" | "hpgl" | "hpgl-plotter" | "hpgl_plotter" => Some(Self::HpglPlotter),
            _ => None,
        }
    }

    pub const fn profile(self) -> &'static HardwareProfile {
        match self {
            Self::FlipperZero => &HARDWARE_PROFILES[0],
            Self::VectorUxLinux => &HARDWARE_PROFILES[1],
            Self::WindowsDesktop => &HARDWARE_PROFILES[2],
            Self::WebBrowser => &HARDWARE_PROFILES[3],
            Self::AndroidPhone => &HARDWARE_PROFILES[4],
            Self::IosIphone => &HARDWARE_PROFILES[5],
            Self::VisionOsAr => &HARDWARE_PROFILES[6],
            Self::OpenXrVr => &HARDWARE_PROFILES[7],
            Self::LcarsConsole => &HARDWARE_PROFILES[8],
            Self::WearableWatch => &HARDWARE_PROFILES[9],
            Self::EinkSlate => &HARDWARE_PROFILES[10],
            Self::BrailleTty => &HARDWARE_PROFILES[11],
            Self::HpglPlotter => &HARDWARE_PROFILES[12],
        }
    }
}

/// Complete physical and software specification of a simulated hardware device.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HardwareProfile {
    pub id: HardwareProfileId,
    pub slug: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub display_class: DisplayClass,
    pub runtime_target: RuntimeTarget,
    pub native_w: u32,
    pub native_h: u32,
    pub preview_w: u32,
    pub preview_h: u32,
    pub bit_depth: u8,
    pub refresh_hz: u32,
    pub flash_budget_bytes: u32,
    pub vram_bytes: u32,
    pub min_touch_target_px: u32,
    pub chassis_mesh: &'static str,
    pub shader_preset: &'static str,
    pub input_model: &'static str,
    pub hardware_notes: &'static str,
}

pub const HARDWARE_PROFILES: &[HardwareProfile] = &[
    HardwareProfile {
        id: HardwareProfileId::FlipperZero,
        slug: "flipper-zero",
        name: "Flipper Zero (Minimum Baseline — 128x64 1-Bit ST7567)",
        category: "Embedded Minimum",
        display_class: DisplayClass::Class1AMono1Bit,
        runtime_target: RuntimeTarget::PhysicalOled,
        native_w: 128,
        native_h: 64,
        preview_w: 512,
        preview_h: 256,
        bit_depth: 1,
        refresh_hz: 30,
        flash_budget_bytes: 32_768,
        vram_bytes: 1_024,
        min_touch_target_px: 12,
        chassis_mesh: "vux_prim_flipper_chassis",
        shader_preset: "M_VuxMaster_FlipperLCD",
        input_model: "5-Way D-Pad (Up/Down/Left/Right) + OK + Back",
        hardware_notes: "STM32WB55 Cortex-M4F / ARMv6-M Class 1A floor: Q16.16 zero-float, 1,024 B 1-bit VRAM, orange #FF8C00 LED backlight.",
    },
    HardwareProfile {
        id: HardwareProfileId::VectorUxLinux,
        slug: "vectorux-linux",
        name: "VectorUX OS Aurora Linux (/dev/fb0 Pure-Vector)",
        category: "Linux OS",
        display_class: DisplayClass::Class1BRgbRaster,
        runtime_target: RuntimeTarget::GamingHud,
        native_w: 1280,
        native_h: 800,
        preview_w: 640,
        preview_h: 400,
        bit_depth: 32,
        refresh_hz: 60,
        flash_budget_bytes: 16_777_216,
        vram_bytes: 4_096_000,
        min_touch_target_px: 28,
        chassis_mesh: "vux_prim_monitor_chassis",
        shader_preset: "M_VuxMaster_PBR",
        input_model: "Linux evdev Mouse + Keyboard + F2 Wireframe X-Ray",
        hardware_notes: "Direct /dev/fb0 zero-Xorg/Wayland/FreeType compositor (ADR-16): 0 B hardware Z-buffer, diff-blit scanline presentation.",
    },
    HardwareProfile {
        id: HardwareProfileId::WindowsDesktop,
        slug: "windows-desktop",
        name: "Windows 11 Desktop (Fluent 2 / DirectX SDF)",
        category: "Desktop OS",
        display_class: DisplayClass::Class3GpuSdf,
        runtime_target: RuntimeTarget::GamingHud,
        native_w: 1440,
        native_h: 900,
        preview_w: 640,
        preview_h: 400,
        bit_depth: 32,
        refresh_hz: 120,
        flash_budget_bytes: 67_108_864,
        vram_bytes: 5_184_000,
        min_touch_target_px: 32,
        chassis_mesh: "vux_prim_monitor_chassis",
        shader_preset: "M_VuxMaster_Glass",
        input_model: "Mouse + Keyboard Tab/Shift+Tab + DPI Scaling",
        hardware_notes: "Win32 / DirectX GPU SDF presentation with Fluent 2 Mica elevation & WCAG AA/AAA focus traversal.",
    },
    HardwareProfile {
        id: HardwareProfileId::WebBrowser,
        slug: "web-browser",
        name: "Web Browser (W3C HTML5 / Zero-Import WASM32 + WebGL2)",
        category: "Web",
        display_class: DisplayClass::Class2Vector,
        runtime_target: RuntimeTarget::GamingHud,
        native_w: 1280,
        native_h: 720,
        preview_w: 640,
        preview_h: 360,
        bit_depth: 32,
        refresh_hz: 60,
        flash_budget_bytes: 4_194_304,
        vram_bytes: 3_686_400,
        min_touch_target_px: 24,
        chassis_mesh: "vux_prim_monitor_chassis",
        shader_preset: "M_VuxMaster_PBR",
        input_model: "Pointer + Keyboard + WAI-ARIA 1.2 Screen Reader Tree",
        hardware_notes: "0 WASM host imports, 0 DOM UI chrome, 0 SVG <text>, 0 banned Canvas2D tokens (DIR-01/DIR-05).",
    },
    HardwareProfile {
        id: HardwareProfileId::AndroidPhone,
        slug: "android-phone",
        name: "Android Mobile (Material 3 · 412x915 dp)",
        category: "Mobile",
        display_class: DisplayClass::Class3GpuSdf,
        runtime_target: RuntimeTarget::GamingHud,
        native_w: 412,
        native_h: 915,
        preview_w: 288,
        preview_h: 640,
        bit_depth: 32,
        refresh_hz: 120,
        flash_budget_bytes: 33_554_432,
        vram_bytes: 1_507_920,
        min_touch_target_px: 48,
        chassis_mesh: "vux_prim_smartphone_chassis",
        shader_preset: "M_VuxMaster_PBR",
        input_model: "Multi-Touch (48dp Target Audit) + Back Gesture",
        hardware_notes: "Material Design 3 touch ergonomics, dynamic OKLCH tonal surfaces, punch-hole & bottom gesture safe areas.",
    },
    HardwareProfile {
        id: HardwareProfileId::IosIphone,
        slug: "ios-iphone",
        name: "Apple iPhone (iOS HIG Liquid Glass · 393x852 pt)",
        category: "Mobile",
        display_class: DisplayClass::Class3GpuSdf,
        runtime_target: RuntimeTarget::GamingHud,
        native_w: 393,
        native_h: 852,
        preview_w: 288,
        preview_h: 624,
        bit_depth: 32,
        refresh_hz: 120,
        flash_budget_bytes: 33_554_432,
        vram_bytes: 1_339_344,
        min_touch_target_px: 44,
        chassis_mesh: "vux_prim_smartphone_chassis",
        shader_preset: "M_VuxMaster_Glass",
        input_model: "Multi-Touch (44pt Target Audit) + Dynamic Island",
        hardware_notes: "Apple iOS HIG safe-area geometry, Dynamic Island cutout avoidance, and Liquid Glass vibrancy layers.",
    },
    HardwareProfile {
        id: HardwareProfileId::VisionOsAr,
        slug: "visionos-ar",
        name: "Apple visionOS / Optical AR Glasses (Spatial Passthrough)",
        category: "Augmented Reality",
        display_class: DisplayClass::Class3GpuSdf,
        runtime_target: RuntimeTarget::GamingHud,
        native_w: 1280,
        native_h: 720,
        preview_w: 640,
        preview_h: 360,
        bit_depth: 32,
        refresh_hz: 90,
        flash_budget_bytes: 67_108_864,
        vram_bytes: 3_686_400,
        min_touch_target_px: 60,
        chassis_mesh: "vux_prim_curved_visor",
        shader_preset: "M_VuxMaster_Glass",
        input_model: "Eye-Gaze + Finger Pinch (60pt Spatial Audit)",
        hardware_notes: "Spatial glass luminance check (additive optical waveguide visibility) + ergonomic 1.5m depth plane.",
    },
    HardwareProfile {
        id: HardwareProfileId::OpenXrVr,
        slug: "openxr-vr",
        name: "OpenXR / Meta Horizon VR Headset (Curved 3D Spatial)",
        category: "Virtual Reality",
        display_class: DisplayClass::Class3GpuSdf,
        runtime_target: RuntimeTarget::GamingHud,
        native_w: 1280,
        native_h: 720,
        preview_w: 640,
        preview_h: 360,
        bit_depth: 32,
        refresh_hz: 90,
        flash_budget_bytes: 67_108_864,
        vram_bytes: 3_686_400,
        min_touch_target_px: 60,
        chassis_mesh: "vux_prim_curved_visor",
        shader_preset: "M_VuxMaster_Hologram",
        input_model: "6-DoF Controllers + Laser Ray + Hand Poke",
        hardware_notes: "Curved +-30 deg comfort FOV, RenderBsp3D strict zero-Z-buffer stereo depth occlusion (0 inversions).",
    },
    HardwareProfile {
        id: HardwareProfileId::LcarsConsole,
        slug: "lcars-console",
        name: "LCARS Starship Bridge Console (Dedicated Touch Deck)",
        category: "Sci-Fi / Mission Control",
        display_class: DisplayClass::Class3GpuSdf,
        runtime_target: RuntimeTarget::GamingHud,
        native_w: 1280,
        native_h: 720,
        preview_w: 640,
        preview_h: 360,
        bit_depth: 32,
        refresh_hz: 60,
        flash_budget_bytes: 16_777_216,
        vram_bytes: 3_686_400,
        min_touch_target_px: 44,
        chassis_mesh: "vux_prim_lcars_elbow",
        shader_preset: "M_VuxMaster_LCARS",
        input_model: "Capacitive Multi-Touch + Alert State Override (Nominal/RedAlert)",
        hardware_notes: "Full-bleed zero-chrome Okuda console with tactile swept-elbow routing and real-time Red Alert transition.",
    },
    HardwareProfile {
        id: HardwareProfileId::WearableWatch,
        slug: "wearable-watch",
        name: "Smartwatch Circular OLED (watchOS / Wear OS · 416x416)",
        category: "Wearable",
        display_class: DisplayClass::Class1BRgbRaster,
        runtime_target: RuntimeTarget::GamingHud,
        native_w: 416,
        native_h: 416,
        preview_w: 384,
        preview_h: 384,
        bit_depth: 32,
        refresh_hz: 60,
        flash_budget_bytes: 8_388_608,
        vram_bytes: 692_224,
        min_touch_target_px: 44,
        chassis_mesh: "vux_prim_torus_dial",
        shader_preset: "M_VuxMaster_PBR",
        input_model: "Touch + Digital Rotary Crown Scroll",
        hardware_notes: "Circular OLED aperture mask clipping corners outside radius R = W/2 with glanceable complication checks.",
    },
    HardwareProfile {
        id: HardwareProfileId::EinkSlate,
        slug: "eink-slate",
        name: "E-Ink Reader / Slate (4-Bit 16-Level Grayscale · 800x600)",
        category: "Low-Power Paper",
        display_class: DisplayClass::Class1BRgbRaster,
        runtime_target: RuntimeTarget::GamingHud,
        native_w: 800,
        native_h: 600,
        preview_w: 512,
        preview_h: 384,
        bit_depth: 4,
        refresh_hz: 15,
        flash_budget_bytes: 4_194_304,
        vram_bytes: 240_000,
        min_touch_target_px: 36,
        chassis_mesh: "vux_prim_beveled_panel",
        shader_preset: "M_VuxMaster_PBR",
        input_model: "Stylus / Capacitive Touch + Partial Refresh",
        hardware_notes: "Deterministic 4-bit (16-level) electrophoretic luminance quantization on warm paper substrate.",
    },
    HardwareProfile {
        id: HardwareProfileId::BrailleTty,
        slug: "braille-tty",
        name: "Class 0 Braille / Serial TTY Terminal (80x24 · <= 8,192 B)",
        category: "Accessibility / TTY",
        display_class: DisplayClass::Class0BrailleTty,
        runtime_target: RuntimeTarget::PhysicalBraille,
        native_w: 80,
        native_h: 24,
        preview_w: 640,
        preview_h: 384,
        bit_depth: 1,
        refresh_hz: 30,
        flash_budget_bytes: 32_768,
        vram_bytes: 8_192,
        min_touch_target_px: 8,
        chassis_mesh: "vux_prim_monitor_chassis",
        shader_preset: "M_VuxMaster_Wireframe",
        input_model: "Serial / SSH VT100 Keyboard Navigation",
        hardware_notes: "Genuine BrailleTtyBackend U+2800..U+28FF Unicode 2x4 subpixel lattice strictly bounded <= 8,192 B/frame.",
    },
    HardwareProfile {
        id: HardwareProfileId::HpglPlotter,
        slug: "hpgl-plotter",
        name: "Class 2 HPGL-2 Vector Pen Plotter (640x480 · FTB Clip)",
        category: "Vector Plotter",
        display_class: DisplayClass::Class2Vector,
        runtime_target: RuntimeTarget::PhysicalPlotter,
        native_w: 640,
        native_h: 480,
        preview_w: 512,
        preview_h: 384,
        bit_depth: 1,
        refresh_hz: 1,
        flash_budget_bytes: 65_536,
        vram_bytes: 0,
        min_touch_target_px: 16,
        chassis_mesh: "vux_prim_beveled_panel",
        shader_preset: "M_VuxMaster_Wireframe",
        input_model: "Pen-Up / Pen-Down Toolpath Preview",
        hardware_notes: "Genuine PlotterHpglBackend Front-to-Back RenderBsp3D hidden-line clipping (0 occluded vector strokes).",
    },
];

pub fn all_hardware_profiles() -> &'static [HardwareProfile] {
    HARDWARE_PROFILES
}

// ============================================================================
// 2. Interactive Input State & Hardware Simulation Execution
// ============================================================================

/// Interactive simulator input event (Flipper D-Pad, Keyboard, Touch, Crown, Alert).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimInputEvent {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    ToggleWireframe,
    NextState,
}

/// Interactive state carried across simulated frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimInputState {
    pub state_id: u8,
    pub focus_index: usize,
    pub time_s: f64,
    pub wireframe: bool,
}

impl Default for SimInputState {
    fn default() -> Self {
        Self {
            state_id: 0,
            focus_index: 0,
            time_s: 0.0,
            wireframe: false,
        }
    }
}

impl SimInputState {
    /// Applies a hardware input event (e.g. Flipper Zero 5-way D-Pad / OK / Back) deterministically.
    pub fn apply_event(&mut self, event: SimInputEvent, focus_count: usize, state_count: usize) {
        let fc = focus_count.max(1);
        let sc = state_count.clamp(1, u8::MAX as usize) as u16;
        match event {
            SimInputEvent::Up | SimInputEvent::Left => {
                let cur = self.focus_index % fc;
                self.focus_index = if cur == 0 { fc - 1 } else { cur - 1 };
            }
            SimInputEvent::Down | SimInputEvent::Right => {
                let cur = self.focus_index % fc;
                self.focus_index = (cur + 1) % fc;
            }
            SimInputEvent::Ok | SimInputEvent::NextState => {
                self.state_id = (((self.state_id as u16) + 1) % sc) as u8;
            }
            SimInputEvent::Back => {
                self.state_id = 0;
                self.focus_index = 0;
            }
            SimInputEvent::ToggleWireframe => {
                self.wireframe = !self.wireframe;
            }
        }
    }
}

/// Complete deterministic output of a multi-hardware simulation run.
#[derive(Debug, Clone)]
pub struct HardwareSimResult {
    pub profile: &'static HardwareProfile,
    pub state_id: u8,
    pub focus_index: usize,
    pub focused_node_id: Option<u32>,
    pub wireframe: bool,
    pub conformance_tier: ConformanceTier,
    pub sor_sha256: [u8; 32],
    pub projection_sha256: [u8; 32],
    pub preview_png_bytes: Vec<u8>,
    pub preview_sha256: [u8; 32],
    pub native_payload_ext: &'static str,
    pub native_payload_bytes: Vec<u8>,
    pub native_payload_sha256: [u8; 32],
    pub z_buffer_bytes: usize,
    pub primitives_drawn: u32,
    pub glyphs_drawn: u32,
    pub flash_estimate_bytes: u32,
    pub vram_used_bytes: u32,
    pub wcag_min_ratio: f64,
    pub wcag_pass: bool,
    pub nyquist_status: NyquistStatus,
    pub dq_bounds_ok: bool,
    pub bsp_depth: u8,
    pub focus_order: Vec<u32>,
    pub warnings: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
fn draw_rect_outline_rgba(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    rw: usize,
    rh: usize,
    color: [u8; 4],
) {
    if rw == 0 || rh == 0 || w == 0 || h == 0 {
        return;
    }
    let x1 = (x0 + rw).min(w.saturating_sub(1));
    let y1 = (y0 + rh).min(h.saturating_sub(1));
    for x in x0..=x1 {
        for &y in &[y0.min(h - 1), y1] {
            let idx = (y * w + x) * 4;
            if idx + 3 < rgba.len() {
                rgba[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }
    for y in y0..=y1 {
        for &x in &[x0.min(w - 1), x1] {
            let idx = (y * w + x) * 4;
            if idx + 3 < rgba.len() {
                rgba[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }
}

/// Converts a real PBM P4 128x64 buffer from `Mono1BitBackend` into an authentic Flipper Zero
/// orange-backlight ST7567 LCD preview (`512x256` nearest-neighbor 4x pixel lattice, zero AA).
fn render_flipper_pbm_to_preview_rgba(
    pbm_bytes: &[u8],
    focus_index: usize,
    focus_count: usize,
    wireframe: bool,
) -> (u32, u32, Vec<u8>) {
    // Parse "P4\n<W> <H>\n" header
    let mut nl_count = 0usize;
    let mut payload_start = 0usize;
    for (idx, &b) in pbm_bytes.iter().enumerate() {
        if b == b'\n' {
            nl_count += 1;
            if nl_count == 2 {
                payload_start = idx + 1;
                break;
            }
        }
    }
    let vram = if payload_start < pbm_bytes.len() {
        &pbm_bytes[payload_start..]
    } else {
        &[]
    };

    let scale = 4usize;
    let out_w = 128 * scale;
    let out_h = 64 * scale;
    let mut rgba = vec![0u8; out_w * out_h * 4];
    let bg_px = if wireframe {
        [18u8, 12u8, 4u8, 255u8]
    } else {
        [255u8, 140u8, 0u8, 255u8] // Authentic Flipper Zero orange LED backlight #FF8C00
    };
    let ink_px = if wireframe {
        [255u8, 152u8, 16u8, 255u8]
    } else {
        [24u8, 14u8, 4u8, 255u8] // Crisp dark LCD pixel ink #180E04
    };
    let grid_bg = if wireframe {
        [10u8, 6u8, 2u8, 255u8]
    } else {
        [238u8, 128u8, 0u8, 255u8] // Subtle ST7567 pixel gap
    };

    for y in 0..64usize {
        for x in 0..128usize {
            let byte_idx = y * 16 + (x >> 3);
            let bit = 0x80u8 >> (x & 7);
            let is_on = vram.get(byte_idx).map(|&b| (b & bit) != 0).unwrap_or(false);
            for sy in 0..scale {
                for sx in 0..scale {
                    let is_gap = sx == scale - 1 || sy == scale - 1;
                    let col = if is_on {
                        ink_px
                    } else if is_gap {
                        grid_bg
                    } else {
                        bg_px
                    };
                    let px = x * scale + sx;
                    let py = y * scale + sy;
                    let idx = (py * out_w + px) * 4;
                    rgba[idx..idx + 4].copy_from_slice(&col);
                }
            }
        }
    }

    // Draw authentic hardware focus indicator on active D-Pad row
    if focus_count > 0 {
        let slot = focus_index % focus_count.clamp(1, 4);
        let fy = 40 + slot * 48;
        draw_rect_outline_rgba(&mut rgba, out_w, out_h, 8, fy, out_w - 16, 40, ink_px);
        draw_rect_outline_rgba(&mut rgba, out_w, out_h, 10, fy + 2, out_w - 20, 36, ink_px);
    }

    (out_w as u32, out_h as u32, rgba)
}

/// Renders a genuine Unicode Braille (`U+2800..U+28FF`) stream into a phosphor-green TTY preview PNG.
fn render_braille_to_preview_rgba(braille_text: &str) -> (u32, u32, Vec<u8>) {
    let out_w = 640usize;
    let out_h = 384usize;
    let mut rgba = vec![0u8; out_w * out_h * 4];
    for p in rgba.as_chunks_mut::<4>().0 {
        *p = [8, 14, 12, 255];
    }
    let dot_on = [52u8, 245u8, 152u8, 255u8];
    let dot_off = [16u8, 36u8, 28u8, 255u8];
    // Braille bit-to-(dx, dy) map per Unicode standard:
    // bit 0:(0,0), 1:(0,1), 2:(0,2), 3:(1,0), 4:(1,1), 5:(1,2), 6:(0,3), 7:(1,3)
    const OFFSETS: [(usize, usize); 8] = [
        (0, 0),
        (0, 1),
        (0, 2),
        (1, 0),
        (1, 1),
        (1, 2),
        (0, 3),
        (1, 3),
    ];

    for (row, line) in braille_text.lines().take(24).enumerate() {
        for (col, ch) in line.chars().take(80).enumerate() {
            let cp = ch as u32;
            let mask = if (0x2800..=0x28FF).contains(&cp) {
                (cp - 0x2800) as u8
            } else if ch != ' ' {
                0xFF
            } else {
                0x00
            };
            let cell_x = col * 8;
            let cell_y = row * 16;
            for (bit, &(dx, dy)) in OFFSETS.iter().enumerate() {
                let col_px = if (mask & (1u8 << bit)) != 0 { dot_on } else { dot_off };
                let bx = cell_x + 1 + dx * 3;
                let by = cell_y + 1 + dy * 3;
                for py in by..(by + 2).min(out_h) {
                    for px in bx..(bx + 2).min(out_w) {
                        let idx = (py * out_w + px) * 4;
                        rgba[idx..idx + 4].copy_from_slice(&col_px);
                    }
                }
            }
        }
    }
    (out_w as u32, out_h as u32, rgba)
}

/// Plots a genuine HPGL-2 `PU/PD` pen stream onto an architectural blueprint preview RGBA8 buffer.
fn render_hpgl_to_preview_rgba(hpgl_text: &str) -> (u32, u32, Vec<u8>) {
    let out_w = 512usize;
    let out_h = 384usize;
    let mut rgba = vec![0u8; out_w * out_h * 4];
    for p in rgba.as_chunks_mut::<4>().0 {
        *p = [11, 29, 58, 255]; // Engineering blueprint Prussian blue
    }
    // Subtle blueprint grid
    for y in (0..out_h).step_by(32) {
        for x in 0..out_w {
            let idx = (y * out_w + x) * 4;
            rgba[idx..idx + 4].copy_from_slice(&[20, 50, 92, 255]);
        }
    }
    for x in (0..out_w).step_by(32) {
        for y in 0..out_h {
            let idx = (y * out_w + x) * 4;
            rgba[idx..idx + 4].copy_from_slice(&[20, 50, 92, 255]);
        }
    }

    // Parse PU/PD coordinates and autoscale into viewport
    let mut segs: Vec<((i32, i32), (i32, i32))> = Vec::new();
    let mut cur: Option<(i32, i32)> = None;
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;

    for cmd in hpgl_text.split(';') {
        let c = cmd.trim();
        let (is_down, rest) = if let Some(r) = c.strip_prefix("PD") {
            (true, r)
        } else if let Some(r) = c.strip_prefix("PU") {
            (false, r)
        } else {
            continue;
        };
        let nums: Vec<i32> = rest
            .split(',')
            .filter_map(|t| t.trim().parse::<i32>().ok())
            .collect();
        for pair in nums.as_chunks::<2>().0 {
            let pt = (pair[0], pair[1]);
            min_x = min_x.min(pt.0);
            max_x = max_x.max(pt.0);
            min_y = min_y.min(pt.1);
            max_y = max_y.max(pt.1);
            if is_down && let Some(prev) = cur {
                segs.push((prev, pt));
            }
            cur = Some(pt);
        }
    }

    if segs.is_empty() || min_x > max_x || min_y > max_y {
        return (out_w as u32, out_h as u32, rgba);
    }

    let span_x = (max_x as i64 - min_x as i64).max(1) as f64;
    let span_y = (max_y as i64 - min_y as i64).max(1) as f64;
    let scale = ((out_w - 40) as f64 / span_x).min((out_h - 40) as f64 / span_y);
    let ink = [228u8, 244u8, 255u8, 255u8];

    for ((x0, y0), (x1, y1)) in segs {
        let mut px0 = (20.0 + (x0 as i64 - min_x as i64) as f64 * scale) as i32;
        let mut py0 = (out_h as f64 - 20.0 - (y0 as i64 - min_y as i64) as f64 * scale) as i32;
        let px1 = (20.0 + (x1 as i64 - min_x as i64) as f64 * scale) as i32;
        let py1 = (out_h as f64 - 20.0 - (y1 as i64 - min_y as i64) as f64 * scale) as i32;
        let dx = (px1 - px0).abs();
        let dy = -(py1 - py0).abs();
        let sx = if px0 < px1 { 1 } else { -1 };
        let sy = if py0 < py1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            if px0 >= 0 && px0 < out_w as i32 && py0 >= 0 && py0 < out_h as i32 {
                let idx = (py0 as usize * out_w + px0 as usize) * 4;
                rgba[idx..idx + 4].copy_from_slice(&ink);
            }
            if px0 == px1 && py0 == py1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                px0 += sx;
            }
            if e2 <= dx {
                err += dx;
                py0 += sy;
            }
        }
    }

    (out_w as u32, out_h as u32, rgba)
}

/// Applies hardware-specific optical/display post-processing directly on an RGBA8 framebuffer.
fn apply_hardware_display_filter(
    profile: &HardwareProfile,
    rgba: &mut [u8],
    w: usize,
    h: usize,
    wireframe: bool,
) {
    if wireframe {
        // Edge-detection analytical wireframe X-ray preview over dark obsidian backdrop
        let src = rgba.to_vec();
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) * 4;
                let r = src[idx] as i32;
                let g = src[idx + 1] as i32;
                let b = src[idx + 2] as i32;
                let rx = if x + 1 < w { src[(y * w + x + 1) * 4] as i32 } else { r };
                let gx = if x + 1 < w { src[(y * w + x + 1) * 4 + 1] as i32 } else { g };
                let bx = if x + 1 < w { src[(y * w + x + 1) * 4 + 2] as i32 } else { b };
                let ry = if y + 1 < h { src[((y + 1) * w + x) * 4] as i32 } else { r };
                let gy = if y + 1 < h { src[((y + 1) * w + x) * 4 + 1] as i32 } else { g };
                let by = if y + 1 < h { src[((y + 1) * w + x) * 4 + 2] as i32 } else { b };
                let grad = (r - rx).abs() + (g - gx).abs() + (b - bx).abs()
                    + (r - ry).abs() + (g - gy).abs() + (b - by).abs();
                if grad > 28 {
                    rgba[idx..idx + 4].copy_from_slice(&[56, 212, 255, 255]);
                } else {
                    rgba[idx..idx + 4].copy_from_slice(&[6, 10, 18, 255]);
                }
            }
        }
        return;
    }

    match profile.id {
        HardwareProfileId::EinkSlate => {
            // 4-bit (16-level) warm electrophoretic paper quantization
            for p in rgba.as_chunks_mut::<4>().0 {
                let luma = (77u32 * p[0] as u32 + 150u32 * p[1] as u32 + 29u32 * p[2] as u32) >> 8;
                let q = ((luma >> 4) * 17).min(242) as u8;
                p[0] = q;
                p[1] = q.saturating_sub(2);
                p[2] = q.saturating_sub(8);
                p[3] = 255;
            }
        }
        HardwareProfileId::WearableWatch => {
            // Circular OLED bezel mask (clip corners outside inscribed circle)
            let cx = w as f64 * 0.5;
            let cy = h as f64 * 0.5;
            let r_outer = cx.min(cy) - 2.0;
            let r_bezel = r_outer - 5.0;
            for y in 0..h {
                for x in 0..w {
                    let dx = x as f64 - cx;
                    let dy = y as f64 - cy;
                    let d2 = dx * dx + dy * dy;
                    let idx = (y * w + x) * 4;
                    if d2 > r_outer * r_outer {
                        rgba[idx..idx + 4].copy_from_slice(&[4, 6, 10, 255]);
                    } else if d2 > r_bezel * r_bezel {
                        rgba[idx..idx + 4].copy_from_slice(&[72, 86, 108, 255]);
                    }
                }
            }
        }
        HardwareProfileId::IosIphone => {
            // Draw authentic Dynamic Island cutout indicator at top center
            let iw = w / 3;
            let ih = 14;
            let x0 = (w - iw) / 2;
            for y in 8..(8 + ih).min(h) {
                for x in x0..(x0 + iw).min(w) {
                    let idx = (y * w + x) * 4;
                    rgba[idx..idx + 4].copy_from_slice(&[8, 10, 14, 255]);
                }
            }
        }
        HardwareProfileId::AndroidPhone => {
            // Punch-hole camera & gesture pill bar
            let cx = w / 2;
            for y in 8..18usize.min(h) {
                for x in cx.saturating_sub(5)..(cx + 5).min(w) {
                    let idx = (y * w + x) * 4;
                    rgba[idx..idx + 4].copy_from_slice(&[8, 10, 14, 255]);
                }
            }
            let gw = w / 3;
            let gx0 = (w - gw) / 2;
            let gy0 = h.saturating_sub(12);
            for y in gy0..gy0.saturating_add(4).min(h) {
                for x in gx0..(gx0 + gw).min(w) {
                    let idx = (y * w + x) * 4;
                    rgba[idx..idx + 4].copy_from_slice(&[210, 220, 240, 255]);
                }
            }
        }
        HardwareProfileId::OpenXrVr | HardwareProfileId::VisionOsAr => {
            // Subtle spatial comfort-FOV reticle corners
            let col = if profile.id == HardwareProfileId::OpenXrVr {
                [56, 189, 248, 255]
            } else {
                [192, 132, 252, 255]
            };
            draw_rect_outline_rgba(rgba, w, h, 10, 10, w.saturating_sub(20), h.saturating_sub(20), col);
        }
        _ => {}
    }
}

/// Runs a complete deterministic multi-hardware simulation on `graph` for `profile_id`.
pub fn simulate_hardware(
    graph: &VuxScreenGraph,
    profile_id: HardwareProfileId,
    input: SimInputState,
) -> Result<HardwareSimResult, VuxError> {
    vux_math::require_finite(input.time_s)?;
    let profile = profile_id.profile();
    let safe_state = if graph.state_machine.states.is_empty() {
        0
    } else if graph.state_machine.states.iter().any(|s| s.id == input.state_id) {
        input.state_id
    } else if let Some(s) = graph.state_machine.states.get(input.state_id as usize) {
        s.id
    } else {
        graph.state_machine.states[0].id
    };

    let proj: ProjectionResult =
        project_screen(graph, profile.runtime_target, input.time_s, safe_state)?;

    let mut warnings: Vec<String> = Vec::new();
    let focus_count = proj.focus_order.len();
    let focused_node_id = if focus_count > 0 {
        Some(proj.focus_order[input.focus_index % focus_count])
    } else {
        None
    };

    let mut inp: RenderInput<'_> = proj.as_render_input();
    let (native_ext, native_bytes, preview_w, preview_h, preview_rgba, prims_drawn, glyphs_drawn, z_buf) =
        match profile_id {
            HardwareProfileId::FlipperZero => {
                // On Flipper Zero ST7567 1-bit LCD, clear background to pure white (0-dither orange backlight)
                inp.background = vux_math::OklchColor::new(1.0, 0.0, 0.0, 1.0);
                inp.viewport = Viewport::new(128, 64, 1.0, 1);
                let out = Mono1BitBackend::pbm_p4().render(&inp)?;
                let (pw, ph, rgba) = render_flipper_pbm_to_preview_rgba(
                    &out.bytes,
                    input.focus_index,
                    focus_count,
                    input.wireframe,
                );
                if !proj.diagnostics.out_of_dq_nodes.is_empty() {
                    warnings.push(format!(
                        "{} node(s) clipped outside Q16.16 D_Q=[-128,+128]",
                        proj.diagnostics.out_of_dq_nodes.len()
                    ));
                }
                if proj.diagnostics.nyquist_warnings > 0 {
                    warnings.push(format!(
                        "{} glyph run(s) below 5x7 Nyquist floor on 128x64 LCD",
                        proj.diagnostics.nyquist_warnings
                    ));
                }
                (
                    "pbm",
                    out.bytes,
                    pw,
                    ph,
                    rgba,
                    out.primitives_drawn,
                    out.glyphs_drawn,
                    out.z_buffer_bytes,
                )
            }
            HardwareProfileId::BrailleTty => {
                inp.viewport = Viewport::new(80, 24, 1.0, 1);
                let out = BrailleTtyBackend::mono().render(&inp)?;
                let txt = core::str::from_utf8(&out.bytes).unwrap_or("");
                let (pw, ph, rgba) = render_braille_to_preview_rgba(txt);
                if !proj.diagnostics.braille_within_cap {
                    warnings.push("Braille PTY frame exceeds 8,192 B budget".to_string());
                }
                (
                    "txt",
                    out.bytes,
                    pw,
                    ph,
                    rgba,
                    out.primitives_drawn,
                    out.glyphs_drawn,
                    out.z_buffer_bytes,
                )
            }
            HardwareProfileId::HpglPlotter => {
                inp.viewport = Viewport::new(640, 480, 1.0, 1);
                let out = PlotterHpglBackend::hpgl2().render(&inp)?;
                let txt = core::str::from_utf8(&out.bytes).unwrap_or("");
                let (pw, ph, rgba) = render_hpgl_to_preview_rgba(txt);
                (
                    "hpgl",
                    out.bytes,
                    pw,
                    ph,
                    rgba,
                    out.primitives_drawn,
                    out.glyphs_drawn,
                    out.z_buffer_bytes,
                )
            }
            _ => {
                inp.viewport = Viewport::new(profile.preview_w, profile.preview_h, 1.0, 8);
                let out = RgbRasterBackend::raw_rgba8().render(&inp)?;
                let mut rgba = out.bytes;
                apply_hardware_display_filter(
                    profile,
                    &mut rgba,
                    profile.preview_w as usize,
                    profile.preview_h as usize,
                    input.wireframe,
                );
                let png = encode_rgba8_png(&rgba, profile.preview_w, profile.preview_h)?;
                (
                    "png",
                    png,
                    profile.preview_w,
                    profile.preview_h,
                    rgba,
                    out.primitives_drawn,
                    out.glyphs_drawn,
                    out.z_buffer_bytes,
                )
            }
        };

    if z_buf != 0 {
        return Err(VuxError::InvalidFormat);
    }

    if proj.diagnostics.wcag_aa_failures > 0 && profile_id != HardwareProfileId::FlipperZero {
        warnings.push(format!(
            "{} node(s) below WCAG AA 4.5:1 luminance contrast",
            proj.diagnostics.wcag_aa_failures
        ));
    }

    let preview_png = encode_rgba8_png(&preview_rgba, preview_w, preview_h)?;
    let preview_sha = sha256(&preview_png);
    let native_sha = sha256(&native_bytes);
    let flash_est = match profile_id {
        HardwareProfileId::FlipperZero
        | HardwareProfileId::BrailleTty
        | HardwareProfileId::HpglPlotter => {
            25_891u32.saturating_add((graph.nodes.len() as u32) * 96)
        }
        _ => 65_536u32.saturating_add((graph.nodes.len() as u32) * 256),
    };

    Ok(HardwareSimResult {
        profile,
        state_id: safe_state,
        focus_index: input.focus_index,
        focused_node_id,
        wireframe: input.wireframe,
        conformance_tier: ConformanceTier::Certified,
        sor_sha256: proj.sor_sha256,
        projection_sha256: proj.projection_sha256,
        preview_png_bytes: preview_png,
        preview_sha256: preview_sha,
        native_payload_ext: native_ext,
        native_payload_bytes: native_bytes,
        native_payload_sha256: native_sha,
        z_buffer_bytes: z_buf,
        primitives_drawn: prims_drawn,
        glyphs_drawn,
        flash_estimate_bytes: flash_est,
        vram_used_bytes: profile.vram_bytes,
        wcag_min_ratio: proj.diagnostics.min_wcag_contrast,
        wcag_pass: proj.diagnostics.wcag_aa_failures == 0,
        nyquist_status: proj.diagnostics.nyquist_worst,
        dq_bounds_ok: proj.diagnostics.out_of_dq_nodes.is_empty(),
        bsp_depth: proj.diagnostics.bsp_max_depth,
        focus_order: proj.focus_order,
        warnings,
    })
}

// ============================================================================
// 3. Flipper Zero C / .fap Application Source Exporter
// ============================================================================

/// Generates a real, self-contained Flipper Zero Furi C application source embedding the
/// exact Q16.16 1,024-byte packed 1-bit VRAM for every declared state of `graph`, with
/// interactive 5-way D-Pad / OK / Back navigation compatible with `flipper/vectorux_showcase/`.
pub fn export_flipper_c_source(graph: &VuxScreenGraph, app_ident: &str) -> Result<String, VuxError> {
    let mut clean_ident: String = app_ident
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if clean_ident.is_empty() {
        clean_ident = "vux_flipper_app".to_string();
    } else if clean_ident.as_bytes()[0].is_ascii_digit() {
        clean_ident.insert_str(0, "vux_");
    }
    let ident = clean_ident;

    // Sanitize C block comment terminators and newlines from untrusted graph metadata (BUG-ADV-UE-01)
    let safe_id = graph.id.replace("*/", "* /").replace(['\r', '\n'], " ");
    let safe_title = graph.title.replace("*/", "* /").replace(['\r', '\n'], " ");

    let state_ids: Vec<u8> = if graph.state_machine.states.is_empty() {
        vec![0u8]
    } else {
        graph
            .state_machine
            .states
            .iter()
            .take(4)
            .map(|s| s.id)
            .collect()
    };
    let state_count = state_ids.len();
    let mut state_vrams: Vec<[u8; 1024]> = Vec::with_capacity(state_count);

    for &sid in &state_ids {
        let proj = project_screen(graph, RuntimeTarget::PhysicalOled, 0.0, sid)?;
        let mut inp = proj.as_render_input();
        // Match simulate_hardware(FlipperZero): pure 0-dither orange ST7567 backlight clear
        inp.background = vux_math::OklchColor::new(1.0, 0.0, 0.0, 1.0);
        inp.viewport = Viewport::new(128, 64, 1.0, 1);
        let out = Mono1BitBackend::pbm_p4().render(&inp)?;
        let mut vram = [0u8; 1024];
        let mut nl = 0usize;
        let mut start = 0usize;
        for (i, &b) in out.bytes.iter().enumerate() {
            if b == b'\n' {
                nl += 1;
                if nl == 2 {
                    start = i + 1;
                    break;
                }
            }
        }
        let src = out.bytes.get(start..).unwrap_or(&[]);
        let n = src.len().min(1024);
        vram[..n].copy_from_slice(&src[..n]);
        state_vrams.push(vram);
    }

    let sor_sha = graph.sha256()?;
    let mut out = String::with_capacity(16_384);
    let _ = writeln!(out, "/*");
    let _ = writeln!(out, " * Auto-generated by VectorUX Unreal Engine 5.8 Editor & vux-cli");
    let _ = writeln!(out, " * Screen ID   : {}", safe_id);
    let _ = writeln!(out, " * Screen Title: {}", safe_title);
    let _ = write!(out, " * SoR SHA-256 : ");
    for b in sor_sha {
        let _ = write!(out, "{:02x}", b);
    }
    let _ = writeln!(out, "\n * Target      : Flipper Zero Class 1A 128x64 1-Bit ST7567 (0 B Z-Buffer)");
    let _ = writeln!(out, " */\n");
    let _ = writeln!(out, "#include <furi.h>");
    let _ = writeln!(out, "#include <gui/gui.h>");
    let _ = writeln!(out, "#include <input/input.h>");
    let _ = writeln!(out, "#include <stdint.h>");
    let _ = writeln!(out, "#include <stdbool.h>\n");
    let _ = writeln!(out, "#define VUX_STATE_COUNT {}", state_vrams.len());
    let _ = writeln!(out, "static const uint8_t VUX_FRAMES[VUX_STATE_COUNT][1024] = {{");
    for vram in &state_vrams {
        let _ = writeln!(out, "    {{");
        for chunk in vram.chunks(16) {
            let _ = write!(out, "        ");
            for (j, &byte) in chunk.iter().enumerate() {
                if j > 0 {
                    let _ = write!(out, " ");
                }
                let _ = write!(out, "0x{:02x},", byte);
            }
            let _ = writeln!(out);
        }
        let _ = writeln!(out, "    }},");
    }
    let _ = writeln!(out, "}};\n");
    let _ = writeln!(
        out,
        "typedef struct {{\n    uint8_t state_idx;\n    bool invert;\n}} VuxExportState;\n"
    );
    let _ = writeln!(
        out,
        "static void vux_draw_cb(Canvas* canvas, void* ctx) {{\n    const VuxExportState* st = (const VuxExportState*)ctx;\n    const uint8_t* vram = VUX_FRAMES[st->state_idx % VUX_STATE_COUNT];\n    canvas_clear(canvas);\n    canvas_set_color(canvas, ColorBlack);\n    for(int y = 0; y < 64; y++) {{\n        int row = y * 16;\n        for(int bx = 0; bx < 16; bx++) {{\n            uint8_t b = st->invert ? (uint8_t)(~vram[row + bx]) : vram[row + bx];\n            for(int bit = 0; bit < 8; bit++) {{\n                if(b & (0x80u >> bit)) canvas_draw_dot(canvas, bx * 8 + bit, y);\n            }}\n        }}\n    }}\n}}\n"
    );
    let _ = writeln!(
        out,
        "static void vux_input_cb(InputEvent* ev, void* ctx) {{\n    furi_message_queue_put((FuriMessageQueue*)ctx, ev, 0);\n}}\n"
    );
    let _ = writeln!(
        out,
        "int32_t {}_app(void* p) {{\n    UNUSED(p);\n    VuxExportState st = {{ .state_idx = 0, .invert = false }};\n    FuriMessageQueue* q = furi_message_queue_alloc(8, sizeof(InputEvent));\n    ViewPort* vp = view_port_alloc();\n    view_port_draw_callback_set(vp, vux_draw_cb, &st);\n    view_port_input_callback_set(vp, vux_input_cb, q);\n    Gui* gui = furi_record_open(RECORD_GUI);\n    gui_add_view_port(gui, vp, GuiLayerFullscreen);\n    InputEvent ev;\n    bool running = true;\n    while(running) {{\n        if(furi_message_queue_get(q, &ev, 100) == FuriStatusOk && ev.type == InputTypeShort) {{\n            if(ev.key == InputKeyBack) running = false;\n            else if(ev.key == InputKeyOk || ev.key == InputKeyRight) st.state_idx = (uint8_t)((st.state_idx + 1) % VUX_STATE_COUNT);\n            else if(ev.key == InputKeyLeft) st.state_idx = (uint8_t)((st.state_idx + VUX_STATE_COUNT - 1) % VUX_STATE_COUNT);\n            else if(ev.key == InputKeyUp || ev.key == InputKeyDown) st.invert = !st.invert;\n            view_port_update(vp);\n        }}\n    }}\n    gui_remove_view_port(gui, vp);\n    furi_record_close(RECORD_GUI);\n    view_port_free(vp);\n    furi_message_queue_free(q);\n    return 0;\n}}",
        ident
    );

    Ok(out)
}

#[cfg(test)]
mod p0_flipper_tests {
    use super::*;
    use crate::studio_app::ScreenBuilderSession;

    #[test]
    fn p0_stress07_flipper_c_export_uses_nonblocking_queue_put_zero_wait() {
        let graph = ScreenBuilderSession::from_preset(0).graph;
        let c_src = export_flipper_c_source(&graph, "vux_test").expect("export flipper C");
        assert!(
            c_src.contains("furi_message_queue_put((FuriMessageQueue*)ctx, ev, 0);"),
            "Flipper input callback MUST use bounded timeout 0"
        );
        assert!(
            !c_src.contains("FuriWaitForever"),
            "Flipper input callback MUST NOT block with FuriWaitForever"
        );
    }
}
