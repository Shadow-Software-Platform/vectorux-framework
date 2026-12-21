//! Comprehensive 14-Specification Cross-Platform VectorUX UI Library (`VUX-SPEC-07` Epic E15).
//!
//! Unifies all major industry and specialized UI specifications into one deterministic,
//! zero-dependency, pure-Rust canonical Equation-Graph library (`VuxScreenGraph`):
//! - **14 Authoritative UI Specifications**: W3C Web/HTML5/ARIA, Android Material 3, Apple iOS HIG,
//!   Apple visionOS AR, Meta Horizon/OpenXR VR, Windows 11 Fluent 2, macOS HIG, VectorUX OS Linux,
//!   Star Trek LCARS, Flipper Zero Class 1A 1-bit, GNOME/KDE Linux HIG, Automotive/Aviation EFIS,
//!   watchOS/Wear OS Circular Wearable, Industrial SCADA / Braille TTY / E-Ink / HPGL Plotter.
//! - **18 Verified OKLCH Themes** paired with ArtCraft MaterialCraft/UE5 Shader presets.
//! - **64 Atomic UI Elements** mapped to analytical `PrimitiveGeom` + ArtCraft SolidCraft 3D meshes.
//! - **48 Composed Artifacts** (Molecules & Organisms) emitting multi-node subgraphs.
//! - **24 Complete Ready-to-Run Templates** compiling to validated, finite, acyclic `VuxScreenGraph`s.
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` + `f64`, `#![forbid(unsafe_code)]`, strictly zero external crates.
//! - Gated behind `#[cfg(all(feature = "f64", feature = "alloc"))]` so ARMv6-M Class 1A Flash stays intact.

use alloc::format;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use vux_font::{FontMode, FontStyle};
use vux_math::{
    Camera3D, ConformanceTier, CubicBezier3, DisplayClass, Line3, MaterialStyle, OklchColor,
    PaintStyle, PrimitiveGeom, RationalConicArc3, SpringState, Transform3D, Vec2, Vec3, Viewport,
    VuxError, atan_f64, wcag_contrast_ratio,
};

use crate::screen_sor::{
    BuilderMode, KeyframeChannel, KeyframeEasing, KeyframeSample, KeyframeTrack, LayoutRule,
    NodeStateOverride, SCREEN_SOR_SCHEMA_VERSION, ScreenNode, ScreenStateDef, ScreenTextSpec,
    SnapBlockBinding, SnapBlockOp, SnapBlockPortKind, SpringBinding, SpringPreset,
    StateMachineSpec, StateTransition, ViewModelValue, ViewModelVar, VuxScreenGraph,
};

/// Schema identifier for exported library catalog manifests.
pub const LIBRARY_CATALOG_SCHEMA_VERSION: &str = "vux-library/1.0";

// ============================================================================
// 1. Authoritative Specification, Theme, Atomic, Artifact & Template Records
// ============================================================================

/// One of the 14 integrated UI specifications.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiSpecDef {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub min_target_px: u32,
    pub viewport_w: u32,
    pub viewport_h: u32,
    pub display_class: DisplayClass,
    pub default_shader: &'static str,
    pub normative_ref: &'static str,
    pub description: &'static str,
}

/// Verified OKLCH color & ArtCraft shader theme definition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeDef {
    pub id: &'static str,
    pub name: &'static str,
    pub spec_id: &'static str,
    pub shader_preset: &'static str,
    pub artcraft_material: &'static str,
    pub bg: OklchColor,
    pub surface: OklchColor,
    pub primary: OklchColor,
    pub accent: OklchColor,
    pub text: OklchColor,
    pub border: OklchColor,
}

impl ThemeDef {
    /// Minimum computed WCAG 2.x luminance contrast ratio across `bg`, `surface`, `primary`,
    /// and `accent` using `best_ink(self, *)` (guaranteeing AA >= 4.5:1 across all surfaces).
    pub fn min_wcag_ratio(&self) -> f64 {
        let r_bg = wcag_contrast_ratio(self.text, self.bg).unwrap_or(1.0);
        let r_surf = wcag_contrast_ratio(self.text, self.surface).unwrap_or(1.0);
        let r_pri = wcag_contrast_ratio(best_ink(self, self.primary), self.primary).unwrap_or(1.0);
        let r_acc = wcag_contrast_ratio(best_ink(self, self.accent), self.accent).unwrap_or(1.0);
        r_bg.min(r_surf).min(r_pri).min(r_acc)
    }
}

/// Geometry flavor emitted by an atomic definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtomicShapeKind {
    Panel,
    LcarsElbow,
    Capsule,
    Sphere,
    Torus,
    RoundedBox,
    QuadPanel,
    ArcGauge,
    CurveWave,
    DividerLine,
    ColorSlice,
    TextOnly,
}

impl AtomicShapeKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Panel => "ExtrudedRoundedRect",
            Self::LcarsElbow => "ExtrudedRoundedRect",
            Self::Capsule => "Capsule",
            Self::Sphere => "Sphere",
            Self::Torus => "Torus",
            Self::RoundedBox => "RoundedBox",
            Self::QuadPanel => "QuadPanel",
            Self::ArcGauge => "RationalArc",
            Self::CurveWave => "CubicBezier",
            Self::DividerLine => "Line",
            Self::ColorSlice => "ColorSlice2D",
            Self::TextOnly => "TextOnly",
        }
    }
}

/// One of 64 atomic UI building blocks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtomicDef {
    pub id: &'static str,
    pub name: &'static str,
    pub spec_id: &'static str,
    pub category: &'static str,
    pub shape: AtomicShapeKind,
    pub artcraft_mesh: &'static str,
    pub shader_preset: &'static str,
    pub default_w: f64,
    pub default_h: f64,
    pub default_depth: f64,
    pub role: &'static str,
    pub default_label: &'static str,
    pub focusable: bool,
    pub supports_flipper: bool,
}

/// Composition archetype for one of 48 multi-node artifacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactPattern {
    HeaderBar,
    SideNavRail,
    BottomNavBar,
    CardWithAction,
    ModalDialog,
    DataTable3x3,
    PropertyInspector,
    LcarsElbowFrame,
    LcarsTacticalSweep,
    FlipperSubmenu,
    FlipperDialog,
    SpatialOrnamentBar,
    CurvedHudWing,
    RadialClusterGauge,
    HorizonPfd,
    TerminalPane,
    SearchBar,
    TabStrip,
    ToastBanner,
    ScadaLoopNode,
    WatchComplication,
}

/// One of 48 composed UI artifacts (Molecules & Organisms).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArtifactDef {
    pub id: &'static str,
    pub name: &'static str,
    pub spec_id: &'static str,
    pub category: &'static str,
    pub pattern: ArtifactPattern,
    pub artcraft_mesh: &'static str,
    pub shader_preset: &'static str,
    pub default_w: f64,
    pub default_h: f64,
    pub default_depth: f64,
    pub label: &'static str,
    pub supports_flipper: bool,
}

/// One of 24 full multi-domain ready-to-run templates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemplateDef {
    pub id: &'static str,
    pub name: &'static str,
    pub spec_id: &'static str,
    pub theme_id: &'static str,
    pub default_hardware: &'static str,
    pub mode_hint: BuilderMode,
    pub orthographic: bool,
    pub description: &'static str,
}

// ============================================================================
// 2. All 14 Authoritative UI Specifications
// ============================================================================

pub const UI_SPECS: &[UiSpecDef] = &[
    UiSpecDef {
        id: "web-w3c",
        name: "W3C Web / HTML5 / ARIA 1.2 / WCAG 2.2",
        category: "Web",
        min_target_px: 24,
        viewport_w: 1280,
        viewport_h: 720,
        display_class: DisplayClass::Class2Vector,
        default_shader: "M_VuxMaster_PBR",
        normative_ref: "WHATWG HTML / W3C WAI-ARIA 1.2 / WCAG 2.2 AA-AAA / SVG 2.0 / MathML Core",
        description: "Universal 199-spec zero-raster web application, semantic form, table, SVG, and MathML architecture.",
    },
    UiSpecDef {
        id: "android-m3",
        name: "Android Material Design 3 (Material You)",
        category: "Mobile",
        min_target_px: 48,
        viewport_w: 412,
        viewport_h: 915,
        display_class: DisplayClass::Class3GpuSdf,
        default_shader: "M_VuxMaster_PBR",
        normative_ref: "Google Material Design 3 Expressive & Dynamic OKLCH Tonal Elevation",
        description: "48dp touch targets, dynamic OKLCH tonal surfaces, FABs, navigation bars, chips, and bottom sheets.",
    },
    UiSpecDef {
        id: "ios-hig",
        name: "Apple iOS & iPadOS HIG (Liquid Glass)",
        category: "Mobile",
        min_target_px: 44,
        viewport_w: 393,
        viewport_h: 852,
        display_class: DisplayClass::Class3GpuSdf,
        default_shader: "M_VuxMaster_Glass",
        normative_ref: "Apple Human Interface Guidelines (iOS/iPadOS) + Safe Area & Dynamic Island",
        description: "44pt touch ergonomics, Dynamic Island pill, translucent vibrancy glass layers, grouped inset lists.",
    },
    UiSpecDef {
        id: "visionos-ar",
        name: "Apple visionOS & Optical AR Spatial HIG",
        category: "Augmented Reality",
        min_target_px: 60,
        viewport_w: 1280,
        viewport_h: 720,
        display_class: DisplayClass::Class3GpuSdf,
        default_shader: "M_VuxMaster_Glass",
        normative_ref: "Apple visionOS Spatial Design & Optical Waveguide Additive Luminance",
        description: "60pt gaze-and-pinch targets, floating glass ornaments, volumetric z-depth lift, optical passthrough safety.",
    },
    UiSpecDef {
        id: "openxr-vr",
        name: "Meta Horizon OS / OpenXR / MRTK3 Spatial VR",
        category: "Virtual Reality",
        min_target_px: 60,
        viewport_w: 1280,
        viewport_h: 720,
        display_class: DisplayClass::Class3GpuSdf,
        default_shader: "M_VuxMaster_Hologram",
        normative_ref: "Khronos OpenXR 1.1 / Meta Horizon Spatial / MRTK3 Ergonomic Comfort FOV",
        description: "World-locked curved panels, +-30 deg comfort cone, laser ray & hand-poke colliders, 0-byte Z-buffer BSP.",
    },
    UiSpecDef {
        id: "windows-fluent2",
        name: "Microsoft Fluent Design System 2 (Windows 11)",
        category: "Desktop",
        min_target_px: 32,
        viewport_w: 1440,
        viewport_h: 900,
        display_class: DisplayClass::Class3GpuSdf,
        default_shader: "M_VuxMaster_Glass",
        normative_ref: "Microsoft Fluent 2 / WinUI 3 Mica & Acrylic Material Spec",
        description: "Mica/Acrylic depth hierarchy, NavigationView, CommandBar, InfoBar, Reveal focus rings, DPI-aware layouts.",
    },
    UiSpecDef {
        id: "macos-hig",
        name: "Apple macOS Desktop Pro HIG",
        category: "Desktop",
        min_target_px: 28,
        viewport_w: 1440,
        viewport_h: 900,
        display_class: DisplayClass::Class3GpuSdf,
        default_shader: "M_VuxMaster_Glass",
        normative_ref: "Apple macOS Human Interface Guidelines (Unified Toolbar & Split Inspector)",
        description: "Traffic-light window chrome, translucent sidebar source lists, unified toolbar, and right-hand pro inspector.",
    },
    UiSpecDef {
        id: "vux-linux",
        name: "VectorUX OS Aurora (Linux Pure-Vector Desktop)",
        category: "Linux OS",
        min_target_px: 28,
        viewport_w: 1280,
        viewport_h: 800,
        display_class: DisplayClass::Class1BRgbRaster,
        default_shader: "M_VuxMaster_PBR",
        normative_ref: "VectorUX OS ADR-14/15/16 Zero-Xorg /dev/fb0 Pure-Vector Compositor",
        description: "Direct Linux framebuffer compositor with 0 Xorg/Wayland/FreeType, floating windows, dock, F2 X-Ray wireframe.",
    },
    UiSpecDef {
        id: "lcars",
        name: "Star Trek LCARS (Library Computer Access/Retrieval)",
        category: "Sci-Fi / Mission Control",
        min_target_px: 44,
        viewport_w: 1280,
        viewport_h: 720,
        display_class: DisplayClass::Class3GpuSdf,
        default_shader: "M_VuxMaster_LCARS",
        normative_ref: "Okuda LCARS Ergonomic Console Spec (Swept Elbows, Pill Endcaps, Alert States)",
        description: "Swept 90-deg elbows, asymmetric rounded pill bars, high-contrast amber/lilac/cyan on black, Red Alert mode.",
    },
    UiSpecDef {
        id: "flipper-zero",
        name: "Flipper Zero Class 1A 128x64 1-Bit Monochrome",
        category: "Embedded MCU",
        min_target_px: 12,
        viewport_w: 128,
        viewport_h: 64,
        display_class: DisplayClass::Class1AMono1Bit,
        default_shader: "M_VuxMaster_FlipperLCD",
        normative_ref: "Flipper Zero Furi GUI / ST7567 128x64 1-Bit LCD / ARMv6-M Q16.16 <= 32 KiB",
        description: "Minimum hardware floor: 1,024 B 1-bit VRAM, 5x7 Nyquist typography, 5-way D-Pad + OK + Back navigation.",
    },
    UiSpecDef {
        id: "linux-hig",
        name: "GNOME Adwaita HIG & KDE Plasma Kirigami",
        category: "Linux OS",
        min_target_px: 34,
        viewport_w: 1280,
        viewport_h: 800,
        display_class: DisplayClass::Class2Vector,
        default_shader: "M_VuxMaster_PBR",
        normative_ref: "GNOME Human Interface Guidelines 46+ (libadwaita) & KDE Kirigami",
        description: "Adaptive HeaderBar, NavigationSplitView, PreferencesGroup, ActionRow, and convergent mobile-to-desktop Linux UI.",
    },
    UiSpecDef {
        id: "automotive-hmi",
        name: "Automotive Cockpit (ISO 15005) & Aviation EFIS (ARINC 661)",
        category: "Cockpit / HMI",
        min_target_px: 64,
        viewport_w: 1280,
        viewport_h: 720,
        display_class: DisplayClass::Class3GpuSdf,
        default_shader: "M_VuxMaster_PBR",
        normative_ref: "ISO 15005 Glanceable HMI & ARINC 661 Cockpit Display System Spec",
        description: "64dp gloved-touch zones, rotary speed/tach gauges, primary flight display horizon, airspeed/altitude tapes.",
    },
    UiSpecDef {
        id: "wearable-watch",
        name: "watchOS & Wear OS Circular Micro-Wearable",
        category: "Wearable",
        min_target_px: 44,
        viewport_w: 416,
        viewport_h: 416,
        display_class: DisplayClass::Class1BRgbRaster,
        default_shader: "M_VuxMaster_PBR",
        normative_ref: "Apple watchOS & Google Wear OS Circular Complication Spec",
        description: "Circular viewport safe-radius layout, radial progress rings, crown-scroll action pills, glanceable metrics.",
    },
    UiSpecDef {
        id: "industrial-scada",
        name: "Industrial SCADA (ISA-101) / Braille TTY / E-Ink / HPGL",
        category: "Industrial / Accessibility",
        min_target_px: 36,
        viewport_w: 800,
        viewport_h: 600,
        display_class: DisplayClass::Class0BrailleTty,
        default_shader: "M_VuxMaster_PBR",
        normative_ref: "ANSI/ISA-101 High-Performance HMI + Class 0 Braille TTY + Class 2 HPGL-2",
        description: "Process schematics, annunciator alarms, 80x24 Braille TTY <= 8,192 B, 4-bit E-Ink, and vector pen plotters.",
    },
];

