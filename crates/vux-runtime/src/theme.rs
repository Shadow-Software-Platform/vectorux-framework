//! Perceptual OKLCH Design Token & Theme System for `vux-runtime` (`VUX-SPEC-10`, `ADR-23`).
//!
//! Every palette color originates from [`vux_math::OklchColor`] and converts deterministically via
//! [`crate::scene::oklch_to_srgb_u8`], with built-in WCAG 2.1 AA contrast verification (`>= 4.5:1`
//! normal text, `>= 3.0:1` UI chrome & focus rings).

use serde::{Deserialize, Serialize};
use vux_math::{OklchColor, Srgb8, srgb8_to_oklch, wcag_contrast_ratio};

use crate::scene::{GradientPaint, oklch_to_srgb_u8};

/// Canonical theme polarity / accessibility preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeKind {
    #[default]
    Obsidian,
    Porcelain,
    HighContrast,
    Custom,
}

/// Complete semantic design token sheet rendered purely as analytical vectors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub kind: ThemeKind,
    pub bg: [u8; 4],
    pub surface: [u8; 4],
    pub surface_elevated: [u8; 4],
    pub surface_hover: [u8; 4],
    pub surface_active: [u8; 4],
    pub input_bg: [u8; 4],
    pub border: [u8; 4],
    pub border_strong: [u8; 4],
    pub border_focus: [u8; 4],
    pub ink: [u8; 4],
    pub ink_muted: [u8; 4],
    pub ink_disabled: [u8; 4],
    pub accent: [u8; 4],
    pub accent_hover: [u8; 4],
    pub accent_end: [u8; 4],
    pub accent_ink: [u8; 4],
    pub success: [u8; 4],
    pub success_ink: [u8; 4],
    pub warning: [u8; 4],
    pub warning_ink: [u8; 4],
    pub danger: [u8; 4],
    pub danger_ink: [u8; 4],
    pub selection: [u8; 4],
    pub preedit_underline: [u8; 4],
    pub scrim: [u8; 4],
    pub shadow: [u8; 4],
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub space_xs: f32,
    pub space_sm: f32,
    pub space_md: f32,
    pub space_lg: f32,
    pub space_xl: f32,
    pub font_family: String,
    pub font_mono: String,
    pub font_xs: f32,
    pub font_sm: f32,
    pub font_md: f32,
    pub font_lg: f32,
    pub font_xl: f32,
}

#[inline]
fn oklch(l: f64, c: f64, h_deg: f64, a: f64) -> [u8; 4] {
    oklch_to_srgb_u8(OklchColor::new(l, c, h_deg.to_radians(), a))
}

impl Default for Theme {
    fn default() -> Self {
        Self::obsidian()
    }
}

impl Theme {
    /// Default Obsidian Dark theme (WCAG 2.1 AA verified across all semantic surfaces).
    pub fn obsidian() -> Self {
        Self {
            kind: ThemeKind::Obsidian,
            bg: oklch(0.145, 0.018, 258.0, 1.0),
            surface: oklch(0.195, 0.020, 256.0, 1.0),
            surface_elevated: oklch(0.235, 0.022, 255.0, 1.0),
            surface_hover: oklch(0.270, 0.026, 254.0, 1.0),
            surface_active: oklch(0.310, 0.032, 252.0, 1.0),
            input_bg: oklch(0.165, 0.018, 258.0, 1.0),
            border: oklch(0.365, 0.024, 254.0, 1.0),
            border_strong: oklch(0.560, 0.055, 240.0, 1.0),
            border_focus: oklch(0.760, 0.140, 232.0, 1.0),
            ink: oklch(0.955, 0.008, 250.0, 1.0),
            ink_muted: oklch(0.760, 0.018, 252.0, 1.0),
            ink_disabled: oklch(0.560, 0.016, 252.0, 1.0),
            accent: oklch(0.520, 0.175, 258.0, 1.0),
            accent_hover: oklch(0.565, 0.185, 256.0, 1.0),
            accent_end: oklch(0.440, 0.165, 264.0, 1.0),
            accent_ink: oklch(0.990, 0.004, 250.0, 1.0),
            success: oklch(0.450, 0.125, 162.0, 1.0),
            success_ink: oklch(0.985, 0.008, 160.0, 1.0),
            warning: oklch(0.760, 0.155, 76.0, 1.0),
            warning_ink: oklch(0.160, 0.020, 70.0, 1.0),
            danger: oklch(0.500, 0.195, 22.0, 1.0),
            danger_ink: oklch(0.990, 0.006, 20.0, 1.0),
            selection: oklch(0.580, 0.150, 242.0, 0.42),
            preedit_underline: oklch(0.780, 0.160, 82.0, 1.0),
            scrim: [4, 7, 15, 188],
            shadow: [0, 0, 0, 130],
            radius_sm: 4.0,
            radius_md: 8.0,
            radius_lg: 12.0,
            space_xs: 4.0,
            space_sm: 8.0,
            space_md: 14.0,
            space_lg: 20.0,
            space_xl: 28.0,
            font_family: String::from("sans-serif"),
            font_mono: String::from("monospace"),
            font_xs: 12.0,
            font_sm: 13.5,
            font_md: 15.0,
            font_lg: 19.0,
            font_xl: 24.0,
        }
    }

