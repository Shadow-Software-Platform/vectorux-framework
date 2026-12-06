//! Perceptual OKLCH Design System & Themes for VectorUX OS Desktop 2.0.
//!
//! All colors derive deterministically from `vux_math::OklchColor` converted via
//! `oklch_to_linear_srgb_clamped` and `linear_srgb_to_srgb8`.

use vux_math::{OklchColor, linear_srgb_to_srgb8, oklch_to_linear_srgb_clamped};

/// Compact sRGB8 RGBA color for fast analytical compositing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    pub const TRANSPARENT: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    #[inline]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// Converts an analytical perceptual `OklchColor` to exact sRGB8 `Rgba8`.
    #[inline]
    pub fn from_oklch(l: f64, c: f64, h: f64, a: f64) -> Self {
        let ok = OklchColor::new(l, c, h, a);
        let lin = oklch_to_linear_srgb_clamped(ok).unwrap_or(vux_math::LinearRgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: a.clamp(0.0, 1.0),
        });
        let s = linear_srgb_to_srgb8(lin);
        Self {
            r: s.r,
            g: s.g,
            b: s.b,
            a: (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        }
    }

    /// Linear interpolation between two sRGB8 colors (`t in 0.0..=1.0`).
    #[inline]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        Self {
            r: (self.r as f32 * inv + other.r as f32 * t + 0.5) as u8,
            g: (self.g as f32 * inv + other.g as f32 * t + 0.5) as u8,
            b: (self.b as f32 * inv + other.b as f32 * t + 0.5) as u8,
            a: (self.a as f32 * inv + other.a as f32 * t + 0.5) as u8,
        }
    }
}

/// Selectable VectorUX OS desktop themes (live-switchable in Settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeKind {
    AnalyticalMidnight,
    ObsidianTeal,
    DaylightPorcelain,
    PhosphorXRay,
}

impl ThemeKind {
    pub const ALL: [Self; 4] = [
        Self::AnalyticalMidnight,
        Self::ObsidianTeal,
        Self::DaylightPorcelain,
        Self::PhosphorXRay,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::AnalyticalMidnight => "Analytical Midnight",
            Self::ObsidianTeal => "Obsidian Teal",
            Self::DaylightPorcelain => "Daylight Porcelain",
            Self::PhosphorXRay => "Phosphor X-Ray",
        }
    }
}

/// Complete resolved theme token set.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub wall_top: Rgba8,
    pub wall_bottom: Rgba8,
    pub wall_glow: Rgba8,
    pub wall_grid: Rgba8,
    pub taskbar_bg: Rgba8,
    pub taskbar_border: Rgba8,
    pub surface: Rgba8,
    pub surface_alt: Rgba8,
    pub surface_hover: Rgba8,
    pub titlebar_active: Rgba8,
    pub titlebar_inactive: Rgba8,
    pub border: Rgba8,
    pub border_active: Rgba8,
    pub text: Rgba8,
    pub text_muted: Rgba8,
    pub accent: Rgba8,
    pub accent_soft: Rgba8,
    pub danger: Rgba8,
    pub warning: Rgba8,
    pub success: Rgba8,
    pub syntax_kw: Rgba8,
    pub syntax_str: Rgba8,
    pub syntax_num: Rgba8,
    pub syntax_cmt: Rgba8,
    pub shadow: Rgba8,
}