// ============================================================================
// 3. All 18 Mathematically Verified OKLCH Themes
// ============================================================================

pub const THEMES: &[ThemeDef] = &[
    ThemeDef {
        id: "vux-aurora-dark",
        name: "VectorUX Aurora Dark",
        spec_id: "vux-linux",
        shader_preset: "M_VuxMaster_PBR",
        artcraft_material: "mat_carbon_tactical",
        bg: OklchColor::new(0.11, 0.02, 4.45, 1.0),
        surface: OklchColor::new(0.19, 0.03, 4.45, 1.0),
        primary: OklchColor::new(0.74, 0.16, 3.95, 1.0),
        accent: OklchColor::new(0.72, 0.18, 5.15, 1.0),
        text: OklchColor::new(0.95, 0.01, 4.40, 1.0),
        border: OklchColor::new(0.38, 0.05, 4.40, 1.0),
    },
    ThemeDef {
        id: "vux-aurora-light",
        name: "VectorUX Aurora Daylight",
        spec_id: "web-w3c",
        shader_preset: "M_VuxMaster_PBR",
        artcraft_material: "mat_ceramic_matte",
        bg: OklchColor::new(0.96, 0.01, 4.35, 1.0),
        surface: OklchColor::new(0.99, 0.005, 4.35, 1.0),
        primary: OklchColor::new(0.46, 0.19, 4.45, 1.0),
        accent: OklchColor::new(0.45, 0.14, 3.60, 1.0),
        text: OklchColor::new(0.15, 0.02, 4.40, 1.0),
        border: OklchColor::new(0.55, 0.02, 4.40, 1.0),
    },
    ThemeDef {
        id: "material3-tonal-indigo",
        name: "Android Material 3 Tonal Indigo",
        spec_id: "android-m3",
        shader_preset: "M_VuxMaster_PBR",
        artcraft_material: "mat_ceramic_matte",
        bg: OklchColor::new(0.14, 0.03, 4.70, 1.0),
        surface: OklchColor::new(0.22, 0.04, 4.70, 1.0),
        primary: OklchColor::new(0.76, 0.15, 4.80, 1.0),
        accent: OklchColor::new(0.80, 0.14, 5.65, 1.0),
        text: OklchColor::new(0.94, 0.02, 4.70, 1.0),
        border: OklchColor::new(0.42, 0.05, 4.70, 1.0),
    },
    ThemeDef {
        id: "material3-expressive-emerald",
        name: "Android Material 3 Expressive Emerald",
        spec_id: "android-m3",
        shader_preset: "M_VuxMaster_PBR",
        artcraft_material: "mat_ceramic_matte",
        bg: OklchColor::new(0.95, 0.02, 2.75, 1.0),
        surface: OklchColor::new(0.98, 0.01, 2.75, 1.0),
        primary: OklchColor::new(0.46, 0.14, 2.75, 1.0),
        accent: OklchColor::new(0.48, 0.13, 1.45, 1.0),
        text: OklchColor::new(0.16, 0.03, 2.75, 1.0),
        border: OklchColor::new(0.54, 0.04, 2.75, 1.0),
    },
    ThemeDef {
        id: "ios-liquid-glass-light",
        name: "iOS HIG Liquid Glass Light",
        spec_id: "ios-hig",
        shader_preset: "M_VuxMaster_Glass",
        artcraft_material: "mat_frosted_glass",
        bg: OklchColor::new(0.94, 0.015, 4.30, 1.0),
        surface: OklchColor::new(0.98, 0.008, 4.30, 0.92),
        primary: OklchColor::new(0.46, 0.19, 4.45, 1.0),
        accent: OklchColor::new(0.45, 0.15, 2.55, 1.0),
        text: OklchColor::new(0.12, 0.01, 4.30, 1.0),
        border: OklchColor::new(0.54, 0.02, 4.30, 1.0),
    },
    ThemeDef {
        id: "ios-liquid-glass-dark",
        name: "iOS HIG Liquid Glass Dark",
        spec_id: "ios-hig",
        shader_preset: "M_VuxMaster_Glass",
        artcraft_material: "mat_frosted_glass",
        bg: OklchColor::new(0.08, 0.01, 4.35, 1.0),
        surface: OklchColor::new(0.20, 0.02, 4.35, 0.90),
        primary: OklchColor::new(0.66, 0.19, 4.45, 1.0),
        accent: OklchColor::new(0.76, 0.17, 2.55, 1.0),
        text: OklchColor::new(0.97, 0.005, 4.35, 1.0),
        border: OklchColor::new(0.36, 0.03, 4.35, 1.0),
    },
    ThemeDef {
        id: "visionos-spatial-glass",
        name: "visionOS Spatial Translucent Glass",
        spec_id: "visionos-ar",
        shader_preset: "M_VuxMaster_Glass",
        artcraft_material: "mat_frosted_glass",
        bg: OklchColor::new(0.12, 0.02, 4.20, 0.85),
        surface: OklchColor::new(0.28, 0.03, 4.20, 0.78),
        primary: OklchColor::new(0.84, 0.12, 3.90, 1.0),
        accent: OklchColor::new(0.88, 0.10, 4.80, 1.0),
        text: OklchColor::new(0.98, 0.005, 4.20, 1.0),
        border: OklchColor::new(0.62, 0.05, 4.10, 0.9),
    },
    ThemeDef {
        id: "openxr-cyber-holo",
        name: "OpenXR Holographic Cyan/Violet",
        spec_id: "openxr-vr",
        shader_preset: "M_VuxMaster_Hologram",
        artcraft_material: "mat_hologram_grid",
        bg: OklchColor::new(0.07, 0.02, 4.55, 1.0),
        surface: OklchColor::new(0.16, 0.05, 4.20, 0.88),
        primary: OklchColor::new(0.78, 0.16, 3.75, 1.0),
        accent: OklchColor::new(0.74, 0.20, 5.25, 1.0),
        text: OklchColor::new(0.96, 0.02, 3.85, 1.0),
        border: OklchColor::new(0.68, 0.17, 3.80, 1.0),
    },
    ThemeDef {
        id: "fluent2-mica-dark",
        name: "Windows 11 Fluent 2 Mica Dark",
        spec_id: "windows-fluent2",
        shader_preset: "M_VuxMaster_Glass",
        artcraft_material: "mat_anodized_chassis",
        bg: OklchColor::new(0.14, 0.015, 4.40, 1.0),
        surface: OklchColor::new(0.21, 0.018, 4.40, 1.0),
        primary: OklchColor::new(0.72, 0.15, 4.15, 1.0),
        accent: OklchColor::new(0.80, 0.12, 3.80, 1.0),
        text: OklchColor::new(0.96, 0.005, 4.40, 1.0),
        border: OklchColor::new(0.36, 0.02, 4.40, 1.0),
    },
    ThemeDef {
        id: "fluent2-mica-light",
        name: "Windows 11 Fluent 2 Mica Light",
        spec_id: "windows-fluent2",
        shader_preset: "M_VuxMaster_Glass",
        artcraft_material: "mat_ceramic_matte",
        bg: OklchColor::new(0.95, 0.008, 4.35, 1.0),
        surface: OklchColor::new(0.99, 0.004, 4.35, 1.0),
        primary: OklchColor::new(0.45, 0.17, 4.35, 1.0),
        accent: OklchColor::new(0.46, 0.15, 3.90, 1.0),
        text: OklchColor::new(0.14, 0.01, 4.35, 1.0),
        border: OklchColor::new(0.55, 0.015, 4.35, 1.0),
    },
    ThemeDef {
        id: "macos-graphite-pro",
        name: "macOS Graphite Studio Pro",
        spec_id: "macos-hig",
        shader_preset: "M_VuxMaster_PBR",
        artcraft_material: "mat_anodized_chassis",
        bg: OklchColor::new(0.16, 0.008, 4.40, 1.0),
        surface: OklchColor::new(0.23, 0.010, 4.40, 1.0),
        primary: OklchColor::new(0.72, 0.16, 4.45, 1.0),
        accent: OklchColor::new(0.76, 0.14, 1.45, 1.0),
        text: OklchColor::new(0.95, 0.004, 4.40, 1.0),
        border: OklchColor::new(0.54, 0.012, 4.40, 1.0),
    },
    ThemeDef {
        id: "lcars-tng-classic",
        name: "LCARS Classic Amber & Lilac (TNG/Voyager)",
        spec_id: "lcars",
        shader_preset: "M_VuxMaster_LCARS",
        artcraft_material: "mat_lcars_console",
        bg: OklchColor::new(0.04, 0.005, 4.40, 1.0),
        surface: OklchColor::new(0.13, 0.015, 4.40, 1.0),
        primary: OklchColor::new(0.79, 0.17, 1.25, 1.0),
        accent: OklchColor::new(0.74, 0.16, 5.20, 1.0),
        text: OklchColor::new(0.92, 0.12, 1.30, 1.0),
        border: OklchColor::new(0.76, 0.14, 4.25, 1.0),
    },
    ThemeDef {
        id: "lcars-nemesis-blue",
        name: "LCARS Nemesis Tactical Ice Blue",
        spec_id: "lcars",
        shader_preset: "M_VuxMaster_LCARS",
        artcraft_material: "mat_lcars_console",
        bg: OklchColor::new(0.04, 0.01, 4.45, 1.0),
        surface: OklchColor::new(0.14, 0.03, 4.40, 1.0),
        primary: OklchColor::new(0.76, 0.14, 4.10, 1.0),
        accent: OklchColor::new(0.82, 0.15, 1.35, 1.0),
        text: OklchColor::new(0.95, 0.04, 4.10, 1.0),
        border: OklchColor::new(0.66, 0.16, 4.30, 1.0),
    },
    ThemeDef {
        id: "lcars-red-alert",
        name: "LCARS Red Alert Tactical Override",
        spec_id: "lcars",
        shader_preset: "M_VuxMaster_LCARS",
        artcraft_material: "mat_lcars_console",
        bg: OklchColor::new(0.06, 0.02, 0.45, 1.0),
        surface: OklchColor::new(0.16, 0.06, 0.45, 1.0),
        primary: OklchColor::new(0.64, 0.24, 0.45, 1.0),
        accent: OklchColor::new(0.84, 0.18, 1.30, 1.0),
        text: OklchColor::new(0.96, 0.05, 0.50, 1.0),
        border: OklchColor::new(0.68, 0.22, 0.45, 1.0),
    },
    ThemeDef {
        id: "flipper-orange-1bit",
        name: "Flipper Zero ST7567 Orange 1-Bit",
        spec_id: "flipper-zero",
        shader_preset: "M_VuxMaster_FlipperLCD",
        artcraft_material: "mat_oled_pixel_matrix",
        bg: OklchColor::new(1.0, 0.0, 0.0, 1.0),
        surface: OklchColor::new(1.0, 0.0, 0.0, 1.0),
        primary: OklchColor::new(0.0, 0.0, 0.0, 1.0),
        accent: OklchColor::new(0.0, 0.0, 0.0, 1.0),
        text: OklchColor::new(0.0, 0.0, 0.0, 1.0),
        border: OklchColor::new(0.0, 0.0, 0.0, 1.0),
    },
    ThemeDef {
        id: "eink-paper-highcontrast",
        name: "E-Ink Matte 4-Bit Electrophoretic",
        spec_id: "industrial-scada",
        shader_preset: "M_VuxMaster_PBR",
        artcraft_material: "mat_eink_paper",
        bg: OklchColor::new(0.90, 0.01, 1.65, 1.0),
        surface: OklchColor::new(0.95, 0.008, 1.65, 1.0),
        primary: OklchColor::new(0.20, 0.0, 0.0, 1.0),
        accent: OklchColor::new(0.38, 0.0, 0.0, 1.0),
        text: OklchColor::new(0.12, 0.0, 0.0, 1.0),
        border: OklchColor::new(0.28, 0.0, 0.0, 1.0),
    },
    ThemeDef {
        id: "automotive-night-amber",
        name: "Automotive & Aviation Night Cockpit",
        spec_id: "automotive-hmi",
        shader_preset: "M_VuxMaster_PBR",
        artcraft_material: "mat_carbon_tactical",
        bg: OklchColor::new(0.07, 0.01, 4.40, 1.0),
        surface: OklchColor::new(0.15, 0.02, 4.40, 1.0),
        primary: OklchColor::new(0.78, 0.17, 1.20, 1.0),
        accent: OklchColor::new(0.76, 0.16, 2.65, 1.0),
        text: OklchColor::new(0.96, 0.02, 1.30, 1.0),
        border: OklchColor::new(0.46, 0.08, 1.25, 1.0),
    },
    ThemeDef {
        id: "scada-iso-control",
        name: "ISA-101 High-Performance SCADA Slate",
        spec_id: "industrial-scada",
        shader_preset: "M_VuxMaster_PBR",
        artcraft_material: "mat_anodized_chassis",
        bg: OklchColor::new(0.22, 0.01, 4.30, 1.0),
        surface: OklchColor::new(0.30, 0.012, 4.30, 1.0),
        primary: OklchColor::new(0.74, 0.16, 3.80, 1.0),
        accent: OklchColor::new(0.76, 0.20, 1.35, 1.0),
        text: OklchColor::new(0.96, 0.005, 4.30, 1.0),
        border: OklchColor::new(0.50, 0.02, 4.30, 1.0),
    },
];