    /// Porcelain Light theme (WCAG 2.1 AA verified across all semantic surfaces).
    pub fn porcelain() -> Self {
        Self {
            kind: ThemeKind::Porcelain,
            bg: oklch(0.960, 0.007, 252.0, 1.0),
            surface: oklch(0.990, 0.003, 250.0, 1.0),
            surface_elevated: oklch(0.935, 0.010, 252.0, 1.0),
            surface_hover: oklch(0.900, 0.014, 250.0, 1.0),
            surface_active: oklch(0.860, 0.020, 248.0, 1.0),
            input_bg: oklch(0.995, 0.002, 250.0, 1.0),
            border: oklch(0.740, 0.016, 252.0, 1.0),
            border_strong: oklch(0.540, 0.032, 248.0, 1.0),
            border_focus: oklch(0.490, 0.165, 252.0, 1.0),
            ink: oklch(0.180, 0.022, 258.0, 1.0),
            ink_muted: oklch(0.390, 0.024, 256.0, 1.0),
            ink_disabled: oklch(0.550, 0.018, 254.0, 1.0),
            accent: oklch(0.480, 0.175, 256.0, 1.0),
            accent_hover: oklch(0.435, 0.180, 258.0, 1.0),
            accent_end: oklch(0.405, 0.165, 262.0, 1.0),
            accent_ink: oklch(0.992, 0.003, 250.0, 1.0),
            success: oklch(0.440, 0.125, 160.0, 1.0),
            success_ink: oklch(0.992, 0.004, 160.0, 1.0),
            warning: oklch(0.800, 0.155, 80.0, 1.0),
            warning_ink: oklch(0.180, 0.024, 70.0, 1.0),
            danger: oklch(0.480, 0.195, 24.0, 1.0),
            danger_ink: oklch(0.992, 0.004, 20.0, 1.0),
            selection: oklch(0.560, 0.160, 248.0, 0.28),
            preedit_underline: oklch(0.560, 0.165, 65.0, 1.0),
            scrim: [12, 18, 30, 145],
            shadow: [15, 23, 42, 46],
            radius_sm: 4.0,
            radius_md: 8.0,
            radius_lg: 12.0,
            space_xs: 4.0,
            space_sm: 8.0,
            space_md: 14.0,
            space_lg: 20.0,
            space_xl: 28.0,
            font_family: String::from("sans-serif"),
            font_mono: String::from("monospace"),
            font_xs: 12.0,
            font_sm: 13.5,
            font_md: 15.0,
            font_lg: 19.0,
            font_xl: 24.0,
        }
    }

    /// WCAG AAA High-Contrast Dark theme (`>= 7:1` body text, sharp focus rings).
    pub fn high_contrast() -> Self {
        let mut t = Self::obsidian();
        t.kind = ThemeKind::HighContrast;
        t.bg = [0, 0, 0, 255];
        t.surface = [12, 14, 20, 255];
        t.surface_elevated = [20, 24, 34, 255];
        t.input_bg = [4, 6, 10, 255];
        t.border = [180, 196, 224, 255];
        t.border_strong = [235, 242, 255, 255];
        t.border_focus = [255, 214, 10, 255];
        t.ink = [255, 255, 255, 255];
        t.ink_muted = [216, 226, 244, 255];
        t.accent = [24, 92, 216, 255];
        t.accent_end = [16, 68, 176, 255];
        t.accent_ink = [255, 255, 255, 255];
        t
    }

    /// Primary button gradient derived directly from theme tokens.
    pub fn accent_gradient(&self) -> GradientPaint {
        GradientPaint {
            start: self.accent,
            end: self.accent_end,
            angle_deg: 180.0,
        }
    }

    /// Empirically verifies every semantic text/background pair obeys WCAG 2.1 AA (`>= 4.5:1`)
    /// and focus borders obey WCAG 2.1 non-text contrast (`>= 3.0:1`).
    pub fn validate_wcag_aa(&self) -> Result<(), Vec<String>> {
        let text_pairs: [(&str, [u8; 4], [u8; 4], f64); 10] = [
            ("ink/bg", self.ink, self.bg, 4.5),
            ("ink/surface", self.ink, self.surface, 4.5),
            ("ink/surface_elevated", self.ink, self.surface_elevated, 4.5),
            ("ink/input_bg", self.ink, self.input_bg, 4.5),
            ("ink_muted/bg", self.ink_muted, self.bg, 4.5),
            ("ink_muted/surface", self.ink_muted, self.surface, 4.5),
            ("accent_ink/accent", self.accent_ink, self.accent, 4.5),
            ("success_ink/success", self.success_ink, self.success, 4.5),
            ("warning_ink/warning", self.warning_ink, self.warning, 4.5),
            ("danger_ink/danger", self.danger_ink, self.danger, 4.5),
        ];
        let mut errs = Vec::new();
        for (name, fg, bg, min_cr) in text_pairs {
            let cr = pair_contrast(fg, bg);
            if cr < min_cr {
                errs.push(format!("{name}: contrast {cr:.2}:1 < {min_cr:.1}:1"));
            }
        }
        let focus_cr = pair_contrast(self.border_focus, self.surface);
        if focus_cr < 3.0 {
            errs.push(format!("border_focus/surface: contrast {focus_cr:.2}:1 < 3.0:1"));
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(errs)
        }
    }
}

fn pair_contrast(fg: [u8; 4], bg: [u8; 4]) -> f64 {
    let a = srgb8_to_oklch(Srgb8::new(fg[0], fg[1], fg[2], 255));
    let b = srgb8_to_oklch(Srgb8::new(bg[0], bg[1], bg[2], 255));
    wcag_contrast_ratio(a, b).unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_oklch_themes_pass_wcag_21_aa() {
        for (name, theme) in [
            ("obsidian", Theme::obsidian()),
            ("porcelain", Theme::porcelain()),
            ("high_contrast", Theme::high_contrast()),
        ] {
            if let Err(errs) = theme.validate_wcag_aa() {
                panic!("Theme '{name}' failed WCAG 2.1 AA: {errs:?}");
            }
        }
    }
}