impl ThemePalette {
    pub fn for_theme(kind: ThemeKind, wireframe: bool) -> Self {
        let effective = if wireframe {
            ThemeKind::PhosphorXRay
        } else {
            kind
        };
        match effective {
            ThemeKind::AnalyticalMidnight => Self {
                wall_top: Rgba8::from_oklch(0.15, 0.030, 4.55, 1.0),
                wall_bottom: Rgba8::from_oklch(0.10, 0.022, 4.30, 1.0),
                wall_glow: Rgba8::from_oklch(0.32, 0.095, 3.65, 0.45),
                wall_grid: Rgba8::from_oklch(0.28, 0.040, 4.35, 0.28),
                taskbar_bg: Rgba8::from_oklch(0.16, 0.020, 4.48, 0.94),
                taskbar_border: Rgba8::from_oklch(0.38, 0.045, 4.20, 0.85),
                surface: Rgba8::from_oklch(0.19, 0.018, 4.48, 0.97),
                surface_alt: Rgba8::from_oklch(0.15, 0.016, 4.48, 0.98),
                surface_hover: Rgba8::from_oklch(0.27, 0.032, 4.35, 0.95),
                titlebar_active: Rgba8::from_oklch(0.24, 0.032, 4.45, 0.99),
                titlebar_inactive: Rgba8::from_oklch(0.18, 0.016, 4.48, 0.96),
                border: Rgba8::from_oklch(0.34, 0.028, 4.40, 0.90),
                border_active: Rgba8::from_oklch(0.74, 0.135, 3.55, 0.95),
                text: Rgba8::from_oklch(0.95, 0.008, 4.40, 1.0),
                text_muted: Rgba8::from_oklch(0.72, 0.020, 4.35, 1.0),
                accent: Rgba8::from_oklch(0.76, 0.140, 3.55, 1.0),
                accent_soft: Rgba8::from_oklch(0.34, 0.075, 3.60, 0.85),
                danger: Rgba8::from_oklch(0.65, 0.180, 0.45, 1.0),
                warning: Rgba8::from_oklch(0.79, 0.150, 1.35, 1.0),
                success: Rgba8::from_oklch(0.76, 0.145, 2.55, 1.0),
                syntax_kw: Rgba8::from_oklch(0.76, 0.145, 5.20, 1.0),
                syntax_str: Rgba8::from_oklch(0.78, 0.135, 2.50, 1.0),
                syntax_num: Rgba8::from_oklch(0.80, 0.145, 1.25, 1.0),
                syntax_cmt: Rgba8::from_oklch(0.58, 0.022, 4.35, 1.0),
                shadow: Rgba8::new(0, 0, 0, 115),
            },
            ThemeKind::ObsidianTeal => Self {
                wall_top: Rgba8::from_oklch(0.14, 0.032, 3.60, 1.0),
                wall_bottom: Rgba8::from_oklch(0.09, 0.018, 3.80, 1.0),
                wall_glow: Rgba8::from_oklch(0.35, 0.105, 3.10, 0.45),
                wall_grid: Rgba8::from_oklch(0.28, 0.045, 3.50, 0.30),
                taskbar_bg: Rgba8::from_oklch(0.14, 0.022, 3.70, 0.95),
                taskbar_border: Rgba8::from_oklch(0.42, 0.070, 3.30, 0.85),
                surface: Rgba8::from_oklch(0.17, 0.020, 3.70, 0.97),
                surface_alt: Rgba8::from_oklch(0.13, 0.018, 3.75, 0.98),
                surface_hover: Rgba8::from_oklch(0.25, 0.042, 3.50, 0.95),
                titlebar_active: Rgba8::from_oklch(0.22, 0.040, 3.55, 0.99),
                titlebar_inactive: Rgba8::from_oklch(0.16, 0.018, 3.70, 0.96),
                border: Rgba8::from_oklch(0.32, 0.040, 3.55, 0.90),
                border_active: Rgba8::from_oklch(0.78, 0.145, 3.15, 0.95),
                text: Rgba8::from_oklch(0.95, 0.010, 3.40, 1.0),
                text_muted: Rgba8::from_oklch(0.72, 0.025, 3.50, 1.0),
                accent: Rgba8::from_oklch(0.78, 0.145, 3.15, 1.0),
                accent_soft: Rgba8::from_oklch(0.32, 0.080, 3.25, 0.85),
                danger: Rgba8::from_oklch(0.65, 0.180, 0.45, 1.0),
                warning: Rgba8::from_oklch(0.80, 0.150, 1.35, 1.0),
                success: Rgba8::from_oklch(0.78, 0.150, 2.55, 1.0),
                syntax_kw: Rgba8::from_oklch(0.78, 0.135, 3.10, 1.0),
                syntax_str: Rgba8::from_oklch(0.80, 0.140, 1.85, 1.0),
                syntax_num: Rgba8::from_oklch(0.80, 0.145, 1.15, 1.0),
                syntax_cmt: Rgba8::from_oklch(0.56, 0.025, 3.50, 1.0),
                shadow: Rgba8::new(0, 0, 0, 125),
            },
            ThemeKind::DaylightPorcelain => Self {
                wall_top: Rgba8::from_oklch(0.92, 0.024, 4.15, 1.0),
                wall_bottom: Rgba8::from_oklch(0.86, 0.032, 4.35, 1.0),
                wall_glow: Rgba8::from_oklch(0.82, 0.070, 3.70, 0.45),
                wall_grid: Rgba8::from_oklch(0.76, 0.025, 4.25, 0.35),
                taskbar_bg: Rgba8::from_oklch(0.96, 0.010, 4.20, 0.94),
                taskbar_border: Rgba8::from_oklch(0.78, 0.020, 4.25, 0.95),
                surface: Rgba8::from_oklch(0.98, 0.006, 4.20, 0.98),
                surface_alt: Rgba8::from_oklch(0.94, 0.010, 4.25, 0.98),
                surface_hover: Rgba8::from_oklch(0.89, 0.022, 4.15, 0.95),
                titlebar_active: Rgba8::from_oklch(0.93, 0.018, 4.20, 0.99),
                titlebar_inactive: Rgba8::from_oklch(0.95, 0.008, 4.20, 0.96),
                border: Rgba8::from_oklch(0.80, 0.016, 4.25, 0.95),
                border_active: Rgba8::from_oklch(0.55, 0.145, 4.45, 0.95),
                text: Rgba8::from_oklch(0.20, 0.018, 4.45, 1.0),
                text_muted: Rgba8::from_oklch(0.46, 0.020, 4.40, 1.0),
                accent: Rgba8::from_oklch(0.54, 0.155, 4.45, 1.0),
                accent_soft: Rgba8::from_oklch(0.86, 0.055, 4.35, 0.90),
                danger: Rgba8::from_oklch(0.56, 0.195, 0.45, 1.0),
                warning: Rgba8::from_oklch(0.66, 0.160, 1.25, 1.0),
                success: Rgba8::from_oklch(0.54, 0.145, 2.55, 1.0),
                syntax_kw: Rgba8::from_oklch(0.48, 0.160, 5.15, 1.0),
                syntax_str: Rgba8::from_oklch(0.48, 0.145, 2.55, 1.0),
                syntax_num: Rgba8::from_oklch(0.52, 0.155, 1.10, 1.0),
                syntax_cmt: Rgba8::from_oklch(0.56, 0.018, 4.40, 1.0),
                shadow: Rgba8::new(15, 23, 42, 42),
            },
            ThemeKind::PhosphorXRay => Self {
                wall_top: Rgba8::from_oklch(0.08, 0.012, 2.55, 1.0),
                wall_bottom: Rgba8::from_oklch(0.05, 0.010, 2.55, 1.0),
                wall_glow: Rgba8::from_oklch(0.22, 0.065, 2.55, 0.35),
                wall_grid: Rgba8::from_oklch(0.32, 0.090, 2.55, 0.40),
                taskbar_bg: Rgba8::from_oklch(0.10, 0.018, 2.55, 0.85),
                taskbar_border: Rgba8::from_oklch(0.82, 0.165, 2.55, 0.95),
                surface: Rgba8::from_oklch(0.10, 0.015, 2.55, 0.40),
                surface_alt: Rgba8::from_oklch(0.08, 0.012, 2.55, 0.45),
                surface_hover: Rgba8::from_oklch(0.24, 0.070, 2.55, 0.65),
                titlebar_active: Rgba8::from_oklch(0.16, 0.045, 2.55, 0.60),
                titlebar_inactive: Rgba8::from_oklch(0.10, 0.015, 2.55, 0.35),
                border: Rgba8::from_oklch(0.72, 0.150, 2.55, 0.92),
                border_active: Rgba8::from_oklch(0.90, 0.175, 2.55, 1.0),
                text: Rgba8::from_oklch(0.90, 0.160, 2.55, 1.0),
                text_muted: Rgba8::from_oklch(0.68, 0.125, 2.55, 1.0),
                accent: Rgba8::from_oklch(0.88, 0.175, 2.55, 1.0),
                accent_soft: Rgba8::from_oklch(0.26, 0.085, 2.55, 0.65),
                danger: Rgba8::from_oklch(0.74, 0.185, 0.50, 1.0),
                warning: Rgba8::from_oklch(0.84, 0.160, 1.40, 1.0),
                success: Rgba8::from_oklch(0.86, 0.170, 2.55, 1.0),
                syntax_kw: Rgba8::from_oklch(0.88, 0.165, 3.20, 1.0),
                syntax_str: Rgba8::from_oklch(0.86, 0.165, 2.20, 1.0),
                syntax_num: Rgba8::from_oklch(0.86, 0.165, 1.45, 1.0),
                syntax_cmt: Rgba8::from_oklch(0.58, 0.100, 2.55, 1.0),
                shadow: Rgba8::new(0, 0, 0, 0),
            },
        }
    }
}