// ============================================================================
// 4. All 64 Atomic UI Elements (Across All 14 Specs + ArtCraft Primitives)
// ============================================================================

macro_rules! atomic {
    ($id:expr, $name:expr, $spec:expr, $cat:expr, $shape:ident, $mesh:expr, $shader:expr, $w:expr, $h:expr, $d:expr, $role:expr, $lbl:expr, $foc:expr, $flip:expr) => {
        AtomicDef {
            id: $id,
            name: $name,
            spec_id: $spec,
            category: $cat,
            shape: AtomicShapeKind::$shape,
            artcraft_mesh: $mesh,
            shader_preset: $shader,
            default_w: $w,
            default_h: $h,
            default_depth: $d,
            role: $role,
            default_label: $lbl,
            focusable: $foc,
            supports_flipper: $flip,
        }
    };
}

pub const ATOMICS: &[AtomicDef] = &[
    // --- W3C Web / HTML5 / ARIA (8) ---
    atomic!("web-button-primary", "Web Primary Button", "web-w3c", "Action", Panel, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 14.0, 4.2, 0.6, "button", "SUBMIT", true, true),
    atomic!("web-text-input", "Web Text Input", "web-w3c", "Input", Panel, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 20.0, 4.0, 0.4, "textbox", "INPUT VALUE", true, true),
    atomic!("web-checkbox", "Web Checkbox", "web-w3c", "Input", RoundedBox, "vux_prim_tactile_keycap", "M_VuxMaster_PBR", 4.0, 4.0, 0.6, "checkbox", "[X]", true, true),
    atomic!("web-radio", "Web Radio Control", "web-w3c", "Input", Sphere, "vux_prim_torus_dial", "M_VuxMaster_PBR", 4.0, 4.0, 0.6, "radio", "(O)", true, true),
    atomic!("web-range-slider", "Web Range Slider", "web-w3c", "Input", Capsule, "vux_prim_slider_rail", "M_VuxMaster_PBR", 22.0, 3.2, 0.8, "slider", "68%", true, true),
    atomic!("web-progress-bar", "Web Progress Meter", "web-w3c", "Feedback", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 22.0, 2.8, 0.5, "progressbar", "78%", false, true),
    atomic!("web-badge-pill", "Web Status Badge", "web-w3c", "Display", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 10.0, 3.0, 0.4, "status", "LIVE", false, true),
    atomic!("web-heading", "Web Semantic Heading", "web-w3c", "Typography", TextOnly, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 26.0, 4.0, 0.2, "heading", "VECTORUX", false, true),
    // --- Android Material Design 3 (6) ---
    atomic!("m3-fab-extended", "M3 Extended FAB", "android-m3", "Action", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 16.0, 5.2, 1.0, "button", "+ CREATE", true, true),
    atomic!("m3-tonal-button", "M3 Filled Tonal Button", "android-m3", "Action", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 14.0, 4.4, 0.6, "button", "CONFIRM", true, true),
    atomic!("m3-filter-chip", "M3 Filter Chip", "android-m3", "Selection", Panel, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 11.0, 3.4, 0.4, "option", "FILTER", true, true),
    atomic!("m3-switch", "M3 Toggle Switch", "android-m3", "Selection", Capsule, "vux_prim_slider_rail", "M_VuxMaster_PBR", 8.5, 4.2, 0.8, "switch", "ON", true, true),
    atomic!("m3-outlined-field", "M3 Outlined TextField", "android-m3", "Input", Panel, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 22.0, 4.8, 0.4, "textbox", "SEARCH", true, true),
    atomic!("m3-segmented-btn", "M3 Segmented Button", "android-m3", "Selection", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 20.0, 4.2, 0.6, "radiogroup", "DAY|WK", true, true),
    // --- Apple iOS HIG (5) ---
    atomic!("ios-dynamic-island", "iOS Dynamic Island Pill", "ios-hig", "System", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_Glass", 16.0, 3.6, 0.8, "status", "LIVE REC", false, true),
    atomic!("ios-glass-button", "iOS Liquid Glass Button", "ios-hig", "Action", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_Glass", 15.0, 4.4, 0.7, "button", "CONTINUE", true, true),
    atomic!("ios-toggle-switch", "iOS Spring Toggle", "ios-hig", "Selection", Capsule, "vux_prim_slider_rail", "M_VuxMaster_Glass", 8.0, 4.0, 0.7, "switch", "ACTIVE", true, true),
    atomic!("ios-segmented-ctrl", "iOS Segmented Control", "ios-hig", "Navigation", Panel, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 22.0, 3.8, 0.5, "tablist", "A | B | C", true, true),
    atomic!("ios-activity-ring", "iOS Activity Ring", "ios-hig", "DataViz", Torus, "vux_prim_torus_dial", "M_VuxMaster_Glass", 10.0, 10.0, 1.0, "progressbar", "88%", false, true),
    // --- Apple visionOS & AR Spatial (5) ---
    atomic!("visionos-glass-pill", "visionOS Floating Pill", "visionos-ar", "Spatial", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_Glass", 18.0, 4.8, 1.4, "button", "SPATIAL", true, false),
    atomic!("visionos-gaze-orb", "visionOS Gaze Pin Orb", "visionos-ar", "Spatial", Sphere, "vux_prim_holo_pedestal", "M_VuxMaster_Glass", 7.0, 7.0, 2.2, "button", "PIN", true, false),
    atomic!("ar-waypoint-beacon", "AR Field Waypoint Pin", "visionos-ar", "Spatial", Torus, "vux_prim_torus_dial", "M_VuxMaster_Hologram", 9.0, 9.0, 1.6, "status", "240M NE", false, true),
    atomic!("ar-depth-badge", "AR Depth Telemetry Tag", "visionos-ar", "Spatial", Panel, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 14.0, 3.8, 1.2, "status", "1.50M", false, true),
    atomic!("ar-passthrough-plate", "AR Translucent Slate", "visionos-ar", "Spatial", QuadPanel, "vux_prim_curved_visor", "M_VuxMaster_Glass", 24.0, 14.0, 1.0, "region", "AR GLASS", false, false),
    // --- Meta Horizon / OpenXR VR (5) ---
    atomic!("vr-poke-button", "OpenXR 3D Poke Button", "openxr-vr", "VR Control", RoundedBox, "vux_prim_tactile_keycap", "M_VuxMaster_Hologram", 12.0, 5.4, 2.4, "button", "POKE", true, false),
    atomic!("vr-holo-reticle", "OpenXR Targeting Reticle", "openxr-vr", "VR HUD", Torus, "vux_prim_torus_dial", "M_VuxMaster_Hologram", 11.0, 11.0, 1.8, "img", "LOCK", true, true),
    atomic!("vr-curved-slab", "OpenXR Curved Wing Panel", "openxr-vr", "VR Surface", QuadPanel, "vux_prim_curved_visor", "M_VuxMaster_Hologram", 20.0, 14.0, 1.6, "region", "VR WING", false, false),
    atomic!("vr-holo-pedestal", "OpenXR Stage Pedestal", "openxr-vr", "VR Surface", Torus, "vux_prim_holo_pedestal", "M_VuxMaster_Hologram", 16.0, 16.0, 2.0, "img", "STAGE", false, false),
    atomic!("vr-laser-ray", "OpenXR Raycast Beam", "openxr-vr", "VR Pointer", DividerLine, "vux_prim_slider_rail", "M_VuxMaster_Hologram", 20.0, 1.2, 0.8, "presentation", "", false, true),
    // --- Windows 11 Fluent 2 (4) ---
    atomic!("fluent-accent-btn", "Fluent 2 Accent Button", "windows-fluent2", "Action", Panel, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 15.0, 4.0, 0.6, "button", "APPLY", true, true),
    atomic!("fluent-mica-card", "Fluent 2 Mica Card", "windows-fluent2", "Surface", Panel, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 22.0, 12.0, 0.7, "region", "MICA CARD", false, true),
    atomic!("fluent-infobar", "Fluent 2 InfoBar", "windows-fluent2", "Feedback", Panel, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 34.0, 4.4, 0.6, "alert", "SYNC OK", false, true),
    atomic!("fluent-expander", "Fluent 2 Expander Row", "windows-fluent2", "Container", Panel, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 26.0, 5.0, 0.5, "button", "DETAILS v", true, true),
    // --- macOS HIG (4) ---
    atomic!("macos-traffic-lights", "macOS Window Controls", "macos-hig", "Chrome", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 8.0, 2.4, 0.5, "toolbar", "O O O", true, true),
    atomic!("macos-push-btn", "macOS Push Button", "macos-hig", "Action", Panel, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 13.0, 3.6, 0.5, "button", "EXPORT", true, true),
    atomic!("macos-source-row", "macOS Sidebar Row", "macos-hig", "Navigation", Panel, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 14.0, 3.4, 0.4, "treeitem", "PROJECTS", true, true),
    atomic!("macos-color-well", "macOS OKLCH Color Well", "macos-hig", "Input", ColorSlice, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 10.0, 5.0, 0.5, "img", "OKLCH", true, false),
    // --- VectorUX OS Linux (4) ---
    atomic!("vux-dock-pill", "VectorUX OS Dock Icon", "vux-linux", "Desktop", RoundedBox, "vux_prim_tactile_keycap", "M_VuxMaster_PBR", 5.2, 5.2, 1.0, "button", "TERM", true, true),
    atomic!("vux-win-titlebar", "VectorUX OS Titlebar", "vux-linux", "Chrome", Panel, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 30.0, 3.4, 0.6, "banner", "VUX SHELL", false, true),
    atomic!("vux-xray-toggle", "VectorUX F2 X-Ray Chip", "vux-linux", "System", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_Wireframe", 14.0, 3.4, 0.6, "switch", "F2 X-RAY", true, true),
    atomic!("vux-sparkline", "VectorUX Analytical Wave", "vux-linux", "Telemetry", CurveWave, "vux_prim_slider_rail", "M_VuxMaster_Hologram", 24.0, 7.0, 0.5, "img", "CPU 12%", false, true),
    // --- Star Trek LCARS (6) ---
    atomic!("lcars-elbow-tl", "LCARS Top-Left Elbow", "lcars", "LCARS Frame", LcarsElbow, "vux_prim_lcars_elbow", "M_VuxMaster_LCARS", 24.0, 9.0, 1.0, "banner", "LCARS 47", false, true),
    atomic!("lcars-pill-cmd", "LCARS Command Pill", "lcars", "LCARS Action", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_LCARS", 14.0, 4.2, 0.9, "button", "47-291", true, true),
    atomic!("lcars-endcap", "LCARS Asymmetric Endcap", "lcars", "LCARS Frame", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_LCARS", 8.0, 3.8, 0.9, "presentation", "09", false, true),
    atomic!("lcars-alert-bar", "LCARS Alert Status Bar", "lcars", "LCARS Alert", Panel, "vux_prim_beveled_panel", "M_VuxMaster_LCARS", 26.0, 3.8, 0.8, "alert", "RED ALERT", true, true),
    atomic!("lcars-sensor-arc", "LCARS Sensor Sweep Arc", "lcars", "LCARS Viz", ArcGauge, "vux_prim_torus_dial", "M_VuxMaster_LCARS", 14.0, 14.0, 0.8, "img", "SECTOR 001", false, true),
    atomic!("lcars-numeric-block", "LCARS Telemetry Readout", "lcars", "LCARS Data", Panel, "vux_prim_beveled_panel", "M_VuxMaster_LCARS", 16.0, 6.0, 0.6, "status", "WARP 9.6", false, true),
    // --- Flipper Zero Class 1A 1-Bit (5) ---
    atomic!("flipper-status-bar", "Flipper 1-Bit Status Bar", "flipper-zero", "Embedded", Panel, "vux_prim_beveled_panel", "M_VuxMaster_FlipperLCD", 40.0, 4.2, 0.3, "banner", "BAT 98% SD", false, true),
    atomic!("flipper-menu-row", "Flipper Focus Menu Row", "flipper-zero", "Embedded", Panel, "vux_prim_beveled_panel", "M_VuxMaster_FlipperLCD", 34.0, 4.6, 0.3, "menuitem", "> SUB-GHZ", true, true),
    atomic!("flipper-dpad-hint", "Flipper D-Pad Key Pill", "flipper-zero", "Embedded", Capsule, "vux_prim_tactile_keycap", "M_VuxMaster_FlipperLCD", 14.0, 3.6, 0.4, "button", "[OK] SCAN", true, true),
    atomic!("flipper-freq-gauge", "Flipper RF Frequency Arc", "flipper-zero", "Embedded", ArcGauge, "vux_prim_torus_dial", "M_VuxMaster_FlipperLCD", 14.0, 10.0, 0.3, "meter", "433.92", false, true),
    atomic!("flipper-signal-wave", "Flipper ASK/FSK Waveform", "flipper-zero", "Embedded", CurveWave, "vux_prim_slider_rail", "M_VuxMaster_FlipperLCD", 30.0, 7.0, 0.3, "img", "RSSI -42", false, true),
    // --- GNOME Adwaita / KDE Kirigami (3) ---
    atomic!("adw-action-row", "Adwaita ActionRow", "linux-hig", "Preferences", Panel, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 26.0, 4.8, 0.4, "listitem", "NETWORK", true, true),
    atomic!("adw-pill-btn", "Adwaita Suggested Pill", "linux-hig", "Action", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 15.0, 4.2, 0.5, "button", "APPLY", true, true),
    atomic!("kirigami-drawer-btn", "Kirigami Drawer Handle", "linux-hig", "Navigation", Panel, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 12.0, 4.0, 0.5, "button", "MENU", true, true),
    // --- Automotive HMI & Aviation EFIS (3) ---
    atomic!("auto-speed-dial", "Automotive Speedometer", "automotive-hmi", "Cluster", ArcGauge, "vux_prim_torus_dial", "M_VuxMaster_PBR", 15.0, 15.0, 1.0, "meter", "118 KMH", false, true),
    atomic!("auto-rotary-knob", "Automotive HVAC Encoder", "automotive-hmi", "Control", Torus, "vux_prim_knob_encoder", "M_VuxMaster_PBR", 10.0, 10.0, 2.0, "slider", "21.5 C", true, true),
    atomic!("efis-horizon-bar", "EFIS Pitch Horizon Line", "automotive-hmi", "Aviation", DividerLine, "vux_prim_slider_rail", "M_VuxMaster_Hologram", 24.0, 2.0, 0.6, "img", "FL350", false, true),
    // --- watchOS / Wear OS (3) ---
    atomic!("watch-complication", "Watch Circular Complication", "wearable-watch", "Wearable", Torus, "vux_prim_torus_dial", "M_VuxMaster_PBR", 11.0, 11.0, 0.9, "status", "72 BPM", true, true),
    atomic!("watch-action-pill", "Watch Full-Width Pill", "wearable-watch", "Wearable", Capsule, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 20.0, 4.6, 0.7, "button", "START", true, true),
    atomic!("watch-crown-tick", "Watch Crown Detent", "wearable-watch", "Wearable", RoundedBox, "vux_prim_knob_encoder", "M_VuxMaster_PBR", 4.0, 8.0, 1.2, "slider", "SCROLL", true, true),
    // --- Industrial SCADA / Braille / E-Ink / Plotter (3) ---
    atomic!("scada-alarm-tile", "ISA-101 Alarm Annunciator", "industrial-scada", "SCADA", Panel, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 16.0, 5.2, 0.6, "alert", "ALM HI", true, true),
    atomic!("scada-valve-symbol", "SCADA Flow Valve Node", "industrial-scada", "SCADA", Torus, "vux_prim_knob_encoder", "M_VuxMaster_PBR", 10.0, 10.0, 1.2, "switch", "V-104", true, true),
    atomic!("plotter-blueprint-box", "HPGL/Braille Vector Frame", "industrial-scada", "Plotter/TTY", QuadPanel, "vux_prim_beveled_panel", "M_VuxMaster_Wireframe", 28.0, 16.0, 0.2, "region", "ISO A4", false, true),
];

// ============================================================================
// 5. All 48 Composed Artifacts (Molecules & Organisms)
// ============================================================================

macro_rules! artifact {
    ($id:expr, $name:expr, $spec:expr, $cat:expr, $pat:ident, $mesh:expr, $shader:expr, $w:expr, $h:expr, $d:expr, $lbl:expr, $flip:expr) => {
        ArtifactDef {
            id: $id,
            name: $name,
            spec_id: $spec,
            category: $cat,
            pattern: ArtifactPattern::$pat,
            artcraft_mesh: $mesh,
            shader_preset: $shader,
            default_w: $w,
            default_h: $h,
            default_depth: $d,
            label: $lbl,
            supports_flipper: $flip,
        }
    };
}

pub const ARTIFACTS: &[ArtifactDef] = &[
    // Web W3C (6)
    artifact!("art-web-navbar", "W3C Top Navigation Bar", "web-w3c", "Navigation", HeaderBar, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 44.0, 5.0, 0.6, "WEB NAV", true),
    artifact!("art-web-card", "W3C Hero Action Card", "web-w3c", "Surface", CardWithAction, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 22.0, 14.0, 0.8, "ANALYTICS", true),
    artifact!("art-web-modal", "W3C Accessible Dialog Modal", "web-w3c", "Overlay", ModalDialog, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 26.0, 16.0, 2.0, "CONFIRM ACTION", true),
    artifact!("art-web-datatable", "W3C Semantic Data Table", "web-w3c", "Data", DataTable3x3, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 34.0, 16.0, 0.5, "METRICS TABLE", true),
    artifact!("art-web-search", "W3C Command Search Bar", "web-w3c", "Input", SearchBar, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 30.0, 4.6, 0.6, "SEARCH DOCS", true),
    artifact!("art-web-tabs", "W3C ARIA Tab Strip", "web-w3c", "Navigation", TabStrip, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 32.0, 4.4, 0.5, "OVERVIEW", true),
    // Android M3 (4)
    artifact!("art-m3-topappbar", "M3 Top App Bar", "android-m3", "Navigation", HeaderBar, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 38.0, 5.2, 0.6, "MATERIAL 3", true),
    artifact!("art-m3-bottomnav", "M3 Bottom Navigation Bar", "android-m3", "Navigation", BottomNavBar, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 38.0, 5.4, 0.7, "HOME EXPLORE", true),
    artifact!("art-m3-card", "M3 Elevated Tonal Card", "android-m3", "Surface", CardWithAction, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 24.0, 14.0, 1.0, "DYNAMIC YOU", true),
    artifact!("art-m3-snackbar", "M3 Action Snackbar", "android-m3", "Feedback", ToastBanner, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 32.0, 4.6, 1.2, "SAVED UNDO", true),
    // iOS HIG (4)
    artifact!("art-ios-navbar", "iOS Large Title NavBar", "ios-hig", "Navigation", HeaderBar, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 38.0, 5.6, 0.6, "SUMMARY", true),
    artifact!("art-ios-tabbar", "iOS Vibrancy Tab Bar", "ios-hig", "Navigation", BottomNavBar, "vux_prim_capsule_pill", "M_VuxMaster_Glass", 38.0, 5.2, 0.7, "TODAY SHARE", true),
    artifact!("art-ios-sheet", "iOS Modal Glass Sheet", "ios-hig", "Overlay", ModalDialog, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 28.0, 18.0, 1.8, "CONTROL", true),
    artifact!("art-ios-health-card", "iOS Activity Ring Card", "ios-hig", "DataViz", RadialClusterGauge, "vux_prim_torus_dial", "M_VuxMaster_Glass", 22.0, 16.0, 1.0, "MOVE 88%", true),
    // visionOS AR (3)
    artifact!("art-visionos-ornament", "visionOS Floating Ornament Bar", "visionos-ar", "Spatial", SpatialOrnamentBar, "vux_prim_capsule_pill", "M_VuxMaster_Glass", 34.0, 5.2, 2.2, "PLAY PAUSE 3D", false),
    artifact!("art-visionos-window", "visionOS Volumetric Glass Pane", "visionos-ar", "Spatial", CardWithAction, "vux_prim_curved_visor", "M_VuxMaster_Glass", 32.0, 20.0, 1.8, "SPATIAL VIEW", false),
    artifact!("art-ar-hud-bar", "AR Optical Waypoint Strip", "visionos-ar", "Spatial", HeaderBar, "vux_prim_curved_visor", "M_VuxMaster_Hologram", 40.0, 4.8, 1.6, "HDG 042 NE", true),
    // OpenXR VR (4)
    artifact!("art-vr-left-wing", "OpenXR Curved Left Wing", "openxr-vr", "VR Spatial", CurvedHudWing, "vux_prim_curved_visor", "M_VuxMaster_Hologram", 18.0, 22.0, 2.4, "SYSTEMS", false),
    artifact!("art-vr-right-wing", "OpenXR Curved Right Wing", "openxr-vr", "VR Spatial", CurvedHudWing, "vux_prim_curved_visor", "M_VuxMaster_Hologram", 18.0, 22.0, 2.4, "SENSORS", false),
    artifact!("art-vr-wrist-palette", "OpenXR Diegetic Wrist Palette", "openxr-vr", "VR Control", SpatialOrnamentBar, "vux_prim_holo_pedestal", "M_VuxMaster_Hologram", 26.0, 6.0, 2.0, "GRAB TELEPORT", false),
    artifact!("art-vr-radial-pie", "OpenXR Radial Pie Wheel", "openxr-vr", "VR Control", RadialClusterGauge, "vux_prim_torus_dial", "M_VuxMaster_Hologram", 18.0, 18.0, 2.2, "TOOLS", false),
    // Windows 11 Fluent 2 (4)
    artifact!("art-fluent-navview", "Fluent 2 NavigationView Rail", "windows-fluent2", "Navigation", SideNavRail, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 12.0, 24.0, 0.7, "HOME LIB SIM", true),
    artifact!("art-fluent-cmdbar", "Fluent 2 CommandBar", "windows-fluent2", "Action", HeaderBar, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 42.0, 4.8, 0.6, "NEW SAVE RUN", true),
    artifact!("art-fluent-inspector", "Fluent 2 Property Inspector", "windows-fluent2", "Inspector", PropertyInspector, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 16.0, 22.0, 0.8, "PROPERTIES", true),
    artifact!("art-fluent-dialog", "Fluent 2 ContentDialog", "windows-fluent2", "Overlay", ModalDialog, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 28.0, 15.0, 1.8, "DEPLOY BUILD", true),
    // macOS HIG (3)
    artifact!("art-macos-toolbar", "macOS Unified Title Toolbar", "macos-hig", "Chrome", HeaderBar, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 44.0, 4.8, 0.6, "STUDIO PRO", true),
    artifact!("art-macos-sidebar", "macOS Translucent Source List", "macos-hig", "Navigation", SideNavRail, "vux_prim_beveled_panel", "M_VuxMaster_Glass", 12.0, 24.0, 0.6, "LAYERS ASSETS", true),
    artifact!("art-macos-inspector", "macOS Right Inspector Pane", "macos-hig", "Inspector", PropertyInspector, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 15.0, 24.0, 0.6, "INSPECTOR", true),
    // VectorUX OS Linux (4)
    artifact!("art-vux-topbar", "VectorUX OS Top Status Bar", "vux-linux", "Desktop", HeaderBar, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 46.0, 3.8, 0.5, "VUX OS 2.1", true),
    artifact!("art-vux-dock", "VectorUX OS Launcher Dock", "vux-linux", "Desktop", BottomNavBar, "vux_prim_capsule_pill", "M_VuxMaster_Glass", 34.0, 5.2, 1.0, "TERM WEB CODE", true),
    artifact!("art-vux-terminal", "VectorUX OS Pure-Vector Bash", "vux-linux", "App", TerminalPane, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 28.0, 16.0, 0.8, "VUX@LINUX $", true),
    artifact!("art-vux-sysmon", "VectorUX OS Live SysMon", "vux-linux", "App", DataTable3x3, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 28.0, 16.0, 0.8, "CPU 0% 13MB", true),
    // Star Trek LCARS (4)
    artifact!("art-lcars-header", "LCARS Master Elbow Header", "lcars", "LCARS Frame", LcarsElbowFrame, "vux_prim_lcars_elbow", "M_VuxMaster_LCARS", 44.0, 10.0, 1.2, "LCARS OPS 47", true),
    artifact!("art-lcars-sidebar", "LCARS Left Control Column", "lcars", "LCARS Nav", SideNavRail, "vux_prim_capsule_pill", "M_VuxMaster_LCARS", 12.0, 22.0, 1.0, "NAV TAC ENG", true),
    artifact!("art-lcars-tactical", "LCARS Sensor Tactical Sweep", "lcars", "LCARS Viz", LcarsTacticalSweep, "vux_prim_torus_dial", "M_VuxMaster_LCARS", 24.0, 16.0, 1.0, "LONG RANGE", true),
    artifact!("art-lcars-matrix", "LCARS Telemetry Data Matrix", "lcars", "LCARS Data", DataTable3x3, "vux_prim_beveled_panel", "M_VuxMaster_LCARS", 28.0, 14.0, 0.8, "WARP CORE", true),
    // Flipper Zero Class 1A (4)
    artifact!("art-flipper-submenu", "Flipper Zero Submenu View", "flipper-zero", "Embedded", FlipperSubmenu, "vux_prim_flipper_chassis", "M_VuxMaster_FlipperLCD", 40.0, 22.0, 0.4, "SUB-GHZ NFC", true),
    artifact!("art-flipper-dialog", "Flipper Zero Confirm Dialog", "flipper-zero", "Embedded", FlipperDialog, "vux_prim_flipper_chassis", "M_VuxMaster_FlipperLCD", 38.0, 20.0, 0.4, "EMULATE KEY?", true),
    artifact!("art-flipper-header", "Flipper Zero Status Banner", "flipper-zero", "Embedded", HeaderBar, "vux_prim_beveled_panel", "M_VuxMaster_FlipperLCD", 42.0, 4.4, 0.3, "VUX 1-BIT 98%", true),
    artifact!("art-flipper-gauge", "Flipper Zero RF Signal Gauge", "flipper-zero", "Embedded", RadialClusterGauge, "vux_prim_torus_dial", "M_VuxMaster_FlipperLCD", 26.0, 16.0, 0.3, "433.92 MHZ", true),
    // GNOME / KDE Linux HIG (2)
    artifact!("art-adw-headerbar", "GNOME Adwaita HeaderBar", "linux-hig", "Chrome", HeaderBar, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 42.0, 4.8, 0.5, "SETTINGS", true),
    artifact!("art-adw-prefs", "GNOME Preferences Group", "linux-hig", "Settings", PropertyInspector, "vux_prim_beveled_panel", "M_VuxMaster_PBR", 28.0, 18.0, 0.5, "DISPLAY", true),
    // Automotive & Aviation (2)
    artifact!("art-auto-cluster", "Automotive Dual Dial Cluster", "automotive-hmi", "Cockpit", RadialClusterGauge, "vux_prim_torus_dial", "M_VuxMaster_PBR", 36.0, 18.0, 1.2, "118 KMH", true),
    artifact!("art-efis-pfd", "Aviation EFIS Horizon PFD", "automotive-hmi", "Aviation", HorizonPfd, "vux_prim_curved_visor", "M_VuxMaster_Hologram", 34.0, 22.0, 1.0, "ALT 35000", true),
    // Wearable Watch (2)
    artifact!("art-watch-face", "Watch Circular Complication Dial", "wearable-watch", "Wearable", WatchComplication, "vux_prim_torus_dial", "M_VuxMaster_PBR", 24.0, 24.0, 1.0, "10:09 72BPM", true),
    artifact!("art-watch-toast", "Watch Glance Alert Pill", "wearable-watch", "Wearable", ToastBanner, "vux_prim_capsule_pill", "M_VuxMaster_PBR", 22.0, 5.0, 0.8, "PACE 4:32", true),
    // Industrial SCADA / Braille / E-Ink / Plotter (2)
    artifact!("art-scada-loop", "SCADA PID Reactor Control Loop", "industrial-scada", "SCADA", ScadaLoopNode, "vux_prim_knob_encoder", "M_VuxMaster_PBR", 34.0, 18.0, 1.0, "P-101 84 PSI", true),
    artifact!("art-braille-banner", "Class 0 Braille TUI Frame", "industrial-scada", "Accessibility", TerminalPane, "vux_prim_beveled_panel", "M_VuxMaster_Wireframe", 38.0, 18.0, 0.2, "TTY 80X24", true),
];

// ============================================================================
// 6. All 24 Complete Ready-to-Run Multi-Domain Templates
// ============================================================================

pub const TEMPLATES: &[TemplateDef] = &[
    TemplateDef { id: "web-saas-dashboard", name: "W3C Web SaaS Analytics Dashboard", spec_id: "web-w3c", theme_id: "vux-aurora-light", default_hardware: "web-browser", mode_hint: BuilderMode::Craft, orthographic: true, description: "WCAG AAA enterprise KPI dashboard with semantic header, sidebar, data table, and action controls." },
    TemplateDef { id: "web-ecommerce-storefront", name: "W3C Web Responsive Storefront", spec_id: "web-w3c", theme_id: "vux-aurora-light", default_hardware: "web-browser", mode_hint: BuilderMode::Play, orthographic: true, description: "Zero-raster analytical product showcase, search bar, price cards, and checkout CTA." },
    TemplateDef { id: "web-docs-ide", name: "W3C Web Technical Docs & Formula Studio", spec_id: "web-w3c", theme_id: "vux-aurora-dark", default_hardware: "web-browser", mode_hint: BuilderMode::Engineer, orthographic: true, description: "Split documentation tree, equation inspector, and live analytical waveform surface." },
    TemplateDef { id: "android-m3-home", name: "Android Material 3 Expressive Home", spec_id: "android-m3", theme_id: "material3-tonal-indigo", default_hardware: "android-phone", mode_hint: BuilderMode::Craft, orthographic: true, description: "Material You tonal elevation cards, 48dp chips, extended FAB, and bottom navigation bar." },
    TemplateDef { id: "android-m3-settings", name: "Android Material 3 Dynamic Settings", spec_id: "android-m3", theme_id: "material3-expressive-emerald", default_hardware: "android-phone", mode_hint: BuilderMode::Craft, orthographic: true, description: "Dynamic color switches, sliders, and segmented preference rows." },
    TemplateDef { id: "ios-hig-control-center", name: "iOS HIG Liquid Glass Control Center", spec_id: "ios-hig", theme_id: "ios-liquid-glass-dark", default_hardware: "ios-iphone", mode_hint: BuilderMode::Craft, orthographic: true, description: "Dynamic Island pill, translucent glass control tiles, brightness slider, and focus toggles." },
    TemplateDef { id: "ios-hig-health-app", name: "iOS HIG Health & Activity Rings", spec_id: "ios-hig", theme_id: "ios-liquid-glass-light", default_hardware: "ios-iphone", mode_hint: BuilderMode::Play, orthographic: true, description: "Grouped inset cards, Torus activity rings, heart-rate sparkline, and vibrancy tab bar." },
    TemplateDef { id: "visionos-spatial-cinema", name: "visionOS Spatial AR Glass Workspace", spec_id: "visionos-ar", theme_id: "visionos-spatial-glass", default_hardware: "visionos-ar", mode_hint: BuilderMode::Craft, orthographic: false, description: "Floating glass main volume, 60pt gaze-and-pinch targets, and bottom spatial ornament bar." },
    TemplateDef { id: "ar-hud-navigation", name: "Augmented Reality Field Navigation HUD", spec_id: "visionos-ar", theme_id: "openxr-cyber-holo", default_hardware: "visionos-ar", mode_hint: BuilderMode::Engineer, orthographic: false, description: "Optical see-through heading compass, waypoint beacon, and distance telemetry pills." },
    TemplateDef { id: "vr-openxr-command-deck", name: "OpenXR Curved 3-Panel VR Workstation", spec_id: "openxr-vr", theme_id: "openxr-cyber-holo", default_hardware: "openxr-vr", mode_hint: BuilderMode::Engineer, orthographic: false, description: "Curved left/center/right spatial HUD wings with +-30 deg comfort FOV and zero Z-buffer BSP." },
    TemplateDef { id: "vr-diegetic-cockpit", name: "OpenXR Diegetic 3D Mech Cockpit", spec_id: "openxr-vr", theme_id: "openxr-cyber-holo", default_hardware: "openxr-vr", mode_hint: BuilderMode::Engineer, orthographic: false, description: "3D targeting torus reticle, ballistic trajectory curve, shield telemetry, and wrist palette." },
    TemplateDef { id: "lcars-bridge-ops", name: "LCARS Starship Bridge Operations Deck", spec_id: "lcars", theme_id: "lcars-tng-classic", default_hardware: "lcars-console", mode_hint: BuilderMode::Craft, orthographic: true, description: "Authentic Okuda swept elbows, left control column, tactical sweep arc, and Red Alert state." },
    TemplateDef { id: "lcars-engineering-warp", name: "LCARS Main Engineering Warp Matrix", spec_id: "lcars", theme_id: "lcars-nemesis-blue", default_hardware: "lcars-console", mode_hint: BuilderMode::Engineer, orthographic: false, description: "Warp core plasma harmonic curve, dilation matrix, and interactive Red Alert override." },
    TemplateDef { id: "flipper-zero-launcher", name: "Flipper Zero 128x64 1-Bit Launcher", spec_id: "flipper-zero", theme_id: "flipper-orange-1bit", default_hardware: "flipper-zero", mode_hint: BuilderMode::Engineer, orthographic: true, description: "Class 1A Q16.16 1-bit launcher with status bar, D-Pad focus submenu (Sub-GHz/NFC/RFID/GPIO)." },
    TemplateDef { id: "flipper-zero-analyzer", name: "Flipper Zero 128x64 RF Analyzer", spec_id: "flipper-zero", theme_id: "flipper-orange-1bit", default_hardware: "flipper-zero", mode_hint: BuilderMode::Engineer, orthographic: true, description: "Class 1A live 433.92 MHz frequency gauge, RSSI waveform curve, and 5x7 Nyquist readouts." },
    TemplateDef { id: "vux-linux-desktop", name: "VectorUX OS Aurora Linux Desktop", spec_id: "vux-linux", theme_id: "vux-aurora-dark", default_hardware: "vectorux-linux", mode_hint: BuilderMode::Craft, orthographic: true, description: "Full pure-vector /dev/fb0 Linux shell: top bar, Bash terminal, System Monitor, and launcher dock." },
    TemplateDef { id: "vux-linux-sysmon", name: "VectorUX OS Kernel & BSP Monitor", spec_id: "vux-linux", theme_id: "vux-aurora-dark", default_hardware: "vectorux-linux", mode_hint: BuilderMode::Engineer, orthographic: false, description: "Real-time 0% idle CPU, 13.5 MB RSS, 0 B Z-buffer telemetry with F2 X-Ray wireframe switch." },
    TemplateDef { id: "windows-fluent-studio", name: "Windows 11 Fluent 2 Mica Studio", spec_id: "windows-fluent2", theme_id: "fluent2-mica-dark", default_hardware: "windows-desktop", mode_hint: BuilderMode::Craft, orthographic: true, description: "WinUI 3 CommandBar, NavigationView rail, Mica cards, InfoBar, and Property Inspector." },
    TemplateDef { id: "macos-pro-inspector", name: "macOS HIG Pro Creative Inspector", spec_id: "macos-hig", theme_id: "macos-graphite-pro", default_hardware: "windows-desktop", mode_hint: BuilderMode::Craft, orthographic: true, description: "Unified toolbar with traffic lights, source list sidebar, OKLCH color well, and inspector." },
    TemplateDef { id: "gnome-adwaita-prefs", name: "GNOME Adwaita Linux Preferences", spec_id: "linux-hig", theme_id: "vux-aurora-light", default_hardware: "vectorux-linux", mode_hint: BuilderMode::Craft, orthographic: true, description: "HeaderBar, NavigationSplitView, ActionRows, and suggested pill apply controls." },
    TemplateDef { id: "auto-cockpit-cluster", name: "Automotive Digital Instrument Cluster", spec_id: "automotive-hmi", theme_id: "automotive-night-amber", default_hardware: "windows-desktop", mode_hint: BuilderMode::Craft, orthographic: true, description: "ISO 15005 dual speed/power arc dials, gear indicator, and 64dp climate rotary controls." },
    TemplateDef { id: "aviation-efis-pfd", name: "Aviation ARINC 661 Glass Cockpit PFD", spec_id: "automotive-hmi", theme_id: "automotive-night-amber", default_hardware: "windows-desktop", mode_hint: BuilderMode::Engineer, orthographic: false, description: "Artificial horizon pitch ladder, airspeed/altitude tapes, heading torus, and flight director." },
    TemplateDef { id: "wearable-watch-complications", name: "WatchOS / Wear OS Circular Dial", spec_id: "wearable-watch", theme_id: "vux-aurora-dark", default_hardware: "wearable-watch", mode_hint: BuilderMode::Play, orthographic: true, description: "Circular safe-area activity rings, 72 BPM heart metric, and full-width crown action pill." },
    TemplateDef { id: "scada-industrial-plant", name: "ISA-101 SCADA Control & Braille/Plotter", spec_id: "industrial-scada", theme_id: "scada-iso-control", default_hardware: "braille-tty", mode_hint: BuilderMode::Engineer, orthographic: true, description: "High-performance reactor flow loop, alarm annunciators, and Class 0/2 Braille & HPGL parity." },
];

// ============================================================================
// 7. Lookup & Query Helpers
// ============================================================================

pub fn all_ui_specs() -> &'static [UiSpecDef] {
    UI_SPECS
}

pub fn all_themes() -> &'static [ThemeDef] {
    THEMES
}

pub fn all_atomics() -> &'static [AtomicDef] {
    ATOMICS
}

pub fn all_artifacts() -> &'static [ArtifactDef] {
    ARTIFACTS
}

pub fn all_templates() -> &'static [TemplateDef] {
    TEMPLATES
}

pub fn find_spec(id: &str) -> Option<&'static UiSpecDef> {
    UI_SPECS.iter().find(|s| s.id == id)
}

pub fn find_theme(id: &str) -> Option<&'static ThemeDef> {
    THEMES.iter().find(|t| t.id == id)
}

pub fn find_atomic(id: &str) -> Option<&'static AtomicDef> {
    ATOMICS.iter().find(|a| a.id == id)
}

pub fn find_artifact(id: &str) -> Option<&'static ArtifactDef> {
    ARTIFACTS.iter().find(|a| a.id == id)
}

pub fn find_template(id: &str) -> Option<&'static TemplateDef> {
    TEMPLATES.iter().find(|t| t.id == id)
}

// ============================================================================
// 8. Canonical Geometry, Node & Subgraph Builders
// ============================================================================

#[inline]
fn lib_camera(orthographic: bool) -> Camera3D {
    Camera3D {
        eye: Vec3::new(0.0, 0.0, 36.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: 2.0 * atan_f64(0.5),
        z_near: 0.5,
        z_far: 200.0,
        zoom: 1.0,
        orthographic,
    }
}

#[inline]
fn solid_mat(fill: OklchColor, stroke: OklchColor, stroke_w: f64, opaque: bool) -> MaterialStyle {
    MaterialStyle {
        fill: PaintStyle::Solid(fill),
        stroke: PaintStyle::Solid(stroke),
        stroke_width: stroke_w,
        bevel_radius: 0.12,
        sdf_feather: 0.05,
        clip_id: None,
        mask_id: None,
        opaque,
        zero_thickness_cull: false,
    }
}

#[inline]
fn font_for_spec(spec_id: &str, size_em: f64, weight: u16) -> FontStyle {
    let mode = if spec_id == "flipper-zero" || spec_id == "industrial-scada" {
        FontMode::Mode1MinkowskiStroke
    } else {
        #[cfg(feature = "font-mode2")]
        {
            FontMode::Mode2MultiMasterClosed
        }
        #[cfg(not(feature = "font-mode2"))]
        {
            FontMode::Mode1MinkowskiStroke
        }
    };
    FontStyle {
        size_em,
        weight,
        extrude_depth: if spec_id == "flipper-zero" { 0.0 } else { 0.25 },
        mode,
        ..FontStyle::default()
    }
}

/// Builds a canonical `ScreenNode` from an `AtomicDef` at `(x, y, depth_z)` using `theme`.
pub fn build_atomic_node(
    atomic: &AtomicDef,
    theme: &ThemeDef,
    node_id: u32,
    x: f64,
    y: f64,
    depth_z: f64,
) -> ScreenNode {
    let hw = atomic.default_w * 0.5;
    let hh = atomic.default_h * 0.5;
    let hd = atomic.default_depth * 0.5;
    let is_action = atomic.focusable || atomic.category.contains("Action");
    let fill = if is_action { theme.primary } else { theme.surface };
    let is_curve_or_text = matches!(
        atomic.shape,
        AtomicShapeKind::ArcGauge
            | AtomicShapeKind::CurveWave
            | AtomicShapeKind::DividerLine
            | AtomicShapeKind::TextOnly
    );
    let text_col = best_ink(theme, if is_curve_or_text { theme.bg } else { fill });

    let geom = match atomic.shape {
        AtomicShapeKind::Panel | AtomicShapeKind::LcarsElbow => {
            let r = if atomic.shape == AtomicShapeKind::LcarsElbow {
                (hh * 0.85).min(2.2)
            } else {
                (hh * 0.35).min(1.0)
            };
            Some(PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::ZERO,
                half_extents_xy: [hw, hh],
                corner_radius: r,
                half_depth_z: hd.max(0.15),
                bevel_radius: 0.1,
            })
        }
        AtomicShapeKind::Capsule => Some(PrimitiveGeom::Capsule {
            a: Vec3::new(-(hw - hh).max(0.2), 0.0, 0.0),
            b: Vec3::new((hw - hh).max(0.2), 0.0, 0.0),
            radius: hh.max(0.6),
        }),
        AtomicShapeKind::Sphere => Some(PrimitiveGeom::Sphere {
            center: Vec3::ZERO,
            radius: hw.min(hh).max(1.0),
        }),
        AtomicShapeKind::Torus => {
            let maj = (hw.min(hh) * 0.78).max(1.8);
            let min_r = (maj * 0.18).max(0.45);
            Some(PrimitiveGeom::Torus {
                center: Vec3::ZERO,
                normal: Vec3::Z,
                major_r: maj,
                minor_r: min_r,
            })
        }
        AtomicShapeKind::RoundedBox => Some(PrimitiveGeom::RoundedBox {
            center: Vec3::ZERO,
            half_extents: Vec3::new(hw, hh, hd.max(0.2)),
            radius: (hh * 0.25).min(0.6),
        }),
        AtomicShapeKind::QuadPanel => Some(PrimitiveGeom::QuadPanel {
            corners: [
                Vec3::new(-hw, -hh, 0.0),
                Vec3::new(hw, -hh, 0.0),
                Vec3::new(hw, hh, 0.0),
                Vec3::new(-hw, hh, 0.0),
            ],
            corner_radius: 0.6,
            thickness: hd.max(0.2),
        }),
        AtomicShapeKind::ArcGauge => Some(PrimitiveGeom::RationalArc(RationalConicArc3::new(
            Vec3::new(-hw * 0.8, -hh * 0.3, 0.0),
            Vec3::new(0.0, hh * 0.9, 0.0),
            Vec3::new(hw * 0.8, -hh * 0.3, 0.0),
            1.0,
            core::f64::consts::FRAC_1_SQRT_2,
            1.0,
        ))),
        AtomicShapeKind::CurveWave => Some(PrimitiveGeom::CubicBezier(CubicBezier3::new(
            Vec3::new(-hw, 0.0, 0.0),
            Vec3::new(-hw * 0.35, hh * 0.85, 0.0),
            Vec3::new(hw * 0.35, -hh * 0.85, 0.0),
            Vec3::new(hw, 0.0, 0.0),
        ))),
        AtomicShapeKind::DividerLine => Some(PrimitiveGeom::Line(Line3::new(
            Vec3::new(-hw, 0.0, 0.0),
            Vec3::new(hw, 0.0, 0.0),
        ))),
        AtomicShapeKind::ColorSlice => Some(PrimitiveGeom::ColorSlice2D {
            center: Vec3::ZERO,
            half_extents: Vec2::new(hw, hh),
            hue_rad: theme.primary.h,
        }),
        AtomicShapeKind::TextOnly => None,
    };

    let stroke_w = if matches!(
        atomic.shape,
        AtomicShapeKind::ArcGauge | AtomicShapeKind::CurveWave | AtomicShapeKind::DividerLine
    ) {
        0.75
    } else {
        0.28
    };
    let fill_mat = if matches!(
        atomic.shape,
        AtomicShapeKind::ArcGauge | AtomicShapeKind::CurveWave | AtomicShapeKind::DividerLine
    ) {
        solid_mat(OklchColor::new(0.0, 0.0, 0.0, 0.0), theme.primary, stroke_w, false)
    } else {
        solid_mat(fill, theme.border, stroke_w, fill.a >= 0.95)
    };

    let text = if atomic.default_label.is_empty() {
        None
    } else {
        let size_em = if atomic.spec_id == "flipper-zero" {
            3.2
        } else {
            (atomic.default_h * 0.42).clamp(1.6, 3.0)
        };
        Some(ScreenTextSpec {
            content: atomic.default_label.to_string(),
            style: font_for_spec(atomic.spec_id, size_em, 600),
            color: text_col,
            offset: Vec3::new(-hw * 0.72, -size_em * 0.28, hd + 0.15),
        })
    };

    ScreenNode {
        id: node_id,
        name: format!("{}_{}", atomic.id.replace('-', "_"), node_id),
        role: atomic.role.to_string(),
        aria_label: atomic.name.to_string(),
        focusable: atomic.focusable,
        tab_index: if atomic.focusable { Some(node_id as i32) } else { None },
        parent: None,
        layout: LayoutRule::Fixed {
            x,
            y,
            w: atomic.default_w,
            h: atomic.default_h,
            depth_z,
        },
        geom,
        material: fill_mat,
        transform: Transform3D::IDENTITY,
        text,
        spring: if atomic.focusable {
            Some(SpringBinding::from_preset(
                SpringPreset::Snappy,
                SpringState::new(Vec3::ZERO, Vec3::ZERO),
            ))
        } else {
            None
        },
        field: None,
        smin_k: None,
        morph_target_center: None,
        visible_in_states: None,
        source_node_id: None,
        fractional_order: alloc::string::String::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn make_panel_node(
    id: u32,
    name: &str,
    role: &str,
    aria: &str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    depth_z: f64,
    fill: OklchColor,
    stroke: OklchColor,
    label: Option<&str>,
    text_col: OklchColor,
    spec_id: &str,
    focusable: bool,
    corner_r: f64,
) -> ScreenNode {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let hd = 0.25;
    let text = label.filter(|s| !s.is_empty()).map(|s| {
        let size_em = if spec_id == "flipper-zero" {
            4.2
        } else {
            (h * 0.36).clamp(1.6, 2.8)
        };
        ScreenTextSpec {
            content: s.to_string(),
            style: font_for_spec(spec_id, size_em, 700),
            color: text_col,
            offset: Vec3::new(-hw * 0.82, -size_em * 0.30, hd + 0.15),
        }
    });
    ScreenNode {
        id,
        name: name.to_string(),
        role: role.to_string(),
        aria_label: aria.to_string(),
        focusable,
        tab_index: if focusable { Some(id as i32) } else { None },
        parent: None,
        layout: LayoutRule::Fixed { x, y, w, h, depth_z },
        geom: Some(PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::ZERO,
            half_extents_xy: [hw, hh],
            corner_radius: corner_r.min(hh * 0.9),
            half_depth_z: hd,
            bevel_radius: 0.08,
        }),
        material: solid_mat(fill, stroke, 0.28, fill.a >= 0.95),
        transform: Transform3D::IDENTITY,
        text,
        spring: None,
        field: None,
        smin_k: None,
        morph_target_center: None,
        visible_in_states: None,
        source_node_id: None,
        fractional_order: alloc::string::String::new(),
    }
}

fn best_ink(theme: &ThemeDef, bg: OklchColor) -> OklchColor {
    if wcag_contrast_ratio(theme.text, bg).unwrap_or(1.0)
        >= wcag_contrast_ratio(theme.bg, bg).unwrap_or(1.0)
    {
        theme.text
    } else {
        theme.bg
    }
}

/// Builds a multi-node composed subgraph (`Vec<ScreenNode>`) from an `ArtifactDef`.
pub fn build_artifact_nodes(
    artifact: &ArtifactDef,
    theme: &ThemeDef,
    start_id: u32,
    cx: f64,
    cy: f64,
    depth_z: f64,
) -> Vec<ScreenNode> {
    let w = artifact.default_w;
    let h = artifact.default_h;
    let spec = artifact.spec_id;
    let surf_ink = best_ink(theme, theme.surface);
    let pri_ink = best_ink(theme, theme.primary);
    let acc_ink = best_ink(theme, theme.accent);
    let stem = artifact.id.replace('-', "_");

    match artifact.pattern {
        ArtifactPattern::HeaderBar => vec![
            make_panel_node(start_id, &format!("{}_bar", stem), "banner", artifact.name, cx, cy, w, h, depth_z, theme.surface, theme.border, Some(artifact.label), surf_ink, spec, false, 0.8),
            make_panel_node(start_id + 1, &format!("{}_cta", stem), "button", "Header Primary Action", cx + w * 0.34, cy, w * 0.24, h * 0.72, depth_z + 0.85, theme.primary, theme.accent, Some("ACTION"), pri_ink, spec, true, 1.0),
        ],
        ArtifactPattern::SideNavRail => vec![
            make_panel_node(start_id, &format!("{}_rail", stem), "navigation", artifact.name, cx, cy, w, h, depth_z, theme.surface, theme.border, None, surf_ink, spec, false, 0.8),
            make_panel_node(start_id + 1, &format!("{}_nav1", stem), "menuitem", "Nav Item 1", cx, cy + h * 0.28, w * 0.84, h * 0.2, depth_z + 0.85, theme.primary, theme.border, Some("HOME"), pri_ink, spec, true, 0.8),
            make_panel_node(start_id + 2, &format!("{}_nav2", stem), "menuitem", "Nav Item 2", cx, cy, w * 0.84, h * 0.2, depth_z + 0.85, theme.accent, theme.border, Some("DATA"), acc_ink, spec, true, 0.8),
            make_panel_node(start_id + 3, &format!("{}_nav3", stem), "menuitem", "Nav Item 3", cx, cy - h * 0.28, w * 0.84, h * 0.2, depth_z + 0.85, theme.surface, theme.primary, Some("CONF"), surf_ink, spec, true, 0.8),
        ],
        ArtifactPattern::BottomNavBar | ArtifactPattern::SpatialOrnamentBar => vec![
            make_panel_node(start_id, &format!("{}_dock", stem), "toolbar", artifact.name, cx, cy, w, h, depth_z, theme.surface, theme.border, None, surf_ink, spec, false, h * 0.45),
            make_panel_node(start_id + 1, &format!("{}_b1", stem), "button", "Dock Slot 1", cx - w * 0.28, cy, w * 0.24, h * 0.68, depth_z + 0.85, theme.primary, theme.border, Some("HOME"), pri_ink, spec, true, 1.0),
            make_panel_node(start_id + 2, &format!("{}_b2", stem), "button", "Dock Slot 2", cx, cy, w * 0.24, h * 0.68, depth_z + 0.85, theme.accent, theme.border, Some("SYNC"), acc_ink, spec, true, 1.0),
            make_panel_node(start_id + 3, &format!("{}_b3", stem), "button", "Dock Slot 3", cx + w * 0.28, cy, w * 0.24, h * 0.68, depth_z + 0.85, theme.surface, theme.primary, Some("MODE"), surf_ink, spec, true, 1.0),
        ],
        ArtifactPattern::CardWithAction | ArtifactPattern::ModalDialog => vec![
            make_panel_node(start_id, &format!("{}_card", stem), "region", artifact.name, cx, cy, w, h, depth_z, theme.surface, theme.border, Some(artifact.label), surf_ink, spec, false, 1.0),
            make_panel_node(start_id + 1, &format!("{}_ok", stem), "button", "Confirm Button", cx + w * 0.18, cy - h * 0.28, w * 0.44, h * 0.26, depth_z + 0.85, theme.primary, theme.accent, Some("CONFIRM"), pri_ink, spec, true, 0.9),
            make_panel_node(start_id + 2, &format!("{}_cancel", stem), "button", "Secondary Button", cx - w * 0.24, cy - h * 0.28, w * 0.32, h * 0.26, depth_z + 0.85, theme.surface, theme.primary, Some("BACK"), surf_ink, spec, true, 0.9),
        ],
        ArtifactPattern::LcarsElbowFrame => vec![
            make_panel_node(start_id, &format!("{}_top", stem), "banner", "LCARS Swept Top Bar", cx + w * 0.06, cy + h * 0.24, w * 0.84, h * 0.42, depth_z, theme.primary, theme.primary, Some(artifact.label), pri_ink, spec, false, 2.0),
            make_panel_node(start_id + 1, &format!("{}_leg", stem), "navigation", "LCARS Left Elbow Leg", cx - w * 0.36, cy - h * 0.12, w * 0.24, h * 0.85, depth_z, theme.primary, theme.primary, Some("47"), pri_ink, spec, true, 2.0),
            make_panel_node(start_id + 2, &format!("{}_cap", stem), "button", "LCARS Accent Endcap", cx + w * 0.40, cy + h * 0.24, w * 0.16, h * 0.42, depth_z + 0.85, theme.accent, theme.accent, Some("09"), acc_ink, spec, true, 2.0),
        ],
        ArtifactPattern::LcarsTacticalSweep | ArtifactPattern::RadialClusterGauge | ArtifactPattern::WatchComplication => {
            let r = (w.min(h) * 0.38).max(3.5);
            vec![
                make_panel_node(start_id, &format!("{}_bg", stem), "region", artifact.name, cx, cy, w, h, depth_z, theme.surface, theme.border, None, surf_ink, spec, false, 1.2),
                ScreenNode {
                    id: start_id + 1,
                    name: format!("{}_ring", stem),
                    role: "meter".to_string(),
                    aria_label: format!("{} Dial Ring", artifact.name),
                    focusable: true,
                    tab_index: Some((start_id + 1) as i32),
                    parent: None,
                    layout: LayoutRule::Fixed { x: cx, y: cy, w: r * 2.0, h: r * 2.0, depth_z: depth_z + 0.95 },
                    geom: Some(PrimitiveGeom::Torus { center: Vec3::ZERO, normal: Vec3::Z, major_r: r, minor_r: r * 0.16 }),
                    material: solid_mat(theme.primary, theme.accent, 0.35, true),
                    transform: Transform3D::IDENTITY,
                    text: Some(ScreenTextSpec {
                        content: artifact.label.to_string(),
                        style: font_for_spec(spec, 2.4, 700),
                        color: pri_ink,
                        offset: Vec3::new(-r * 0.7, -0.8, 0.6),
                    }),
                    spring: Some(SpringBinding::from_preset(
                        SpringPreset::Bouncy,
                        SpringState::new(Vec3::ZERO, Vec3::ZERO),
                    )),
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: alloc::string::String::new(),
                },
            ]
        }
        ArtifactPattern::FlipperSubmenu => vec![
            make_panel_node(start_id, &format!("{}_hdr", stem), "banner", "Flipper Top Header", cx, cy + h * 0.36, w, h * 0.22, depth_z, theme.primary, theme.primary, Some("VUX FLIPPER"), pri_ink, "flipper-zero", false, 0.3),
            make_panel_node(start_id + 1, &format!("{}_r1", stem), "menuitem", "Sub-GHz Scanner", cx, cy + h * 0.08, w * 0.94, h * 0.22, depth_z + 0.85, theme.primary, theme.primary, Some("> SUB-GHZ"), pri_ink, "flipper-zero", true, 0.4),
            make_panel_node(start_id + 2, &format!("{}_r2", stem), "menuitem", "NFC Emulator", cx, cy - h * 0.16, w * 0.94, h * 0.22, depth_z + 0.85, theme.surface, theme.primary, Some("  NFC 13.56"), surf_ink, "flipper-zero", true, 0.4),
            make_panel_node(start_id + 3, &format!("{}_r3", stem), "menuitem", "3D Vector Engine", cx, cy - h * 0.40, w * 0.94, h * 0.22, depth_z + 0.85, theme.surface, theme.primary, Some("  VUX 3D"), surf_ink, "flipper-zero", true, 0.4),
        ],
        ArtifactPattern::FlipperDialog => vec![
            make_panel_node(start_id, &format!("{}_box", stem), "dialog", artifact.name, cx, cy, w, h, depth_z, theme.surface, theme.primary, Some(artifact.label), surf_ink, "flipper-zero", false, 0.5),
            make_panel_node(start_id + 1, &format!("{}_ok", stem), "button", "OK Button", cx + w * 0.22, cy - h * 0.28, w * 0.38, h * 0.28, depth_z + 0.85, theme.primary, theme.primary, Some("OK"), pri_ink, "flipper-zero", true, 0.4),
            make_panel_node(start_id + 2, &format!("{}_bk", stem), "button", "Back Button", cx - w * 0.22, cy - h * 0.28, w * 0.38, h * 0.28, depth_z + 0.85, theme.surface, theme.primary, Some("BACK"), surf_ink, "flipper-zero", true, 0.4),
        ],
        ArtifactPattern::DataTable3x3 | ArtifactPattern::PropertyInspector | ArtifactPattern::TerminalPane => vec![
            make_panel_node(start_id, &format!("{}_frame", stem), "region", artifact.name, cx, cy, w, h, depth_z, theme.surface, theme.border, None, surf_ink, spec, false, 0.8),
            make_panel_node(start_id + 1, &format!("{}_row0", stem), "row", "Header Row", cx, cy + h * 0.30, w * 0.92, h * 0.24, depth_z + 0.85, theme.primary, theme.border, Some(artifact.label), pri_ink, spec, false, 0.4),
            make_panel_node(start_id + 2, &format!("{}_row1", stem), "row", "Data Row 1", cx, cy, w * 0.92, h * 0.24, depth_z + 0.85, theme.surface, theme.primary, Some("Z-BUF: 0 B"), surf_ink, spec, true, 0.4),
            make_panel_node(start_id + 3, &format!("{}_row2", stem), "row", "Data Row 2", cx, cy - h * 0.30, w * 0.92, h * 0.24, depth_z + 0.85, theme.surface, theme.primary, Some("SHA256 OK"), surf_ink, spec, true, 0.4),
        ],
        ArtifactPattern::CurvedHudWing | ArtifactPattern::HorizonPfd | ArtifactPattern::ScadaLoopNode => vec![
            make_panel_node(start_id, &format!("{}_panel", stem), "region", artifact.name, cx, cy, w, h, depth_z, theme.surface, theme.primary, Some(artifact.label), surf_ink, spec, true, 1.0),
            ScreenNode {
                id: start_id + 1,
                name: format!("{}_curve", stem),
                role: "img".to_string(),
                aria_label: "Telemetry Curve".to_string(),
                focusable: false,
                tab_index: None,
                parent: None,
                layout: LayoutRule::Fixed { x: cx, y: cy - h * 0.14, w: w * 0.8, h: h * 0.35, depth_z: depth_z + 0.5 },
                geom: Some(PrimitiveGeom::CubicBezier(CubicBezier3::new(
                    Vec3::new(-w * 0.38, 0.0, 0.0),
                    Vec3::new(-w * 0.12, h * 0.18, 0.0),
                    Vec3::new(w * 0.12, -h * 0.18, 0.0),
                    Vec3::new(w * 0.38, 0.0, 0.0),
                ))),
                material: solid_mat(OklchColor::new(0.0, 0.0, 0.0, 0.0), theme.accent, 0.65, false),
                transform: Transform3D::IDENTITY,
                text: None,
                spring: None,
                field: None,
                smin_k: None,
                morph_target_center: None,
                visible_in_states: None,
                source_node_id: None,
                fractional_order: alloc::string::String::new(),
            },
        ],
        ArtifactPattern::SearchBar | ArtifactPattern::TabStrip | ArtifactPattern::ToastBanner => vec![
            make_panel_node(start_id, &format!("{}_strip", stem), "search", artifact.name, cx, cy, w, h, depth_z, theme.surface, theme.primary, Some(artifact.label), surf_ink, spec, true, h * 0.45),
            make_panel_node(start_id + 1, &format!("{}_go", stem), "button", "Execute", cx + w * 0.36, cy, w * 0.22, h * 0.72, depth_z + 0.3, theme.primary, theme.accent, Some("GO"), pri_ink, spec, true, h * 0.35),
        ],
    }
}

/// Applies an OKLCH `ThemeDef` deterministically to every node in a `VuxScreenGraph`.
pub fn apply_theme_to_graph(graph: &mut VuxScreenGraph, theme: &ThemeDef) {
    graph.background = theme.bg;
    let bg_ink = best_ink(theme, theme.bg);
    for (idx, node) in graph.nodes.iter_mut().enumerate() {
        let is_curve_only = matches!(
            node.geom,
            Some(PrimitiveGeom::Line(_) | PrimitiveGeom::CubicBezier(_) | PrimitiveGeom::QuadBezier(_) | PrimitiveGeom::RationalArc(_))
        );
        if is_curve_only {
            node.material.stroke = PaintStyle::Solid(if idx % 2 == 0 { theme.primary } else { theme.accent });
            if let Some(ref mut txt) = node.text {
                txt.color = bg_ink;
            }
        } else if node.geom.is_none() {
            if let Some(ref mut txt) = node.text {
                txt.color = bg_ink;
            }
        } else {
            let fill = if node.focusable && idx % 2 == 0 {
                theme.primary
            } else if node.role == "alert" {
                theme.accent
            } else {
                theme.surface
            };
            node.material.fill = PaintStyle::Solid(fill);
            node.material.stroke = PaintStyle::Solid(if node.focusable && fill == theme.surface {
                theme.primary
            } else {
                theme.border
            });
            node.material.opaque = fill.a >= 0.95;
            if let Some(ref mut txt) = node.text {
                txt.color = best_ink(theme, if fill.a > 0.5 { fill } else { theme.bg });
            }
        }
    }
}

/// Builds any of the 24 complete multi-domain templates into a validated `VuxScreenGraph`.
pub fn build_template_graph(template_id: &str) -> Result<VuxScreenGraph, VuxError> {
    let tpl = find_template(template_id).ok_or(VuxError::InvalidFormat)?;
    let theme = find_theme(tpl.theme_id).unwrap_or(&THEMES[0]);
    let spec = find_spec(tpl.spec_id).unwrap_or(&UI_SPECS[0]);

    struct Builder<'a> {
        nodes: Vec<ScreenNode>,
        next_id: u32,
        theme: &'a ThemeDef,
    }
    impl<'a> Builder<'a> {
        fn art(&mut self, art_id: &str, x: f64, y: f64, z: f64) {
            if let Some(art) = find_artifact(art_id) {
                let sub = build_artifact_nodes(art, self.theme, self.next_id, x, y, z);
                self.next_id += sub.len() as u32;
                self.nodes.extend(sub);
            }
        }
        fn atom(&mut self, atom_id: &str, x: f64, y: f64, z: f64) {
            if let Some(atom) = find_atomic(atom_id) {
                self.nodes
                    .push(build_atomic_node(atom, self.theme, self.next_id, x, y, z));
                self.next_id += 1;
            }
        }
    }

    let mut b = Builder {
        nodes: Vec::new(),
        next_id: 1,
        theme,
    };

    match tpl.id {
        "web-saas-dashboard" => {
            b.art("art-web-navbar", 0.0, 12.0, 0.0);
            b.art("art-fluent-navview", -17.0, -2.5, 0.3);
            b.art("art-web-datatable", 6.0, 1.5, 0.4);
            b.atom("web-progress-bar", 6.0, -10.5, 0.6);
        }
        "web-ecommerce-storefront" => {
            b.art("art-web-navbar", 0.0, 12.5, 0.0);
            b.art("art-web-search", 0.0, 6.5, 0.2);
            b.art("art-web-card", -11.5, -5.0, 0.5);
            b.art("art-web-card", 11.5, -5.0, 0.5);
        }
        "web-docs-ide" => {
            b.art("art-web-navbar", 0.0, 12.5, 0.0);
            b.art("art-macos-sidebar", -17.0, -2.5, 0.3);
            b.art("art-vux-terminal", 6.0, 1.0, 0.5);
            b.atom("vux-sparkline", 6.0, -10.5, 0.7);
        }
        "android-m3-home" => {
            b.art("art-m3-topappbar", 0.0, 12.0, 0.0);
            b.art("art-m3-card", -5.0, 1.0, 0.4);
            b.atom("m3-fab-extended", 13.0, -5.5, 1.0);
            b.art("art-m3-bottomnav", 0.0, -12.5, 0.6);
        }
        "android-m3-settings" => {
            b.art("art-m3-topappbar", 0.0, 12.0, 0.0);
            b.atom("m3-switch", -10.0, 4.5, 0.4);
            b.atom("m3-segmented-btn", 6.0, 4.5, 0.4);
            b.atom("m3-outlined-field", 0.0, -2.5, 0.4);
            b.art("art-m3-snackbar", 0.0, -11.0, 1.0);
        }
        "ios-hig-control-center" => {
            b.atom("ios-dynamic-island", 0.0, 13.0, 0.8);
            b.art("art-ios-sheet", -8.0, -1.0, 0.5);
            b.atom("ios-toggle-switch", 13.0, 4.0, 0.8);
            b.atom("ios-glass-button", 13.0, -4.0, 0.8);
            b.art("art-ios-tabbar", 0.0, -13.0, 0.6);
        }
        "ios-hig-health-app" => {
            b.art("art-ios-navbar", 0.0, 12.5, 0.0);
            b.art("art-ios-health-card", -10.5, 0.0, 0.5);
            b.atom("vux-sparkline", 11.5, 2.0, 0.6);
            b.atom("ios-segmented-ctrl", 11.5, -5.0, 0.5);
            b.art("art-ios-tabbar", 0.0, -12.5, 0.6);
        }
        "visionos-spatial-cinema" => {
            b.art("art-visionos-window", 0.0, 2.0, 1.0);
            b.atom("visionos-gaze-orb", -20.0, 2.0, 2.4);
            b.atom("ar-depth-badge", 18.0, 8.0, 2.0);
            b.art("art-visionos-ornament", 0.0, -12.0, 2.6);
        }
        "ar-hud-navigation" => {
            b.art("art-ar-hud-bar", 0.0, 12.5, 1.0);
            b.atom("ar-waypoint-beacon", 0.0, 1.5, 2.0);
            b.atom("ar-depth-badge", -14.0, -7.0, 1.4);
            b.atom("visionos-glass-pill", 14.0, -7.0, 1.4);
        }
        "vr-openxr-command-deck" => {
            b.art("art-vr-left-wing", -16.0, 1.5, 1.2);
            b.art("art-vr-right-wing", 16.0, 1.5, 1.2);
            b.atom("vr-holo-reticle", 0.0, 2.5, 2.2);
            b.art("art-vr-wrist-palette", 0.0, -12.0, 2.6);
        }
        "vr-diegetic-cockpit" => {
            b.atom("vr-holo-reticle", 0.0, 2.0, 2.5);
            b.atom("vr-poke-button", -16.0, 4.0, 1.6);
            b.atom("vr-poke-button", 16.0, 4.0, 1.6);
            b.atom("vux-sparkline", 0.0, -7.0, 1.2);
            b.art("art-vr-wrist-palette", 0.0, -13.0, 2.0);
        }
        "lcars-bridge-ops" => {
            b.art("art-lcars-header", 0.0, 10.5, 0.2);
            b.art("art-lcars-sidebar", -16.5, -4.0, 0.4);
            b.art("art-lcars-tactical", 7.0, -1.5, 0.6);
            b.atom("lcars-alert-bar", 7.0, -12.5, 0.8);
        }
        "lcars-engineering-warp" => {
            b.art("art-lcars-header", 0.0, 11.0, 0.2);
            b.art("art-lcars-matrix", -6.0, -1.5, 0.5);
            b.atom("lcars-numeric-block", 15.0, 2.0, 0.7);
            b.atom("lcars-pill-cmd", 15.0, -5.0, 0.7);
            b.atom("vux-sparkline", 0.0, -12.0, 0.8);
        }
        "flipper-zero-launcher" => {
            b.art("art-flipper-submenu", 0.0, 0.0, 0.2);
        }
        "flipper-zero-analyzer" => {
            b.art("art-flipper-header", 0.0, 11.5, 0.1);
            b.art("art-flipper-gauge", -9.0, -1.5, 0.2);
            b.atom("flipper-signal-wave", 8.0, -6.5, 0.3);
            b.atom("flipper-dpad-hint", 12.0, 4.5, 0.3);
        }
        "vux-linux-desktop" => {
            b.art("art-vux-topbar", 0.0, 13.0, 0.0);
            b.art("art-vux-terminal", -10.5, 0.5, 0.6);
            b.art("art-vux-sysmon", 12.5, 0.5, 0.8);
            b.art("art-vux-dock", 0.0, -12.5, 1.2);
        }
        "vux-linux-sysmon" => {
            b.art("art-vux-topbar", 0.0, 13.0, 0.0);
            b.art("art-vux-sysmon", -7.0, 1.0, 0.6);
            b.atom("vux-xray-toggle", 14.5, 5.0, 0.8);
            b.atom("vux-sparkline", 4.0, -10.5, 0.8);
        }
        "windows-fluent-studio" => {
            b.art("art-fluent-cmdbar", 0.0, 12.5, 0.0);
            b.art("art-fluent-navview", -17.0, -2.0, 0.4);
            b.art("art-fluent-inspector", 15.0, -2.0, 0.5);
            b.atom("fluent-mica-card", -1.0, 2.0, 0.5);
            b.atom("fluent-infobar", -1.0, -11.0, 0.8);
        }
        "macos-pro-inspector" => {
            b.art("art-macos-toolbar", 0.0, 12.5, 0.0);
            b.art("art-macos-sidebar", -17.0, -2.0, 0.4);
            b.art("art-macos-inspector", 15.5, -2.0, 0.5);
            b.atom("macos-color-well", -1.0, 1.0, 0.6);
            b.atom("macos-push-btn", -1.0, -7.5, 0.7);
        }
        "gnome-adwaita-prefs" => {
            b.art("art-adw-headerbar", 0.0, 12.5, 0.0);
            b.art("art-adw-prefs", 0.0, -1.0, 0.4);
            b.atom("adw-pill-btn", 0.0, -12.5, 0.6);
        }
        "auto-cockpit-cluster" => {
            b.art("art-auto-cluster", -4.0, 2.0, 0.5);
            b.atom("auto-rotary-knob", 16.0, 3.0, 1.2);
            b.atom("auto-rotary-knob", 16.0, -8.5, 1.2);
            b.atom("lcars-numeric-block", -6.0, -11.0, 0.6);
        }
        "aviation-efis-pfd" => {
            b.art("art-efis-pfd", 0.0, 1.0, 0.6);
            b.atom("efis-horizon-bar", 0.0, 1.5, 1.2);
            b.atom("auto-speed-dial", -16.0, -8.5, 0.8);
            b.atom("auto-speed-dial", 16.0, -8.5, 0.8);
        }
        "wearable-watch-complications" => {
            b.art("art-watch-face", 0.0, 2.0, 0.5);
            b.atom("watch-action-pill", 0.0, -12.0, 0.8);
        }
        "scada-industrial-plant" => {
            b.art("art-scada-loop", -4.0, 3.0, 0.4);
            b.atom("scada-alarm-tile", 15.0, 6.0, 0.6);
            b.atom("scada-valve-symbol", 15.0, -4.5, 0.8);
            b.art("art-braille-banner", -4.0, -11.5, 0.2);
        }
        _ => return Err(VuxError::InvalidFormat),
    }

    let nodes = b.nodes;

    let first_focus = nodes.iter().find(|n| n.focusable).map(|n| n.id).unwrap_or(1);
    let mut graph = VuxScreenGraph {
        schema_version: SCREEN_SOR_SCHEMA_VERSION,
        id: tpl.id.replace('-', "_"),
        title: tpl.name.to_string(),
        mode_hint: tpl.mode_hint,
        camera: lib_camera(tpl.orthographic),
        background: theme.bg,
        design_viewport: Viewport::new(spec.viewport_w, spec.viewport_h, 1.0, if tpl.spec_id == "flipper-zero" { 1 } else { 8 }),
        nodes,
        gradient_stops: Vec::new(),
        contour_segs: Vec::new(),
        snap_blocks: vec![SnapBlockBinding {
            id: 1,
            target_node_id: first_focus,
            port: SnapBlockPortKind::StateTrigger,
            op: SnapBlockOp::StateFlip(1),
        }],
        state_machine: StateMachineSpec {
            initial_state: 0,
            states: vec![
                ScreenStateDef {
                    id: 0,
                    name: "Nominal".to_string(),
                    overrides: Vec::new(),
                },
                ScreenStateDef {
                    id: 1,
                    name: if tpl.spec_id == "lcars" {
                        "RedAlert".to_string()
                    } else {
                        "Active".to_string()
                    },
                    overrides: vec![NodeStateOverride {
                        node_id: first_focus,
                        visible: Some(true),
                        offset: Some(Vec3::new(0.0, 0.5, 0.6)),
                        fill_color: Some(theme.accent),
                        text_color: Some(best_ink(theme, theme.accent)),
                        scale: Some(1.04),
                    }],
                },
            ],
            transitions: vec![StateTransition {
                from_state: 0,
                trigger: "activate".to_string(),
                to_state: 1,
            }],
            vars: vec![
                ViewModelVar {
                    name: "spec_id".to_string(),
                    value: ViewModelValue::Text(tpl.spec_id.to_string()),
                },
                ViewModelVar {
                    name: "theme_id".to_string(),
                    value: ViewModelValue::Text(tpl.theme_id.to_string()),
                },
            ],
        },
        keyframes: vec![KeyframeTrack {
            node_id: first_focus,
            channel: KeyframeChannel::Opacity,
            samples: vec![
                KeyframeSample {
                    time_s: 0.0,
                    value: 0.92,
                    easing: KeyframeEasing::Linear,
                },
                KeyframeSample {
                    time_s: 1.0,
                    value: 1.0,
                    easing: KeyframeEasing::CubicBezier2D {
                        c1x: 0.25,
                        c1y: 0.1,
                        c2x: 0.25,
                        c2y: 1.0,
                    },
                },
            ],
        }],
        conformance_tier: ConformanceTier::Certified,
        bsp_occlusion_bound: None,
    };
    graph.assign_default_fractional_orders();
    let _ = graph.compile_snap_blocks();
    graph.validate()?;
    Ok(graph)
}
