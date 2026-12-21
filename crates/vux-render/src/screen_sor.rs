//! Canonical VectorUX Equation-Graph Screen System of Record (`VuxScreenGraph`),
//! Dual-Audience `SnapBlockOp` Compiler, Canonical Pure-Rust JSON Codec + SHA-256,
//! Stateless Multi-Runtime Projection (`project_screen`), and 4 Emblematic Presets.
//!
//! Architectural guarantees:
//! - `#![no_std]` and `#![forbid(unsafe_code)]` inherited from crate root.
//! - **Tier A (Unconditional)**: `BuilderMode`, `RuntimeTarget`, `SpringPreset`,
//!   `ScreenDiagnosticsQ16`, and `ScreenProjectionQ16<'a>` compile with ZERO `f64`,
//!   ZERO `alloc`, and ZERO `font-core-ascii-ui` assumptions (`thumbv6m-none-eabi` safe).
//! - **Tier B (`#[cfg(all(feature = "f64", feature = "alloc"))]`)**: Full `VuxScreenGraph` SoR,
//!   deterministic JSON codec + SHA-256, `compile_snap_blocks`, stateless `project_screen`
//!   across all 6 `RuntimeTarget`s, `TargetDiagnostics`, `ScreenAriaTree` (`vux-aria/1.0`),
//!   and 4 runnable domain presets.

use vux_bsp::RenderBspSliceQ30;
use vux_font::NyquistStatus;
use vux_math::{DisplayClass, RenderInputQ16, VuxError};

use crate::backend::{NoStdBackend, RenderReportQ16};
use crate::braille_tty::BRAILLE_MAX_FRAME_BYTES;

#[cfg(all(feature = "f64", feature = "alloc"))]
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
use core::fmt::Write as _;

#[cfg(all(feature = "f64", feature = "alloc"))]
use vux_bsp::{BspOcclusionBound, MAX_RENDER_BSP_DEPTH, RenderBsp3D};
#[cfg(all(feature = "f64", feature = "alloc"))]
use vux_font::{
    FontMode, FontStyle, GlyphRunSpan, PositionedGlyph, TextDirection,
    check_nyquist_legibility_px, shape_text_run,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
use vux_math::{
    Aabb3, Camera3D, ConformanceTier, ContourSeg2D, CubicBezier3, GradientStop,
    LambOseenVortexField, Line3, MaterialStyle, OklchColor, PI, PaintStyle, PlummerGravityField,
    PrimitiveGeom, QuadBezier3, RationalConicArc3, RenderPrimitive, SpringParams, SpringState,
    Superellipse3, Transform3D, Vec2, Vec3, VectorField3D, Viewport, VuxDiagnostic,
    WendlandCursorField, abs_f64, atan_f64, ot_centroid_morph_sdf, quantize_primitive_to_q16,
    require_finite, rk4_step_guarded, round_ties_even_f64, sdf_sphere_f64, sha256,
    smin_cubic_f64, spring_eval_f64, wcag_contrast_ratio,
};

#[cfg(all(feature = "f64", feature = "alloc"))]
use crate::backend::{
    CameraRig, OwnedRenderInputQ16, RenderInput, checked_subslice, quantize_scene_to_q16,
    quantize_scene_to_q16_with_glyph_grid,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
use crate::braille_tty::BrailleTtyBackend;

// ============================================================================
// Tier A: Unconditional `#![no_std]`, Zero-`f64`, Zero-`alloc` Contracts
// ============================================================================

/// Progressive-disclosure authoring tier in VectorUX visual screen builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuilderMode {
    /// Child-safe direct manipulation + typed snap blocks + curated OKLCH swatches.
    Play,
    /// Multi-runtime layout rules, states, spring presets, and WCAG/Nyquist badges.
    Craft,
    /// Full analytical vector equation, `D_Q`, BSP depth, and SHA-256 inspection.
    Engineer,
}

impl BuilderMode {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Play => "play",
            Self::Craft => "craft",
            Self::Engineer => "engineer",
        }
    }

    #[inline]
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "play" => Some(Self::Play),
            "craft" => Some(Self::Craft),
            "engineer" => Some(Self::Engineer),
            _ => None,
        }
    }
}

/// Target runtime hardware/domain projection derived statelessly from `VuxScreenGraph`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeTarget {
    /// 2D-flattened/orthographic Application UI (`svg_path`, `canvas2d_js`, `webgl2_sdf`, ARIA).
    AppUi,
    /// 3D zero-Z-buffer diegetic Gaming HUD (`RenderBsp3D`, springs, vector fields, focus graph).
    GamingHud,
    /// Temporal keyframe/morph/shader-driven Cinematic title & motion graphics (`rgb_raster`, `webgl2_sdf`).
    Cinematic,
    /// Class 1A `128x64` 1-bit monochrome OLED/E-Ink (`Q16.16`, `Mode 1`, `Mono1BitBackend`).
    PhysicalOled,
    /// Class 0 `80x24` Unicode Braille/ASCII TTY (`Q16.16`, `Mode 1`, `<= 8,192 B`, `BrailleTtyBackend`).
    PhysicalBraille,
    /// Class 2 `640x480` HPGL-2 pen plotter / XY DAC (`Mode 1`, FTB hidden-line clipping).
    PhysicalPlotter,
}

impl RuntimeTarget {
    #[inline]
    pub const fn all() -> [Self; 6] {
        [
            Self::AppUi,
            Self::GamingHud,
            Self::Cinematic,
            Self::PhysicalOled,
            Self::PhysicalBraille,
            Self::PhysicalPlotter,
        ]
    }

    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AppUi => "app_ui",
            Self::GamingHud => "gaming_hud",
            Self::Cinematic => "cinematic",
            Self::PhysicalOled => "physical_oled",
            Self::PhysicalBraille => "physical_braille",
            Self::PhysicalPlotter => "physical_plotter",
        }
    }

    #[inline]
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "app_ui" => Some(Self::AppUi),
            "gaming_hud" => Some(Self::GamingHud),
            "cinematic" => Some(Self::Cinematic),
            "physical_oled" => Some(Self::PhysicalOled),
            "physical_braille" => Some(Self::PhysicalBraille),
            "physical_plotter" => Some(Self::PhysicalPlotter),
            _ => None,
        }
    }

    #[inline]
    pub const fn display_class(self) -> DisplayClass {
        match self {
            Self::AppUi | Self::PhysicalPlotter => DisplayClass::Class2Vector,
            Self::GamingHud => DisplayClass::Class3GpuSdf,
            Self::Cinematic => DisplayClass::Class1BRgbRaster,
            Self::PhysicalOled => DisplayClass::Class1AMono1Bit,
            Self::PhysicalBraille => DisplayClass::Class0BrailleTty,
        }
    }
}

/// Curated child-safe analytical spring presets (mapped to exact `SpringParams` under `f64`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpringPreset {
    Snappy,
    Gentle,
    Bouncy,
    Critical,
}

impl SpringPreset {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Snappy => "snappy",
            Self::Gentle => "gentle",
            Self::Bouncy => "bouncy",
            Self::Critical => "critical",
        }
    }

    #[inline]
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "snappy" => Some(Self::Snappy),
            "gentle" => Some(Self::Gentle),
            "bouncy" => Some(Self::Bouncy),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }

    #[cfg(feature = "f64")]
    #[inline]
    pub const fn to_spring_params(self) -> SpringParams {
        match self {
            Self::Snappy => SpringParams {
                omega0: 28.0,
                zeta: 0.85,
                eps_pos: 1.0e-4,
                eps_vel: 1.0e-4,
            },
            Self::Gentle => SpringParams {
                omega0: 12.0,
                zeta: 0.90,
                eps_pos: 1.0e-4,
                eps_vel: 1.0e-4,
            },
            Self::Bouncy => SpringParams {
                omega0: 22.0,
                zeta: 0.42,
                eps_pos: 1.0e-4,
                eps_vel: 1.0e-4,
            },
            Self::Critical => SpringParams {
                omega0: 18.0,
                zeta: 1.0,
                eps_pos: 1.0e-4,
                eps_vel: 1.0e-4,
            },
        }
    }
}

/// Pure-integer `#![no_std]` zero-alloc target diagnostic summary for Class 0/1A hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenDiagnosticsQ16 {
    pub out_of_dq_count: u16,
    pub nyquist_status: NyquistStatus,
    pub nyquist_warnings: u16,
    pub braille_bytes: u32,
    pub braille_within_cap: bool,
    pub bsp_depth: u8,
    /// Minimum WCAG contrast ratio scaled by 1,000 (`4500` == `4.5:1`).
    pub min_contrast_milli: u32,
    pub wcag_aa_failures: u16,
}

impl ScreenDiagnosticsQ16 {
    #[inline]
    pub const fn default_ok() -> Self {
        Self {
            out_of_dq_count: 0,
            nyquist_status: NyquistStatus::FullAsciiLegible,
            nyquist_warnings: 0,
            braille_bytes: 0,
            braille_within_cap: true,
            bsp_depth: 0,
            min_contrast_milli: 21_000,
            wcag_aa_failures: 0,
        }
    }

    #[inline]
    pub const fn is_all_clear(&self) -> bool {
        self.out_of_dq_count == 0
            && self.nyquist_warnings == 0
            && self.braille_within_cap
            && self.wcag_aa_failures == 0
    }

    #[inline]
    pub const fn braille_cap_bytes() -> usize {
        BRAILLE_MAX_FRAME_BYTES
    }
}

/// Zero-copy, zero-float, zero-alloc Class 0/1A screen projection container.
#[derive(Debug, Clone, Copy)]
pub struct ScreenProjectionQ16<'a> {
    pub target: RuntimeTarget,
    pub input: RenderInputQ16<'a>,
    pub bsp: Option<RenderBspSliceQ30<'a>>,
    pub diagnostics: ScreenDiagnosticsQ16,
    pub sor_sha256: [u8; 32],
}

impl<'a> ScreenProjectionQ16<'a> {
    #[inline]
    pub const fn new(
        target: RuntimeTarget,
        input: RenderInputQ16<'a>,
        bsp: Option<RenderBspSliceQ30<'a>>,
        diagnostics: ScreenDiagnosticsQ16,
        sor_sha256: [u8; 32],
    ) -> Self {
        Self {
            target,
            input,
            bsp,
            diagnostics,
            sor_sha256,
        }
    }

    #[inline]
    pub fn render_with_backend<B: NoStdBackend>(
        &self,
        backend: &B,
        out_buf: &mut [u8],
    ) -> Result<RenderReportQ16, VuxError> {
        backend.render_q16(&self.input, self.bsp.as_ref(), out_buf)
    }
}

// ============================================================================
// Tier B: `#[cfg(all(feature = "f64", feature = "alloc"))]` Equation-Graph SoR
// ============================================================================

#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod sor_host {
    use super::*;

    /// Legacy schema v1 version supported for deterministic forward migration (`migrate_sor_v1_to_v2`).
    pub const SCREEN_SOR_SCHEMA_VERSION_V1: u32 = 1;
    /// Canonical schema version of `VuxScreenGraph` (`v2` bidirectional AST + multiplayer ordering).
    pub const SCREEN_SOR_SCHEMA_VERSION: u32 = 2;
    /// Canonical schema version of `ScreenAriaTree` (aligned with `vux-aria/1.0`).
    pub const SCREEN_ARIA_SCHEMA_VERSION: &str = "vux-aria/1.0";

    const FRAC_ALPHABET: &[u8; 62] =
        b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    const MAX_FRACTIONAL_ORDER_BYTES: usize = 64;
    const MAX_SOURCE_NODE_ID_BYTES: usize = 256;

    /// Deterministic fixed-width base-62 lexicographic fractional index for sibling ordinal `idx`.
    pub fn fractional_index_for_ordinal(idx: usize) -> String {
        let mut n = idx;
        let mut buf = [b'0'; 5];
        buf[0] = b'a';
        for slot in buf[1..5].iter_mut().rev() {
            *slot = FRAC_ALPHABET[n % 62];
            n /= 62;
        }
        String::from_utf8(buf.to_vec()).unwrap_or_else(|_| "a0000".to_string())
    }

    fn frac_digit_index(b: u8) -> Option<usize> {
        FRAC_ALPHABET.iter().position(|&c| c == b)
    }

    /// Computes a deterministic ASCII lexicographic fractional key strictly between `prev` and `next`.
    ///
    /// Guarantees `prev < result < next` under standard UTF-8/ASCII `str::cmp` for any valid base-62
    /// bounds `prev < next`.
    pub fn fractional_index_between(prev: Option<&str>, next: Option<&str>) -> String {
        let lo = prev.unwrap_or("a0000");
        let hi = next.unwrap_or("azzzz");
        if prev.is_none() && next.is_none() {
            return "a0000".to_string();
        }
        if prev.is_none() {
            let nb = hi.as_bytes();
            if let Some(&first) = nb.first()
                && let Some(idx) = frac_digit_index(first)
                && idx > 0
            {
                let mut s = String::new();
                s.push(FRAC_ALPHABET[idx - 1] as char);
                s.push_str("V000");
                if s.as_str() < hi {
                    return s;
                }
            }
            return "00000".to_string();
        }
        if next.is_none() {
            let mut out = String::from(lo);
            let mut bytes = out.into_bytes();
            for b in bytes.iter_mut().rev() {
                if let Some(idx) = frac_digit_index(*b)
                    && idx + 1 < FRAC_ALPHABET.len()
                {
                    *b = FRAC_ALPHABET[idx + 1];
                    out = String::from_utf8(bytes).unwrap_or_else(|_| format!("{lo}V"));
                    return out;
                }
            }
            return format!("{lo}V");
        }
        if lo >= hi {
            return format!("{lo}V");
        }
        let lb = lo.as_bytes();
        let hb = hi.as_bytes();
        let max_len = lb.len().max(hb.len());
        let mut out = Vec::with_capacity(max_len + 2);
        for i in 0..=max_len {
            let ld = lb.get(i).and_then(|&b| frac_digit_index(b)).unwrap_or(0);
            let hd = hb
                .get(i)
                .and_then(|&b| frac_digit_index(b))
                .unwrap_or(FRAC_ALPHABET.len() - 1);
            if ld == hd {
                out.push(FRAC_ALPHABET[ld]);
                continue;
            }
            if hd > ld + 1 {
                out.push(FRAC_ALPHABET[(ld + hd) / 2]);
                let cand = String::from_utf8(out.clone()).unwrap_or_else(|_| format!("{lo}V"));
                if cand.as_str() > lo && cand.as_str() < hi {
                    return cand;
                }
                return format!("{lo}V");
            }
            out.push(FRAC_ALPHABET[ld]);
            // Find next suffix digit strictly greater than `lo`'s remainder
            let mut j = i + 1;
            while j < lb.len() {
                let rem = frac_digit_index(lb[j]).unwrap_or(0);
                if rem + 1 < FRAC_ALPHABET.len() {
                    out.push(FRAC_ALPHABET[(rem + FRAC_ALPHABET.len()) / 2]);
                    let cand = String::from_utf8(out.clone()).unwrap_or_else(|_| format!("{lo}V"));
                    if cand.as_str() > lo && cand.as_str() < hi {
                        return cand;
                    }
                    break;
                }
                out.push(FRAC_ALPHABET[rem]);
                j += 1;
            }
            let mut fallback = String::from_utf8(out.clone()).unwrap_or_else(|_| String::from(lo));
            fallback.push('V');
            if fallback.as_str() > lo && fallback.as_str() < hi {
                return fallback;
            }
            break;
        }
        format!("{lo}V")
    }

    fn validate_fractional_order(s: &str) -> Result<(), VuxError> {
        if s.len() > MAX_FRACTIONAL_ORDER_BYTES {
            return Err(VuxError::InvalidFormat);
        }
        if !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(VuxError::InvalidFormat);
        }
        Ok(())
    }

    fn validate_source_node_id(sid: Option<&str>) -> Result<(), VuxError> {
        if let Some(s) = sid
            && (s.is_empty()
                || s.len() > MAX_SOURCE_NODE_ID_BYTES
                || s.bytes().any(|b| b < 0x20 || b == 0x7f))
        {
            return Err(VuxError::InvalidFormat);
        }
        Ok(())
    }

    const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;
    const MAX_JSON_DEPTH: u16 = 64;
    const MAX_JSON_ITEMS: usize = 16_384;

    #[inline]
    const fn preferred_high_res_font_mode() -> FontMode {
        #[cfg(feature = "font-mode2")]
        {
            FontMode::Mode2MultiMasterClosed
        }
        #[cfg(not(feature = "font-mode2"))]
        {
            FontMode::Mode1MinkowskiStroke
        }
    }

    #[inline]
    const fn nyquist_rank(s: NyquistStatus) -> u8 {
        match s {
            NyquistStatus::FullAsciiLegible => 0,
            NyquistStatus::DegradedUppercase => 1,
            NyquistStatus::SymbolicBrailleFallback => 2,
        }
    }

    #[inline]
    fn norm_zero(v: f64) -> f64 {
        if v == 0.0 { 0.0 } else { v }
    }

    #[inline]
    const fn vec3_splat(v: f64) -> Vec3 {
        Vec3::new(v, v, v)
    }

    #[inline]
    fn req_vec2(v: Vec2) -> Result<Vec2, VuxError> {
        v.require_finite()?;
        Ok(v)
    }

    #[inline]
    fn req_vec3(v: Vec3) -> Result<Vec3, VuxError> {
        v.require_finite()?;
        Ok(v)
    }

    fn req_paint(p: PaintStyle) -> Result<(), VuxError> {
        match p {
            PaintStyle::Solid(c) => {
                c.require_finite()?;
            }
            PaintStyle::LinearGradient { p0, p1, .. } => {
                req_vec2(p0)?;
                req_vec2(p1)?;
            }
            PaintStyle::RadialGradient { c0, r0, c1, r1, .. } => {
                req_vec2(c0)?;
                require_finite(r0)?;
                req_vec2(c1)?;
                require_finite(r1)?;
            }
            PaintStyle::Pattern { tile_w, tile_h, .. } => {
                require_finite(tile_w)?;
                require_finite(tile_h)?;
            }
        }
        Ok(())
    }

    fn req_material(m: &MaterialStyle) -> Result<(), VuxError> {
        req_paint(m.fill)?;
        req_paint(m.stroke)?;
        require_finite(m.stroke_width)?;
        require_finite(m.bevel_radius)?;
        require_finite(m.sdf_feather)?;
        Ok(())
    }

    fn req_geom(g: &PrimitiveGeom) -> Result<(), VuxError> {
        match *g {
            PrimitiveGeom::Line(l) => {
                req_vec3(l.p0)?;
                req_vec3(l.p1)?;
            }
            PrimitiveGeom::QuadBezier(q) => {
                req_vec3(q.p0)?;
                req_vec3(q.p1)?;
                req_vec3(q.p2)?;
            }
            PrimitiveGeom::CubicBezier(c) => {
                req_vec3(c.p0)?;
                req_vec3(c.p1)?;
                req_vec3(c.p2)?;
                req_vec3(c.p3)?;
            }
            PrimitiveGeom::RationalArc(a) => {
                req_vec3(a.p0)?;
                req_vec3(a.p1)?;
                req_vec3(a.p2)?;
                require_finite(a.w0)?;
                require_finite(a.w1)?;
                require_finite(a.w2)?;
            }
            PrimitiveGeom::Superellipse(s) => {
                req_vec3(s.center)?;
                req_vec3(s.e1)?;
                req_vec3(s.e2)?;
                require_finite(s.a)?;
                require_finite(s.b)?;
                require_finite(s.eps)?;
            }
            PrimitiveGeom::Sphere { center, radius } => {
                req_vec3(center)?;
                require_finite(radius)?;
                if radius < 0.0 {
                    return Err(VuxError::InvalidDimension);
                }
            }
            PrimitiveGeom::RoundedBox {
                center,
                half_extents,
                radius,
            } => {
                req_vec3(center)?;
                req_vec3(half_extents)?;
                require_finite(radius)?;
                if half_extents.x < 0.0 || half_extents.y < 0.0 || half_extents.z < 0.0 || radius < 0.0 {
                    return Err(VuxError::InvalidDimension);
                }
            }
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            } => {
                req_vec3(center)?;
                require_finite(half_extents_xy[0])?;
                require_finite(half_extents_xy[1])?;
                require_finite(corner_radius)?;
                require_finite(half_depth_z)?;
                require_finite(bevel_radius)?;
                if half_extents_xy[0] < 0.0
                    || half_extents_xy[1] < 0.0
                    || corner_radius < 0.0
                    || half_depth_z < 0.0
                    || bevel_radius < 0.0
                {
                    return Err(VuxError::InvalidDimension);
                }
            }
            PrimitiveGeom::ClosedContour2D {
                z_center,
                half_depth_z,
                ..
            } => {
                require_finite(z_center)?;
                require_finite(half_depth_z)?;
            }
            PrimitiveGeom::Capsule { a, b, radius } => {
                req_vec3(a)?;
                req_vec3(b)?;
                require_finite(radius)?;
            }
            PrimitiveGeom::Torus {
                center,
                normal,
                major_r,
                minor_r,
            } => {
                req_vec3(center)?;
                req_vec3(normal)?;
                require_finite(major_r)?;
                require_finite(minor_r)?;
            }
            PrimitiveGeom::Superquadric {
                center,
                semi_axes,
                eps1,
                eps2,
                ..
            } => {
                req_vec3(center)?;
                req_vec3(semi_axes)?;
                require_finite(eps1)?;
                require_finite(eps2)?;
            }
            PrimitiveGeom::QuadPanel {
                corners,
                corner_radius,
                thickness,
            } => {
                for c in corners {
                    req_vec3(c)?;
                }
                require_finite(corner_radius)?;
                require_finite(thickness)?;
            }
            PrimitiveGeom::ColorSlice2D {
                center,
                half_extents,
                hue_rad,
            } => {
                req_vec3(center)?;
                req_vec2(half_extents)?;
                require_finite(hue_rad)?;
            }
        }
        Ok(())
    }

    fn geom_center(g: &PrimitiveGeom) -> Vec3 {
        match *g {
            PrimitiveGeom::Line(l) => (l.p0 + l.p1) * 0.5,
            PrimitiveGeom::QuadBezier(q) => (q.p0 + q.p1 + q.p2) * (1.0 / 3.0),
            PrimitiveGeom::CubicBezier(c) => (c.p0 + c.p1 + c.p2 + c.p3) * 0.25,
            PrimitiveGeom::RationalArc(a) => (a.p0 + a.p1 + a.p2) * (1.0 / 3.0),
            PrimitiveGeom::Superellipse(s) => s.center,
            PrimitiveGeom::Sphere { center, .. }
            | PrimitiveGeom::RoundedBox { center, .. }
            | PrimitiveGeom::ExtrudedRoundedRect { center, .. }
            | PrimitiveGeom::Torus { center, .. }
            | PrimitiveGeom::Superquadric { center, .. }
            | PrimitiveGeom::ColorSlice2D { center, .. } => center,
            PrimitiveGeom::ClosedContour2D { z_center, .. } => Vec3::new(0.0, 0.0, z_center),
            PrimitiveGeom::Capsule { a, b, .. } => (a + b) * 0.5,
            PrimitiveGeom::QuadPanel { corners, .. } => {
                (corners[0] + corners[1] + corners[2] + corners[3]) * 0.25
            }
        }
    }

    fn translate_geom(g: PrimitiveGeom, delta: Vec3) -> PrimitiveGeom {
        match g {
            PrimitiveGeom::Line(l) => PrimitiveGeom::Line(Line3::new(l.p0 + delta, l.p1 + delta)),
            PrimitiveGeom::QuadBezier(q) => {
                PrimitiveGeom::QuadBezier(QuadBezier3::new(q.p0 + delta, q.p1 + delta, q.p2 + delta))
            }
            PrimitiveGeom::CubicBezier(c) => PrimitiveGeom::CubicBezier(CubicBezier3::new(
                c.p0 + delta,
                c.p1 + delta,
                c.p2 + delta,
                c.p3 + delta,
            )),
            PrimitiveGeom::RationalArc(a) => PrimitiveGeom::RationalArc(RationalConicArc3::new(
                a.p0 + delta,
                a.p1 + delta,
                a.p2 + delta,
                a.w0,
                a.w1,
                a.w2,
            )),
            PrimitiveGeom::Superellipse(mut s) => {
                s.center = s.center + delta;
                PrimitiveGeom::Superellipse(s)
            }
            PrimitiveGeom::Sphere { center, radius } => PrimitiveGeom::Sphere {
                center: center + delta,
                radius,
            },
            PrimitiveGeom::RoundedBox {
                center,
                half_extents,
                radius,
            } => PrimitiveGeom::RoundedBox {
                center: center + delta,
                half_extents,
                radius,
            },
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            } => PrimitiveGeom::ExtrudedRoundedRect {
                center: center + delta,
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            },
            PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                z_center,
                half_depth_z,
                fill_rule_evenodd,
            } => PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                z_center: z_center + delta.z,
                half_depth_z,
                fill_rule_evenodd,
            },
            PrimitiveGeom::Capsule { a, b, radius } => PrimitiveGeom::Capsule {
                a: a + delta,
                b: b + delta,
                radius,
            },
            PrimitiveGeom::Torus {
                center,
                normal,
                major_r,
                minor_r,
            } => PrimitiveGeom::Torus {
                center: center + delta,
                normal,
                major_r,
                minor_r,
            },
            PrimitiveGeom::Superquadric {
                center,
                semi_axes,
                eps1,
                eps2,
                leaf_id,
            } => PrimitiveGeom::Superquadric {
                center: center + delta,
                semi_axes,
                eps1,
                eps2,
                leaf_id,
            },
            PrimitiveGeom::QuadPanel {
                corners,
                corner_radius,
                thickness,
            } => PrimitiveGeom::QuadPanel {
                corners: [
                    corners[0] + delta,
                    corners[1] + delta,
                    corners[2] + delta,
                    corners[3] + delta,
                ],
                corner_radius,
                thickness,
            },
            PrimitiveGeom::ColorSlice2D {
                center,
                half_extents,
                hue_rad,
            } => PrimitiveGeom::ColorSlice2D {
                center: center + delta,
                half_extents,
                hue_rad,
            },
        }
    }

    fn flatten_geom_z(g: PrimitiveGeom, z: f64) -> PrimitiveGeom {
        match g {
            PrimitiveGeom::Line(l) => PrimitiveGeom::Line(Line3::new(
                Vec3::new(l.p0.x, l.p0.y, z),
                Vec3::new(l.p1.x, l.p1.y, z),
            )),
            PrimitiveGeom::QuadBezier(q) => PrimitiveGeom::QuadBezier(QuadBezier3::new(
                Vec3::new(q.p0.x, q.p0.y, z),
                Vec3::new(q.p1.x, q.p1.y, z),
                Vec3::new(q.p2.x, q.p2.y, z),
            )),
            PrimitiveGeom::CubicBezier(c) => PrimitiveGeom::CubicBezier(CubicBezier3::new(
                Vec3::new(c.p0.x, c.p0.y, z),
                Vec3::new(c.p1.x, c.p1.y, z),
                Vec3::new(c.p2.x, c.p2.y, z),
                Vec3::new(c.p3.x, c.p3.y, z),
            )),
            PrimitiveGeom::RationalArc(a) => PrimitiveGeom::RationalArc(RationalConicArc3::new(
                Vec3::new(a.p0.x, a.p0.y, z),
                Vec3::new(a.p1.x, a.p1.y, z),
                Vec3::new(a.p2.x, a.p2.y, z),
                a.w0,
                a.w1,
                a.w2,
            )),
            PrimitiveGeom::Superellipse(mut s) => {
                s.center.z = z;
                s.e1.z = 0.0;
                s.e2.z = 0.0;
                PrimitiveGeom::Superellipse(s)
            }
            PrimitiveGeom::Sphere { center, radius } => PrimitiveGeom::Sphere {
                center: Vec3::new(center.x, center.y, z),
                radius,
            },
            PrimitiveGeom::RoundedBox {
                center,
                half_extents,
                radius,
            } => PrimitiveGeom::RoundedBox {
                center: Vec3::new(center.x, center.y, z),
                half_extents: Vec3::new(half_extents.x, half_extents.y, 0.05),
                radius: radius.min(0.05),
            },
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy,
                corner_radius,
                ..
            } => PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(center.x, center.y, z),
                half_extents_xy,
                corner_radius,
                half_depth_z: 0.01,
                bevel_radius: 0.0,
            },
            PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                fill_rule_evenodd,
                ..
            } => PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                z_center: z,
                half_depth_z: 0.01,
                fill_rule_evenodd,
            },
            PrimitiveGeom::Capsule { a, b, radius } => PrimitiveGeom::Capsule {
                a: Vec3::new(a.x, a.y, z),
                b: Vec3::new(b.x, b.y, z),
                radius,
            },
            PrimitiveGeom::Torus {
                center,
                major_r,
                minor_r,
                ..
            } => PrimitiveGeom::Torus {
                center: Vec3::new(center.x, center.y, z),
                normal: Vec3::Z,
                major_r,
                minor_r,
            },
            PrimitiveGeom::Superquadric {
                center,
                semi_axes,
                eps1,
                eps2,
                leaf_id,
            } => PrimitiveGeom::Superquadric {
                center: Vec3::new(center.x, center.y, z),
                semi_axes: Vec3::new(semi_axes.x, semi_axes.y, 0.05),
                eps1,
                eps2,
                leaf_id,
            },
            PrimitiveGeom::QuadPanel {
                corners,
                corner_radius,
                ..
            } => PrimitiveGeom::QuadPanel {
                corners: [
                    Vec3::new(corners[0].x, corners[0].y, z),
                    Vec3::new(corners[1].x, corners[1].y, z),
                    Vec3::new(corners[2].x, corners[2].y, z),
                    Vec3::new(corners[3].x, corners[3].y, z),
                ],
                corner_radius,
                thickness: 0.01,
            },
            PrimitiveGeom::ColorSlice2D {
                center,
                half_extents,
                hue_rad,
            } => PrimitiveGeom::ColorSlice2D {
                center: Vec3::new(center.x, center.y, z),
                half_extents,
                hue_rad,
            },
        }
    }

    pub fn compute_primitive_aabb(geom: PrimitiveGeom, contour_segs: &[ContourSeg2D]) -> Aabb3 {
        match geom {
            PrimitiveGeom::Line(l) => Aabb3::from_point(l.p0).expand_point(l.p1),
            PrimitiveGeom::QuadBezier(q) => Aabb3::from_point(q.p0)
                .expand_point(q.p1)
                .expand_point(q.p2),
            PrimitiveGeom::CubicBezier(c) => Aabb3::from_point(c.p0)
                .expand_point(c.p1)
                .expand_point(c.p2)
                .expand_point(c.p3),
            PrimitiveGeom::RationalArc(a) => Aabb3::from_point(a.p0)
                .expand_point(a.p1)
                .expand_point(a.p2),
            PrimitiveGeom::Superellipse(s) => {
                let r = s.e1.abs() * abs_f64(s.a) + s.e2.abs() * abs_f64(s.b);
                Aabb3 {
                    min: s.center - r,
                    max: s.center + r,
                }
            }
            PrimitiveGeom::Sphere { center, radius } => {
                let r = abs_f64(radius);
                Aabb3 {
                    min: center - vec3_splat(r),
                    max: center + vec3_splat(r),
                }
            }
            PrimitiveGeom::RoundedBox {
                center,
                half_extents,
                ..
            } => {
                let he = half_extents.abs();
                Aabb3 {
                    min: center - he,
                    max: center + he,
                }
            }
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy,
                half_depth_z,
                ..
            } => {
                let he = Vec3::new(
                    abs_f64(half_extents_xy[0]),
                    abs_f64(half_extents_xy[1]),
                    abs_f64(half_depth_z),
                );
                Aabb3 {
                    min: center - he,
                    max: center + he,
                }
            }
            PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                z_center,
                half_depth_z,
                ..
            } => {
                let start = seg_offset as usize;
                let end = start.saturating_add(seg_len as usize).min(contour_segs.len());
                let hz = abs_f64(half_depth_z);
                if start >= end {
                    return Aabb3 {
                        min: Vec3::new(-0.5, -0.5, z_center - hz),
                        max: Vec3::new(0.5, 0.5, z_center + hz),
                    };
                }
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                for seg in &contour_segs[start..end] {
                    let pts: &[Vec2] = match seg {
                        ContourSeg2D::Line { p0, p1 } => &[*p0, *p1],
                        ContourSeg2D::Quad { p0, p1, p2 } => &[*p0, *p1, *p2],
                        ContourSeg2D::Cubic { p0, p1, p2, p3 } => &[*p0, *p1, *p2, *p3],
                    };
                    for p in pts {
                        if p.x < min_x {
                            min_x = p.x;
                        }
                        if p.y < min_y {
                            min_y = p.y;
                        }
                        if p.x > max_x {
                            max_x = p.x;
                        }
                        if p.y > max_y {
                            max_y = p.y;
                        }
                    }
                }
                Aabb3 {
                    min: Vec3::new(min_x, min_y, z_center - hz),
                    max: Vec3::new(max_x, max_y, z_center + hz),
                }
            }
            PrimitiveGeom::Capsule { a, b, radius } => {
                let r = abs_f64(radius);
                let base = Aabb3::from_point(a).expand_point(b);
                Aabb3 {
                    min: base.min - vec3_splat(r),
                    max: base.max + vec3_splat(r),
                }
            }
            PrimitiveGeom::Torus {
                center,
                major_r,
                minor_r,
                ..
            } => {
                let r = abs_f64(major_r) + abs_f64(minor_r);
                Aabb3 {
                    min: center - vec3_splat(r),
                    max: center + vec3_splat(r),
                }
            }
            PrimitiveGeom::Superquadric {
                center, semi_axes, ..
            } => {
                let sa = semi_axes.abs();
                Aabb3 {
                    min: center - sa,
                    max: center + sa,
                }
            }
            PrimitiveGeom::QuadPanel {
                corners, thickness, ..
            } => {
                let base = Aabb3::from_point(corners[0])
                    .expand_point(corners[1])
                    .expand_point(corners[2])
                    .expand_point(corners[3]);
                let pad = abs_f64(thickness) * 0.5;
                Aabb3 {
                    min: base.min - vec3_splat(pad),
                    max: base.max + vec3_splat(pad),
                }
            }
            PrimitiveGeom::ColorSlice2D {
                center,
                half_extents,
                ..
            } => {
                let he = Vec3::new(abs_f64(half_extents.x), abs_f64(half_extents.y), 0.01);
                Aabb3 {
                    min: center - he,
                    max: center + he,
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // SoR Graph Types
    // ------------------------------------------------------------------------

    /// Declarative spatial layout equation rule (`+Y` up, `--vux-depth` Z layer).
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum LayoutRule {
        Fixed {
            x: f64,
            y: f64,
            w: f64,
            h: f64,
            depth_z: f64,
        },
        Hug {
            pad_x: f64,
            pad_y: f64,
            depth_z: f64,
        },
        Fill {
            margin: f64,
            depth_z: f64,
        },
        StackRow {
            x: f64,
            y: f64,
            gap: f64,
            align_y: f64,
            depth_z: f64,
        },
        StackCol {
            x: f64,
            y: f64,
            gap: f64,
            align_x: f64,
            depth_z: f64,
        },
        Anchor {
            anchor_x: f64,
            anchor_y: f64,
            offset_x: f64,
            offset_y: f64,
            depth_z: f64,
        },
    }

    impl LayoutRule {
        #[inline]
        pub const fn origin_xy(&self) -> (f64, f64) {
            match *self {
                Self::Fixed { x, y, .. }
                | Self::StackRow { x, y, .. }
                | Self::StackCol { x, y, .. } => (x, y),
                Self::Anchor {
                    anchor_x,
                    anchor_y,
                    offset_x,
                    offset_y,
                    ..
                } => (anchor_x + offset_x, anchor_y + offset_y),
                Self::Hug { .. } | Self::Fill { .. } => (0.0, 0.0),
            }
        }

        #[inline]
        pub const fn depth_z(&self) -> f64 {
            match *self {
                Self::Fixed { depth_z, .. }
                | Self::Hug { depth_z, .. }
                | Self::Fill { depth_z, .. }
                | Self::StackRow { depth_z, .. }
                | Self::StackCol { depth_z, .. }
                | Self::Anchor { depth_z, .. } => depth_z,
            }
        }

        #[inline]
        pub const fn with_depth_z(self, new_depth_z: f64) -> Self {
            match self {
                Self::Fixed { x, y, w, h, .. } => Self::Fixed {
                    x,
                    y,
                    w,
                    h,
                    depth_z: new_depth_z,
                },
                Self::Hug { pad_x, pad_y, .. } => Self::Hug {
                    pad_x,
                    pad_y,
                    depth_z: new_depth_z,
                },
                Self::Fill { margin, .. } => Self::Fill {
                    margin,
                    depth_z: new_depth_z,
                },
                Self::StackRow { x, y, gap, align_y, .. } => Self::StackRow {
                    x,
                    y,
                    gap,
                    align_y,
                    depth_z: new_depth_z,
                },
                Self::StackCol { x, y, gap, align_x, .. } => Self::StackCol {
                    x,
                    y,
                    gap,
                    align_x,
                    depth_z: new_depth_z,
                },
                Self::Anchor {
                    anchor_x,
                    anchor_y,
                    offset_x,
                    offset_y,
                    ..
                } => Self::Anchor {
                    anchor_x,
                    anchor_y,
                    offset_x,
                    offset_y,
                    depth_z: new_depth_z,
                },
            }
        }

        pub fn require_finite(&self) -> Result<(), VuxError> {
            match *self {
                Self::Fixed {
                    x,
                    y,
                    w,
                    h,
                    depth_z,
                } => {
                    require_finite(x)?;
                    require_finite(y)?;
                    require_finite(w)?;
                    require_finite(h)?;
                    require_finite(depth_z)?;
                }
                Self::Hug {
                    pad_x,
                    pad_y,
                    depth_z,
                } => {
                    require_finite(pad_x)?;
                    require_finite(pad_y)?;
                    require_finite(depth_z)?;
                }
                Self::Fill { margin, depth_z } => {
                    require_finite(margin)?;
                    require_finite(depth_z)?;
                }
                Self::StackRow {
                    x,
                    y,
                    gap,
                    align_y,
                    depth_z,
                } => {
                    require_finite(x)?;
                    require_finite(y)?;
                    require_finite(gap)?;
                    require_finite(align_y)?;
                    require_finite(depth_z)?;
                }
                Self::StackCol {
                    x,
                    y,
                    gap,
                    align_x,
                    depth_z,
                } => {
                    require_finite(x)?;
                    require_finite(y)?;
                    require_finite(gap)?;
                    require_finite(align_x)?;
                    require_finite(depth_z)?;
                }
                Self::Anchor {
                    anchor_x,
                    anchor_y,
                    offset_x,
                    offset_y,
                    depth_z,
                } => {
                    require_finite(anchor_x)?;
                    require_finite(anchor_y)?;
                    require_finite(offset_x)?;
                    require_finite(offset_y)?;
                    require_finite(depth_z)?;
                }
            }
            Ok(())
        }
    }

    /// Analytical text payload stored inside a `ScreenNode`.
    #[derive(Debug, Clone, PartialEq)]
    pub struct ScreenTextSpec {
        pub content: String,
        pub style: FontStyle,
        pub color: OklchColor,
        pub offset: Vec3,
    }

    impl ScreenTextSpec {
        pub fn require_finite(&self) -> Result<(), VuxError> {
            require_finite(self.style.size_em)?;
            require_finite(self.style.slant_rad)?;
            require_finite(self.style.extrude_depth)?;
            require_finite(self.style.tracking)?;
            self.color.require_finite()?;
            self.offset.require_finite()?;
            Ok(())
        }
    }

    /// Analytical 2nd-order damped spring binding.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct SpringBinding {
        pub preset: SpringPreset,
        pub params: SpringParams,
        pub initial: SpringState,
    }

    impl SpringBinding {
        #[inline]
        pub fn from_preset(preset: SpringPreset, initial: SpringState) -> Self {
            Self {
                preset,
                params: preset.to_spring_params(),
                initial,
            }
        }

        pub fn validate(&self) -> Result<(), VuxError> {
            self.params.validate()?;
            self.initial.require_finite()?;
            Ok(())
        }
    }

    /// Analytical 3D vector field descriptor for RK4 streamline / cursor-warp effects.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum VectorFieldSpec {
        PlummerGravity {
            center: Vec3,
            strength: f64,
            softening_r0: f64,
        },
        LambOseenVortex {
            center: Vec3,
            axis: Vec3,
            circulation: f64,
            core_r0: f64,
        },
        WendlandCursor {
            center: Vec3,
            radius: f64,
            strength: f64,
        },
    }

    impl VectorFieldSpec {
        pub fn validate(&self) -> Result<(), VuxError> {
            match *self {
                Self::PlummerGravity {
                    center,
                    strength,
                    softening_r0,
                } => {
                    let _ = PlummerGravityField::new(center, strength, softening_r0)?;
                }
                Self::LambOseenVortex {
                    center,
                    axis,
                    circulation,
                    core_r0,
                } => {
                    let _ = LambOseenVortexField::new(center, axis, circulation, core_r0)?;
                }
                Self::WendlandCursor {
                    center,
                    radius,
                    strength,
                } => {
                    let _ = WendlandCursorField::new(center, radius, strength)?;
                }
            }
            Ok(())
        }

        pub fn eval_at(&self, p: Vec3) -> Result<Vec3, VuxError> {
            match *self {
                Self::PlummerGravity {
                    center,
                    strength,
                    softening_r0,
                } => PlummerGravityField::new(center, strength, softening_r0)?.evaluate(p),
                Self::LambOseenVortex {
                    center,
                    axis,
                    circulation,
                    core_r0,
                } => LambOseenVortexField::new(center, axis, circulation, core_r0)?.evaluate(p),
                Self::WendlandCursor {
                    center,
                    radius,
                    strength,
                } => WendlandCursorField::new(center, radius, strength)?.evaluate(p),
            }
        }

        pub fn rk4_step(
            &self,
            p: Vec3,
            h_try: f64,
            delta_d: f64,
        ) -> Result<Option<(CubicBezier3, f64)>, VuxError> {
            match *self {
                Self::PlummerGravity {
                    center,
                    strength,
                    softening_r0,
                } => {
                    let f = PlummerGravityField::new(center, strength, softening_r0)?;
                    rk4_step_guarded(&f, p, h_try, delta_d)
                }
                Self::LambOseenVortex {
                    center,
                    axis,
                    circulation,
                    core_r0,
                } => {
                    let f = LambOseenVortexField::new(center, axis, circulation, core_r0)?;
                    rk4_step_guarded(&f, p, h_try, delta_d)
                }
                Self::WendlandCursor {
                    center,
                    radius,
                    strength,
                } => {
                    let f = WendlandCursorField::new(center, radius, strength)?;
                    rk4_step_guarded(&f, p, h_try, delta_d)
                }
            }
        }
    }

    /// Canonical node inside `VuxScreenGraph`.
    #[derive(Debug, Clone, PartialEq)]
    pub struct ScreenNode {
        pub id: u32,
        pub name: String,
        pub role: String,
        pub aria_label: String,
        pub focusable: bool,
        pub tab_index: Option<i32>,
        pub parent: Option<u32>,
        pub layout: LayoutRule,
        pub geom: Option<PrimitiveGeom>,
        pub material: MaterialStyle,
        pub transform: Transform3D,
        pub text: Option<ScreenTextSpec>,
        pub spring: Option<SpringBinding>,
        pub field: Option<VectorFieldSpec>,
        pub smin_k: Option<f64>,
        pub morph_target_center: Option<Vec3>,
        pub visible_in_states: Option<Vec<u8>>,
        /// Stable bidirectional identifier linking this node back to a `VUX-DSL` AST declaration.
        pub source_node_id: Option<String>,
        /// Deterministic lexicographic fractional index ordering siblings across multiplayer edits.
        pub fractional_order: String,
    }

    /// Typed snap-block connection port ensuring child-safe valid composition.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum SnapBlockPortKind {
        GeometryFusion,
        ContainerLayout,
        MotionKinematics,
        FieldMotion,
        StateTrigger,
    }

    impl SnapBlockPortKind {
        #[inline]
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::GeometryFusion => "geometry_fusion",
                Self::ContainerLayout => "container_layout",
                Self::MotionKinematics => "motion_kinematics",
                Self::FieldMotion => "field_motion",
                Self::StateTrigger => "state_trigger",
            }
        }

        #[inline]
        pub fn from_name(s: &str) -> Option<Self> {
            match s {
                "geometry_fusion" => Some(Self::GeometryFusion),
                "container_layout" => Some(Self::ContainerLayout),
                "motion_kinematics" => Some(Self::MotionKinematics),
                "field_motion" => Some(Self::FieldMotion),
                "state_trigger" => Some(Self::StateTrigger),
                _ => None,
            }
        }
    }

    /// Child-safe composable visual block operations compiling into exact SoR equations.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum SnapBlockOp {
        MeltGlue(f64),
        StackRow(f64),
        StackColumn(f64),
        BounceSpring(SpringPreset),
        SwirlField(f64),
        StateFlip(u8),
    }

    impl SnapBlockOp {
        #[inline]
        pub const fn required_port(self) -> SnapBlockPortKind {
            match self {
                Self::MeltGlue(_) => SnapBlockPortKind::GeometryFusion,
                Self::StackRow(_) | Self::StackColumn(_) => SnapBlockPortKind::ContainerLayout,
                Self::BounceSpring(_) => SnapBlockPortKind::MotionKinematics,
                Self::SwirlField(_) => SnapBlockPortKind::FieldMotion,
                Self::StateFlip(_) => SnapBlockPortKind::StateTrigger,
            }
        }
    }

    /// Typed binding attaching a `SnapBlockOp` to a target `ScreenNode`.
    #[derive(Debug, Clone, PartialEq)]
    pub struct SnapBlockBinding {
        pub id: u32,
        pub target_node_id: u32,
        pub port: SnapBlockPortKind,
        pub op: SnapBlockOp,
    }

    /// Typed ViewModel variable stored inside the screen state machine.
    #[derive(Debug, Clone, PartialEq)]
    pub enum ViewModelValue {
        Number(f64),
        Bool(bool),
        StateIndex(u8),
        Text(String),
    }

    #[derive(Debug, Clone, PartialEq)]
    pub struct ViewModelVar {
        pub name: String,
        pub value: ViewModelValue,
    }

    /// Per-state non-destructive property override for a node.
    #[derive(Debug, Clone, PartialEq)]
    pub struct NodeStateOverride {
        pub node_id: u32,
        pub visible: Option<bool>,
        pub offset: Option<Vec3>,
        pub fill_color: Option<OklchColor>,
        pub text_color: Option<OklchColor>,
        pub scale: Option<f64>,
    }

    #[derive(Debug, Clone, PartialEq)]
    pub struct ScreenStateDef {
        pub id: u8,
        pub name: String,
        pub overrides: Vec<NodeStateOverride>,
    }

    #[derive(Debug, Clone, PartialEq)]
    pub struct StateTransition {
        pub from_state: u8,
        pub trigger: String,
        pub to_state: u8,
    }

    #[derive(Debug, Clone, PartialEq, Default)]
    pub struct StateMachineSpec {
        pub initial_state: u8,
        pub states: Vec<ScreenStateDef>,
        pub transitions: Vec<StateTransition>,
        pub vars: Vec<ViewModelVar>,
    }

    impl StateMachineSpec {
        pub fn resolve_transition(&self, from_state: u8, trigger: &str) -> Option<u8> {
            self.transitions
                .iter()
                .find(|tr| tr.from_state == from_state && tr.trigger == trigger)
                .map(|tr| tr.to_state)
        }
    }

    /// Channel addressed by a temporal `KeyframeTrack`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum KeyframeChannel {
        TranslateX,
        TranslateY,
        TranslateZ,
        ScaleUniform,
        Opacity,
        HueRad,
        MorphAlpha,
        FontWeight,
    }

    impl KeyframeChannel {
        #[inline]
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::TranslateX => "translate_x",
                Self::TranslateY => "translate_y",
                Self::TranslateZ => "translate_z",
                Self::ScaleUniform => "scale_uniform",
                Self::Opacity => "opacity",
                Self::HueRad => "hue_rad",
                Self::MorphAlpha => "morph_alpha",
                Self::FontWeight => "font_weight",
            }
        }

        #[inline]
        pub fn from_name(s: &str) -> Option<Self> {
            match s {
                "translate_x" => Some(Self::TranslateX),
                "translate_y" => Some(Self::TranslateY),
                "translate_z" => Some(Self::TranslateZ),
                "scale_uniform" => Some(Self::ScaleUniform),
                "opacity" => Some(Self::Opacity),
                "hue_rad" => Some(Self::HueRad),
                "morph_alpha" => Some(Self::MorphAlpha),
                "font_weight" => Some(Self::FontWeight),
                _ => None,
            }
        }
    }

    /// Analytical easing curve for keyframe segment interpolation.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum KeyframeEasing {
        Linear,
        Step,
        CubicBezier2D {
            c1x: f64,
            c1y: f64,
            c2x: f64,
            c2y: f64,
        },
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct KeyframeSample {
        pub time_s: f64,
        pub value: f64,
        pub easing: KeyframeEasing,
    }

    #[derive(Debug, Clone, PartialEq)]
    pub struct KeyframeTrack {
        pub node_id: u32,
        pub channel: KeyframeChannel,
        pub samples: Vec<KeyframeSample>,
    }

    impl KeyframeTrack {
        pub fn evaluate(&self, time_s: f64) -> Result<Option<f64>, VuxError> {
            require_finite(time_s)?;
            if self.samples.is_empty() {
                return Ok(None);
            }
            for s in &self.samples {
                require_finite(s.time_s)?;
                require_finite(s.value)?;
            }
            let first = self.samples[0];
            if time_s <= first.time_s || self.samples.len() == 1 {
                return Ok(Some(first.value));
            }
            let last = self.samples[self.samples.len() - 1];
            if time_s >= last.time_s {
                return Ok(Some(last.value));
            }
            for pair in self.samples.windows(2) {
                let a = pair[0];
                let b = pair[1];
                if time_s >= a.time_s && time_s <= b.time_s {
                    let dt = b.time_s - a.time_s;
                    if dt <= 1.0e-12 {
                        return Ok(Some(b.value));
                    }
                    let u = ((time_s - a.time_s) / dt).clamp(0.0, 1.0);
                    let eased = match a.easing {
                        KeyframeEasing::Linear => u,
                        KeyframeEasing::Step => {
                            if u >= 1.0 {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        KeyframeEasing::CubicBezier2D { c1x, c1y, c2x, c2y } => {
                            let bez = CubicBezier3::new(
                                Vec3::ZERO,
                                Vec3::new(c1x.clamp(0.0, 1.0), c1y, 0.0),
                                Vec3::new(c2x.clamp(0.0, 1.0), c2y, 0.0),
                                Vec3::new(1.0, 1.0, 0.0),
                            );
                            let mut lo = 0.0;
                            let mut hi = 1.0;
                            for _ in 0..20 {
                                let mid = 0.5 * (lo + hi);
                                let p = bez.evaluate(mid)?;
                                if p.x < u {
                                    lo = mid;
                                } else {
                                    hi = mid;
                                }
                            }
                            bez.evaluate(0.5 * (lo + hi))?.y
                        }
                    };
                    return Ok(Some(a.value + (b.value - a.value) * eased));
                }
            }
            Ok(Some(last.value))
        }
    }

    /// Canonical immutable Equation-Graph Screen System of Record (`VuxScreenGraph`).
    #[derive(Debug, Clone, PartialEq)]
    pub struct VuxScreenGraph {
        pub schema_version: u32,
        pub id: String,
        pub title: String,
        pub mode_hint: BuilderMode,
        pub camera: Camera3D,
        pub background: OklchColor,
        pub design_viewport: Viewport,
        pub nodes: Vec<ScreenNode>,
        pub gradient_stops: Vec<GradientStop>,
        pub contour_segs: Vec<ContourSeg2D>,
        pub snap_blocks: Vec<SnapBlockBinding>,
        pub state_machine: StateMachineSpec,
        pub keyframes: Vec<KeyframeTrack>,
        /// Conformance tier (`Certified` 100% full vector vs opt-in `Compat` host adapters).
        pub conformance_tier: ConformanceTier,
        /// Optional verified Z-buffer-free BSP occlusion classification (`VUX-STRESS-06`).
        pub bsp_occlusion_bound: Option<BspOcclusionBound>,
    }

    impl VuxScreenGraph {
        /// Validates all analytical invariants, finiteness, camera, viewport, and node topology.
        pub fn validate(&self) -> Result<(), VuxError> {
            if self.schema_version != SCREEN_SOR_SCHEMA_VERSION || self.id.is_empty() {
                return Err(VuxError::InvalidFormat);
            }
            self.camera.eye.require_finite()?;
            self.camera.target.require_finite()?;
            self.camera.up.require_finite()?;
            require_finite(self.camera.fov_y_rad)?;
            require_finite(self.camera.z_near)?;
            require_finite(self.camera.z_far)?;
            require_finite(self.camera.zoom)?;
            if self.camera.fov_y_rad <= 0.0
                || self.camera.fov_y_rad >= PI
                || self.camera.z_near <= 0.0
                || self.camera.z_far <= self.camera.z_near
                || self.camera.zoom <= 0.0
            {
                return Err(VuxError::InvalidDimension);
            }
            self.background.require_finite()?;
            require_finite(self.design_viewport.dpi_scale)?;
            if !self.design_viewport.is_admissible() || self.design_viewport.dpi_scale <= 0.0 {
                return Err(VuxError::InvalidDimension);
            }

            let mut id_to_idx: alloc::collections::BTreeMap<u32, usize> =
                alloc::collections::BTreeMap::new();
            for (i, node) in self.nodes.iter().enumerate() {
                if id_to_idx.insert(node.id, i).is_some() {
                    return Err(VuxError::InvalidFormat);
                }
                validate_source_node_id(node.source_node_id.as_deref())?;
                validate_fractional_order(&node.fractional_order)?;
                node.layout.require_finite()?;
                if let Some(ref g) = node.geom {
                    req_geom(g)?;
                    if let PrimitiveGeom::ClosedContour2D {
                        seg_offset,
                        seg_len,
                        ..
                    } = *g
                    {
                        let _ = checked_subslice(
                            &self.contour_segs,
                            seg_offset as usize,
                            seg_len as usize,
                        )?;
                    }
                }
                req_material(&node.material)?;
                for paint in [node.material.fill, node.material.stroke] {
                    match paint {
                        PaintStyle::Solid(_) => {}
                        PaintStyle::LinearGradient {
                            stops_offset,
                            stops_len,
                            ..
                        }
                        | PaintStyle::RadialGradient {
                            stops_offset,
                            stops_len,
                            ..
                        } => {
                            let _ = checked_subslice(
                                &self.gradient_stops,
                                stops_offset as usize,
                                stops_len as usize,
                            )?;
                        }
                        PaintStyle::Pattern {
                            prim_offset,
                            prim_len,
                            ..
                        } => {
                            let _ = checked_subslice::<RenderPrimitive>(
                                &[],
                                prim_offset as usize,
                                prim_len as usize,
                            )?;
                        }
                    }
                }
                node.transform.require_finite()?;
                if let Some(ref txt) = node.text {
                    txt.require_finite()?;
                }
                if let Some(ref sp) = node.spring {
                    sp.validate()?;
                }
                if let Some(ref fld) = node.field {
                    fld.validate()?;
                }
                if let Some(k) = node.smin_k {
                    require_finite(k)?;
                    if k <= 0.0 {
                        return Err(VuxError::InvalidDimension);
                    }
                }
                if let Some(mt) = node.morph_target_center {
                    mt.require_finite()?;
                }
            }

            // O(N log N) iterative 3-color parent-link validation and cycle detection
            // (0 = unvisited, 1 = on active path, 2 = verified acyclic).
            let mut color = vec![0u8; self.nodes.len()];
            let mut path: Vec<usize> = Vec::new();
            for start in 0..self.nodes.len() {
                if color[start] != 0 {
                    continue;
                }
                path.clear();
                let mut cur = start;
                loop {
                    color[cur] = 1;
                    path.push(cur);
                    if let Some(pid) = self.nodes[cur].parent {
                        let p_idx = *id_to_idx.get(&pid).ok_or(VuxError::CorruptStream)?;
                        match color[p_idx] {
                            1 => return Err(VuxError::CyclicReference),
                            2 => break,
                            _ => cur = p_idx,
                        }
                    } else {
                        break;
                    }
                }
                for &idx in &path {
                    color[idx] = 2;
                }
            }

            for stop in &self.gradient_stops {
                require_finite(stop.offset)?;
                stop.color.require_finite()?;
            }
            for seg in &self.contour_segs {
                match *seg {
                    ContourSeg2D::Line { p0, p1 } => {
                        req_vec2(p0)?;
                        req_vec2(p1)?;
                    }
                    ContourSeg2D::Quad { p0, p1, p2 } => {
                        req_vec2(p0)?;
                        req_vec2(p1)?;
                        req_vec2(p2)?;
                    }
                    ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                        req_vec2(p0)?;
                        req_vec2(p1)?;
                        req_vec2(p2)?;
                        req_vec2(p3)?;
                    }
                }
            }
            for var in &self.state_machine.vars {
                if let ViewModelValue::Number(n) = var.value {
                    require_finite(n)?;
                }
            }
            let mut seen_state_ids: Vec<u8> = Vec::with_capacity(self.state_machine.states.len());
            for st in &self.state_machine.states {
                if seen_state_ids.contains(&st.id) {
                    return Err(VuxError::InvalidFormat);
                }
                seen_state_ids.push(st.id);
                for ov in &st.overrides {
                    if !id_to_idx.contains_key(&ov.node_id) {
                        return Err(VuxError::CorruptStream);
                    }
                    if let Some(off) = ov.offset {
                        off.require_finite()?;
                    }
                    if let Some(c) = ov.fill_color {
                        c.require_finite()?;
                    }
                    if let Some(c) = ov.text_color {
                        c.require_finite()?;
                    }
                    if let Some(sc) = ov.scale {
                        require_finite(sc)?;
                    }
                }
            }
            if !self.state_machine.states.is_empty()
                && !seen_state_ids.contains(&self.state_machine.initial_state)
            {
                return Err(VuxError::InvalidFormat);
            }
            for tr in &self.state_machine.transitions {
                if !seen_state_ids.contains(&tr.from_state)
                    || !seen_state_ids.contains(&tr.to_state)
                {
                    return Err(VuxError::InvalidFormat);
                }
            }
            for track in &self.keyframes {
                for s in &track.samples {
                    require_finite(s.time_s)?;
                    require_finite(s.value)?;
                    if let KeyframeEasing::CubicBezier2D { c1x, c1y, c2x, c2y } = s.easing {
                        require_finite(c1x)?;
                        require_finite(c1y)?;
                        require_finite(c2x)?;
                        require_finite(c2y)?;
                    }
                }
            }
            Ok(())
        }

        /// Deterministically validates and compiles all `snap_blocks` into node equations.
        pub fn compile_snap_blocks(&mut self) -> Result<(), VuxError> {
            self.validate()?;
            let geom_node_count = self.nodes.iter().filter(|n| n.geom.is_some()).count();

            // Sort bindings by id deterministically before compilation.
            let mut bindings = self.snap_blocks.clone();
            bindings.sort_by_key(|b| (b.id, b.target_node_id));

            for b in &bindings {
                if b.op.required_port() != b.port {
                    return Err(VuxError::InvalidFormat);
                }
                let node_idx = self
                    .nodes
                    .iter()
                    .position(|n| n.id == b.target_node_id)
                    .ok_or(VuxError::CorruptStream)?;

                match b.op {
                    SnapBlockOp::MeltGlue(k) => {
                        require_finite(k)?;
                        if k <= 0.0 || k > 64.0 {
                            return Err(VuxError::InvalidDimension);
                        }
                        if self.nodes[node_idx].geom.is_none() || geom_node_count < 2 {
                            return Err(VuxError::InvalidFormat);
                        }
                        self.nodes[node_idx].smin_k = Some(k);
                    }
                    SnapBlockOp::StackRow(gap) => {
                        require_finite(gap)?;
                        if gap < 0.0 {
                            return Err(VuxError::InvalidDimension);
                        }
                        let (ox, oy) = self.nodes[node_idx].layout.origin_xy();
                        let dz = self.nodes[node_idx].layout.depth_z();
                        let align_y = match self.nodes[node_idx].layout {
                            LayoutRule::StackRow { align_y, .. } => align_y,
                            _ => 0.0,
                        };
                        self.nodes[node_idx].layout = LayoutRule::StackRow {
                            x: ox,
                            y: oy,
                            gap,
                            align_y,
                            depth_z: dz,
                        };
                    }
                    SnapBlockOp::StackColumn(gap) => {
                        require_finite(gap)?;
                        if gap < 0.0 {
                            return Err(VuxError::InvalidDimension);
                        }
                        let (ox, oy) = self.nodes[node_idx].layout.origin_xy();
                        let dz = self.nodes[node_idx].layout.depth_z();
                        let align_x = match self.nodes[node_idx].layout {
                            LayoutRule::StackCol { align_x, .. } => align_x,
                            _ => 0.0,
                        };
                        self.nodes[node_idx].layout = LayoutRule::StackCol {
                            x: ox,
                            y: oy,
                            gap,
                            align_x,
                            depth_z: dz,
                        };
                    }
                    SnapBlockOp::BounceSpring(preset) => {
                        let init = self.nodes[node_idx]
                            .spring
                            .map(|s| s.initial)
                            .unwrap_or_else(|| {
                                SpringState::new(
                                    Vec3::new(0.0, 0.35, 0.0),
                                    Vec3::new(0.0, 0.6, 0.0),
                                )
                            });
                        self.nodes[node_idx].spring = Some(SpringBinding::from_preset(preset, init));
                    }
                    SnapBlockOp::SwirlField(circulation) => {
                        require_finite(circulation)?;
                        if self.nodes[node_idx].geom.is_none()
                            && self.nodes[node_idx].text.is_none()
                        {
                            return Err(VuxError::InvalidFormat);
                        }
                        let center = self.nodes[node_idx]
                            .geom
                            .as_ref()
                            .map(geom_center)
                            .unwrap_or(Vec3::ZERO);
                        let field = VectorFieldSpec::LambOseenVortex {
                            center,
                            axis: Vec3::Z,
                            circulation,
                            core_r0: 1.5,
                        };
                        field.validate()?;
                        self.nodes[node_idx].field = Some(field);
                    }
                    SnapBlockOp::StateFlip(target_state) => {
                        if !self
                            .state_machine
                            .states
                            .iter()
                            .any(|s| s.id == target_state)
                        {
                            return Err(VuxError::InvalidFormat);
                        }
                        let trig = format!("snap_flip_{}", b.id);
                        let from = self.state_machine.initial_state;
                        if !self.state_machine.transitions.iter().any(|t| {
                            t.from_state == from && t.trigger == trig && t.to_state == target_state
                        }) {
                            self.state_machine.transitions.push(StateTransition {
                                from_state: from,
                                trigger: trig,
                                to_state: target_state,
                            });
                        }
                    }
                }
            }
            self.validate()
        }

        /// Serializes this graph into canonical deterministic JSON (no external crates).
        pub fn to_canonical_json(&self) -> Result<String, VuxError> {
            self.validate()?;
            let mut out = String::with_capacity(2048);
            write_graph_json(&mut out, self)?;
            Ok(out)
        }

        /// Parses canonical JSON (`schema_version == 2`) into a validated `VuxScreenGraph`.
        pub fn from_canonical_json(src: &str) -> Result<Self, VuxError> {
            if src.len() > MAX_JSON_BYTES {
                return Err(VuxError::ResourceLimitExceeded {
                    limit: MAX_JSON_BYTES,
                    requested: src.len(),
                });
            }
            let mut p = JsonParser::new(src.as_bytes());
            let val = p.parse_value(0)?;
            p.skip_ws();
            if p.pos != p.bytes.len() {
                return Err(VuxError::ParseFailure);
            }
            let graph = decode_graph(&val, false)?;
            graph.validate()?;
            Ok(graph)
        }

        /// Computes deterministic SHA-256 over the canonical JSON representation.
        pub fn sha256(&self) -> Result<[u8; 32], VuxError> {
            let json = self.to_canonical_json()?;
            Ok(sha256(json.as_bytes()))
        }

        /// Assigns deterministic lexicographic `fractional_order` keys per parent group
        /// to any node whose `fractional_order` is currently empty.
        pub fn assign_default_fractional_orders(&mut self) {
            let mut sibling_counts: alloc::collections::BTreeMap<Option<u32>, usize> =
                alloc::collections::BTreeMap::new();
            for node in &mut self.nodes {
                let count = sibling_counts.entry(node.parent).or_insert(0);
                if node.fractional_order.is_empty() {
                    node.fractional_order = fractional_index_for_ordinal(*count);
                }
                *count += 1;
            }
        }
    }

    /// Deterministically migrates a `VuxScreenGraph` JSON payload from `schema_version: 1`
    /// (or idempotently `schema_version: 2`) into a validated canonical `v2` `VuxScreenGraph`.
    ///
    /// Rejects any unsupported schema version (e.g., `0`, `3`, `999`) with `Err(VuxError::InvalidFormat)`
    /// and validates all topological, finiteness, and cycle invariants on the upgraded graph.
    pub fn migrate_sor_v1_to_v2(v1_json: &str) -> Result<VuxScreenGraph, VuxError> {
        if v1_json.len() > MAX_JSON_BYTES {
            return Err(VuxError::ResourceLimitExceeded {
                limit: MAX_JSON_BYTES,
                requested: v1_json.len(),
            });
        }
        let mut p = JsonParser::new(v1_json.as_bytes());
        let val = p.parse_value(0)?;
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err(VuxError::ParseFailure);
        }
        let mut graph = decode_graph(&val, true)?;
        if graph.schema_version == SCREEN_SOR_SCHEMA_VERSION_V1 {
            graph.schema_version = SCREEN_SOR_SCHEMA_VERSION;
            graph.assign_default_fractional_orders();
        } else if graph.schema_version != SCREEN_SOR_SCHEMA_VERSION {
            return Err(VuxError::InvalidFormat);
        }
        graph.validate()?;
        Ok(graph)
    }

    // ------------------------------------------------------------------------
    // Canonical JSON Serializer (Pure Rust, Deterministic, -0.0 -> 0)
    // ------------------------------------------------------------------------

    fn push_json_str(out: &mut String, s: &str) {
        out.push('"');
        for ch in s.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => {
                    let _ = write!(out, "\\u{:04x}", c as u32);
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }

    fn push_json_f64(out: &mut String, v: f64) -> Result<(), VuxError> {
        require_finite(v)?;
        let nv = norm_zero(v);
        let _ = write!(out, "{nv}");
        Ok(())
    }

    fn push_json_vec2(out: &mut String, v: Vec2) -> Result<(), VuxError> {
        req_vec2(v)?;
        out.push('[');
        push_json_f64(out, v.x)?;
        out.push(',');
        push_json_f64(out, v.y)?;
        out.push(']');
        Ok(())
    }

    fn push_json_vec3(out: &mut String, v: Vec3) -> Result<(), VuxError> {
        req_vec3(v)?;
        out.push('[');
        push_json_f64(out, v.x)?;
        out.push(',');
        push_json_f64(out, v.y)?;
        out.push(',');
        push_json_f64(out, v.z)?;
        out.push(']');
        Ok(())
    }

    fn push_json_oklch(out: &mut String, c: OklchColor) -> Result<(), VuxError> {
        c.require_finite()?;
        out.push_str("{\"l\":");
        push_json_f64(out, c.l)?;
        out.push_str(",\"c\":");
        push_json_f64(out, c.c)?;
        out.push_str(",\"h\":");
        push_json_f64(out, c.h)?;
        out.push_str(",\"a\":");
        push_json_f64(out, c.a)?;
        out.push('}');
        Ok(())
    }

    fn push_json_transform(out: &mut String, xf: &Transform3D) -> Result<(), VuxError> {
        xf.require_finite()?;
        out.push('[');
        for (r, row) in xf.m.iter().enumerate() {
            for (c, &val) in row.iter().enumerate() {
                if r > 0 || c > 0 {
                    out.push(',');
                }
                push_json_f64(out, val)?;
            }
        }
        out.push(']');
        Ok(())
    }

    fn push_json_paint(out: &mut String, p: PaintStyle) -> Result<(), VuxError> {
        match p {
            PaintStyle::Solid(c) => {
                out.push_str("{\"kind\":\"solid\",\"color\":");
                push_json_oklch(out, c)?;
                out.push('}');
            }
            PaintStyle::LinearGradient {
                p0,
                p1,
                stops_offset,
                stops_len,
            } => {
                out.push_str("{\"kind\":\"linear_gradient\",\"p0\":");
                push_json_vec2(out, p0)?;
                out.push_str(",\"p1\":");
                push_json_vec2(out, p1)?;
                let _ = write!(
                    out,
                    ",\"stops_offset\":{stops_offset},\"stops_len\":{stops_len}}}"
                );
            }
            PaintStyle::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                stops_offset,
                stops_len,
            } => {
                out.push_str("{\"kind\":\"radial_gradient\",\"c0\":");
                push_json_vec2(out, c0)?;
                out.push_str(",\"r0\":");
                push_json_f64(out, r0)?;
                out.push_str(",\"c1\":");
                push_json_vec2(out, c1)?;
                out.push_str(",\"r1\":");
                push_json_f64(out, r1)?;
                let _ = write!(
                    out,
                    ",\"stops_offset\":{stops_offset},\"stops_len\":{stops_len}}}"
                );
            }
            PaintStyle::Pattern {
                tile_w,
                tile_h,
                prim_offset,
                prim_len,
            } => {
                out.push_str("{\"kind\":\"pattern\",\"tile_w\":");
                push_json_f64(out, tile_w)?;
                out.push_str(",\"tile_h\":");
                push_json_f64(out, tile_h)?;
                let _ = write!(
                    out,
                    ",\"prim_offset\":{prim_offset},\"prim_len\":{prim_len}}}"
                );
            }
        }
        Ok(())
    }

    fn push_json_material(out: &mut String, m: &MaterialStyle) -> Result<(), VuxError> {
        out.push_str("{\"fill\":");
        push_json_paint(out, m.fill)?;
        out.push_str(",\"stroke\":");
        push_json_paint(out, m.stroke)?;
        out.push_str(",\"stroke_width\":");
        push_json_f64(out, m.stroke_width)?;
        out.push_str(",\"bevel_radius\":");
        push_json_f64(out, m.bevel_radius)?;
        out.push_str(",\"sdf_feather\":");
        push_json_f64(out, m.sdf_feather)?;
        out.push_str(",\"clip_id\":");
        match m.clip_id {
            Some(v) => {
                let _ = write!(out, "{v}");
            }
            None => out.push_str("null"),
        }
        out.push_str(",\"mask_id\":");
        match m.mask_id {
            Some(v) => {
                let _ = write!(out, "{v}");
            }
            None => out.push_str("null"),
        }
        let _ = write!(
            out,
            ",\"opaque\":{},\"zero_thickness_cull\":{}}}",
            m.opaque, m.zero_thickness_cull
        );
        Ok(())
    }

    fn push_json_geom(out: &mut String, g: &PrimitiveGeom) -> Result<(), VuxError> {
        match *g {
            PrimitiveGeom::Line(l) => {
                out.push_str("{\"kind\":\"line\",\"p0\":");
                push_json_vec3(out, l.p0)?;
                out.push_str(",\"p1\":");
                push_json_vec3(out, l.p1)?;
                out.push('}');
            }
            PrimitiveGeom::QuadBezier(q) => {
                out.push_str("{\"kind\":\"quad_bezier\",\"p0\":");
                push_json_vec3(out, q.p0)?;
                out.push_str(",\"p1\":");
                push_json_vec3(out, q.p1)?;
                out.push_str(",\"p2\":");
                push_json_vec3(out, q.p2)?;
                out.push('}');
            }
            PrimitiveGeom::CubicBezier(c) => {
                out.push_str("{\"kind\":\"cubic_bezier\",\"p0\":");
                push_json_vec3(out, c.p0)?;
                out.push_str(",\"p1\":");
                push_json_vec3(out, c.p1)?;
                out.push_str(",\"p2\":");
                push_json_vec3(out, c.p2)?;
                out.push_str(",\"p3\":");
                push_json_vec3(out, c.p3)?;
                out.push('}');
            }
            PrimitiveGeom::RationalArc(a) => {
                out.push_str("{\"kind\":\"rational_arc\",\"p0\":");
                push_json_vec3(out, a.p0)?;
                out.push_str(",\"p1\":");
                push_json_vec3(out, a.p1)?;
                out.push_str(",\"p2\":");
                push_json_vec3(out, a.p2)?;
                out.push_str(",\"w0\":");
                push_json_f64(out, a.w0)?;
                out.push_str(",\"w1\":");
                push_json_f64(out, a.w1)?;
                out.push_str(",\"w2\":");
                push_json_f64(out, a.w2)?;
                out.push('}');
            }
            PrimitiveGeom::Superellipse(s) => {
                out.push_str("{\"kind\":\"superellipse\",\"center\":");
                push_json_vec3(out, s.center)?;
                out.push_str(",\"e1\":");
                push_json_vec3(out, s.e1)?;
                out.push_str(",\"e2\":");
                push_json_vec3(out, s.e2)?;
                out.push_str(",\"a\":");
                push_json_f64(out, s.a)?;
                out.push_str(",\"b\":");
                push_json_f64(out, s.b)?;
                out.push_str(",\"eps\":");
                push_json_f64(out, s.eps)?;
                out.push('}');
            }
            PrimitiveGeom::Sphere { center, radius } => {
                out.push_str("{\"kind\":\"sphere\",\"center\":");
                push_json_vec3(out, center)?;
                out.push_str(",\"radius\":");
                push_json_f64(out, radius)?;
                out.push('}');
            }
            PrimitiveGeom::RoundedBox {
                center,
                half_extents,
                radius,
            } => {
                out.push_str("{\"kind\":\"rounded_box\",\"center\":");
                push_json_vec3(out, center)?;
                out.push_str(",\"half_extents\":");
                push_json_vec3(out, half_extents)?;
                out.push_str(",\"radius\":");
                push_json_f64(out, radius)?;
                out.push('}');
            }
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            } => {
                out.push_str("{\"kind\":\"extruded_rounded_rect\",\"center\":");
                push_json_vec3(out, center)?;
                out.push_str(",\"hx\":");
                push_json_f64(out, half_extents_xy[0])?;
                out.push_str(",\"hy\":");
                push_json_f64(out, half_extents_xy[1])?;
                out.push_str(",\"corner_radius\":");
                push_json_f64(out, corner_radius)?;
                out.push_str(",\"half_depth_z\":");
                push_json_f64(out, half_depth_z)?;
                out.push_str(",\"bevel_radius\":");
                push_json_f64(out, bevel_radius)?;
                out.push('}');
            }
            PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                z_center,
                half_depth_z,
                fill_rule_evenodd,
            } => {
                let _ = write!(
                    out,
                    "{{\"kind\":\"closed_contour_2d\",\"seg_offset\":{seg_offset},\"seg_len\":{seg_len},\"z_center\":"
                );
                push_json_f64(out, z_center)?;
                out.push_str(",\"half_depth_z\":");
                push_json_f64(out, half_depth_z)?;
                let _ = write!(out, ",\"fill_rule_evenodd\":{fill_rule_evenodd}}}");
            }
            PrimitiveGeom::Capsule { a, b, radius } => {
                out.push_str("{\"kind\":\"capsule\",\"a\":");
                push_json_vec3(out, a)?;
                out.push_str(",\"b\":");
                push_json_vec3(out, b)?;
                out.push_str(",\"radius\":");
                push_json_f64(out, radius)?;
                out.push('}');
            }
            PrimitiveGeom::Torus {
                center,
                normal,
                major_r,
                minor_r,
            } => {
                out.push_str("{\"kind\":\"torus\",\"center\":");
                push_json_vec3(out, center)?;
                out.push_str(",\"normal\":");
                push_json_vec3(out, normal)?;
                out.push_str(",\"major_r\":");
                push_json_f64(out, major_r)?;
                out.push_str(",\"minor_r\":");
                push_json_f64(out, minor_r)?;
                out.push('}');
            }
            PrimitiveGeom::Superquadric {
                center,
                semi_axes,
                eps1,
                eps2,
                leaf_id,
            } => {
                out.push_str("{\"kind\":\"superquadric\",\"center\":");
                push_json_vec3(out, center)?;
                out.push_str(",\"semi_axes\":");
                push_json_vec3(out, semi_axes)?;
                out.push_str(",\"eps1\":");
                push_json_f64(out, eps1)?;
                out.push_str(",\"eps2\":");
                push_json_f64(out, eps2)?;
                let _ = write!(out, ",\"leaf_id\":{leaf_id}}}");
            }
            PrimitiveGeom::QuadPanel {
                corners,
                corner_radius,
                thickness,
            } => {
                out.push_str("{\"kind\":\"quad_panel\",\"corners\":[");
                for (i, c) in corners.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    push_json_vec3(out, *c)?;
                }
                out.push_str("],\"corner_radius\":");
                push_json_f64(out, corner_radius)?;
                out.push_str(",\"thickness\":");
                push_json_f64(out, thickness)?;
                out.push('}');
            }
            PrimitiveGeom::ColorSlice2D {
                center,
                half_extents,
                hue_rad,
            } => {
                out.push_str("{\"kind\":\"color_slice_2d\",\"center\":");
                push_json_vec3(out, center)?;
                out.push_str(",\"half_extents\":");
                push_json_vec2(out, half_extents)?;
                out.push_str(",\"hue_rad\":");
                push_json_f64(out, hue_rad)?;
                out.push('}');
            }
        }
        Ok(())
    }

    fn push_json_layout(out: &mut String, l: LayoutRule) -> Result<(), VuxError> {
        match l {
            LayoutRule::Fixed {
                x,
                y,
                w,
                h,
                depth_z,
            } => {
                out.push_str("{\"kind\":\"fixed\",\"x\":");
                push_json_f64(out, x)?;
                out.push_str(",\"y\":");
                push_json_f64(out, y)?;
                out.push_str(",\"w\":");
                push_json_f64(out, w)?;
                out.push_str(",\"h\":");
                push_json_f64(out, h)?;
                out.push_str(",\"depth_z\":");
                push_json_f64(out, depth_z)?;
                out.push('}');
            }
            LayoutRule::Hug {
                pad_x,
                pad_y,
                depth_z,
            } => {
                out.push_str("{\"kind\":\"hug\",\"pad_x\":");
                push_json_f64(out, pad_x)?;
                out.push_str(",\"pad_y\":");
                push_json_f64(out, pad_y)?;
                out.push_str(",\"depth_z\":");
                push_json_f64(out, depth_z)?;
                out.push('}');
            }
            LayoutRule::Fill { margin, depth_z } => {
                out.push_str("{\"kind\":\"fill\",\"margin\":");
                push_json_f64(out, margin)?;
                out.push_str(",\"depth_z\":");
                push_json_f64(out, depth_z)?;
                out.push('}');
            }
            LayoutRule::StackRow {
                x,
                y,
                gap,
                align_y,
                depth_z,
            } => {
                out.push_str("{\"kind\":\"stack_row\",\"x\":");
                push_json_f64(out, x)?;
                out.push_str(",\"y\":");
                push_json_f64(out, y)?;
                out.push_str(",\"gap\":");
                push_json_f64(out, gap)?;
                out.push_str(",\"align_y\":");
                push_json_f64(out, align_y)?;
                out.push_str(",\"depth_z\":");
                push_json_f64(out, depth_z)?;
                out.push('}');
            }
            LayoutRule::StackCol {
                x,
                y,
                gap,
                align_x,
                depth_z,
            } => {
                out.push_str("{\"kind\":\"stack_col\",\"x\":");
                push_json_f64(out, x)?;
                out.push_str(",\"y\":");
                push_json_f64(out, y)?;
                out.push_str(",\"gap\":");
                push_json_f64(out, gap)?;
                out.push_str(",\"align_x\":");
                push_json_f64(out, align_x)?;
                out.push_str(",\"depth_z\":");
                push_json_f64(out, depth_z)?;
                out.push('}');
            }
            LayoutRule::Anchor {
                anchor_x,
                anchor_y,
                offset_x,
                offset_y,
                depth_z,
            } => {
                out.push_str("{\"kind\":\"anchor\",\"anchor_x\":");
                push_json_f64(out, anchor_x)?;
                out.push_str(",\"anchor_y\":");
                push_json_f64(out, anchor_y)?;
                out.push_str(",\"offset_x\":");
                push_json_f64(out, offset_x)?;
                out.push_str(",\"offset_y\":");
                push_json_f64(out, offset_y)?;
                out.push_str(",\"depth_z\":");
                push_json_f64(out, depth_z)?;
                out.push('}');
            }
        }
        Ok(())
    }

    fn font_mode_str(m: FontMode) -> &'static str {
        match m {
            FontMode::Mode1MinkowskiStroke => "mode1",
            FontMode::Mode2MultiMasterClosed => "mode2",
        }
    }

    fn text_dir_str(d: TextDirection) -> &'static str {
        match d {
            TextDirection::Ltr => "ltr",
            TextDirection::Rtl => "rtl",
            TextDirection::Auto => "auto",
        }
    }

    fn write_graph_json(out: &mut String, g: &VuxScreenGraph) -> Result<(), VuxError> {
        let _ = write!(out, "{{\"schema_version\":{},\"id\":", g.schema_version);
        push_json_str(out, &g.id);
        out.push_str(",\"title\":");
        push_json_str(out, &g.title);
        out.push_str(",\"mode_hint\":");
        push_json_str(out, g.mode_hint.as_str());
        out.push_str(",\"conformance_tier\":");
        push_json_str(out, g.conformance_tier.as_str());
        out.push_str(",\"bsp_occlusion_bound\":");
        match &g.bsp_occlusion_bound {
            None => out.push_str("null"),
            Some(BspOcclusionBound::ExactPlanarZeroInversion) => {
                out.push_str("{\"kind\":\"exact_planar_zero_inversion\"}");
            }
            Some(BspOcclusionBound::BoundedConvexProxy {
                non_planar_count,
                thick_slab_count,
                overlapping_pairs,
            }) => {
                let _ = write!(
                    out,
                    "{{\"kind\":\"bounded_convex_proxy\",\"non_planar_count\":{},\"thick_slab_count\":{},\"overlapping_pairs\":{}}}",
                    non_planar_count, thick_slab_count, overlapping_pairs
                );
            }
            Some(BspOcclusionBound::RequiresVolumetricSubdivision { offending_prims }) => {
                out.push_str("{\"kind\":\"requires_volumetric_subdivision\",\"offending_prims\":[");
                for (i, pid) in offending_prims.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let _ = write!(out, "{pid}");
                }
                out.push_str("]}");
            }
        }

        // Camera3D
        out.push_str(",\"camera\":{\"eye\":");
        push_json_vec3(out, g.camera.eye)?;
        out.push_str(",\"target\":");
        push_json_vec3(out, g.camera.target)?;
        out.push_str(",\"up\":");
        push_json_vec3(out, g.camera.up)?;
        out.push_str(",\"fov_y_rad\":");
        push_json_f64(out, g.camera.fov_y_rad)?;
        out.push_str(",\"z_near\":");
        push_json_f64(out, g.camera.z_near)?;
        out.push_str(",\"z_far\":");
        push_json_f64(out, g.camera.z_far)?;
        out.push_str(",\"zoom\":");
        push_json_f64(out, g.camera.zoom)?;
        let _ = write!(out, ",\"orthographic\":{}}}", g.camera.orthographic);

        // Background + Design Viewport
        out.push_str(",\"background\":");
        push_json_oklch(out, g.background)?;
        let _ = write!(
            out,
            ",\"design_viewport\":{{\"width\":{},\"height\":{},\"dpi_scale\":",
            g.design_viewport.width, g.design_viewport.height
        );
        push_json_f64(out, g.design_viewport.dpi_scale)?;
        let _ = write!(out, ",\"bit_depth\":{}}}", g.design_viewport.bit_depth);

        // Nodes
        out.push_str(",\"nodes\":[");
        for (i, n) in g.nodes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "{{\"id\":{},\"name\":", n.id);
            push_json_str(out, &n.name);
            out.push_str(",\"role\":");
            push_json_str(out, &n.role);
            out.push_str(",\"aria_label\":");
            push_json_str(out, &n.aria_label);
            let _ = write!(out, ",\"focusable\":{},\"tab_index\":", n.focusable);
            match n.tab_index {
                Some(ti) => {
                    let _ = write!(out, "{ti}");
                }
                None => out.push_str("null"),
            }
            out.push_str(",\"parent\":");
            match n.parent {
                Some(pid) => {
                    let _ = write!(out, "{pid}");
                }
                None => out.push_str("null"),
            }
            out.push_str(",\"layout\":");
            push_json_layout(out, n.layout)?;
            out.push_str(",\"geom\":");
            match &n.geom {
                Some(gm) => push_json_geom(out, gm)?,
                None => out.push_str("null"),
            }
            out.push_str(",\"material\":");
            push_json_material(out, &n.material)?;
            out.push_str(",\"transform\":");
            push_json_transform(out, &n.transform)?;
            out.push_str(",\"text\":");
            match &n.text {
                Some(txt) => {
                    out.push_str("{\"content\":");
                    push_json_str(out, &txt.content);
                    out.push_str(",\"size_em\":");
                    push_json_f64(out, txt.style.size_em)?;
                    let _ = write!(out, ",\"weight\":{},\"slant_rad\":", txt.style.weight);
                    push_json_f64(out, txt.style.slant_rad)?;
                    out.push_str(",\"extrude_depth\":");
                    push_json_f64(out, txt.style.extrude_depth)?;
                    out.push_str(",\"tracking\":");
                    push_json_f64(out, txt.style.tracking)?;
                    out.push_str(",\"mode\":");
                    push_json_str(out, font_mode_str(txt.style.mode));
                    out.push_str(",\"direction\":");
                    push_json_str(out, text_dir_str(txt.style.direction));
                    out.push_str(",\"color\":");
                    push_json_oklch(out, txt.color)?;
                    out.push_str(",\"offset\":");
                    push_json_vec3(out, txt.offset)?;
                    out.push('}');
                }
                None => out.push_str("null"),
            }
            out.push_str(",\"spring\":");
            match &n.spring {
                Some(sp) => {
                    out.push_str("{\"preset\":");
                    push_json_str(out, sp.preset.as_str());
                    out.push_str(",\"omega0\":");
                    push_json_f64(out, sp.params.omega0)?;
                    out.push_str(",\"zeta\":");
                    push_json_f64(out, sp.params.zeta)?;
                    out.push_str(",\"eps_pos\":");
                    push_json_f64(out, sp.params.eps_pos)?;
                    out.push_str(",\"eps_vel\":");
                    push_json_f64(out, sp.params.eps_vel)?;
                    out.push_str(",\"pos\":");
                    push_json_vec3(out, sp.initial.pos)?;
                    out.push_str(",\"vel\":");
                    push_json_vec3(out, sp.initial.vel)?;
                    out.push('}');
                }
                None => out.push_str("null"),
            }
            out.push_str(",\"field\":");
            match &n.field {
                Some(fld) => match *fld {
                    VectorFieldSpec::PlummerGravity {
                        center,
                        strength,
                        softening_r0,
                    } => {
                        out.push_str("{\"kind\":\"plummer\",\"center\":");
                        push_json_vec3(out, center)?;
                        out.push_str(",\"strength\":");
                        push_json_f64(out, strength)?;
                        out.push_str(",\"softening_r0\":");
                        push_json_f64(out, softening_r0)?;
                        out.push('}');
                    }
                    VectorFieldSpec::LambOseenVortex {
                        center,
                        axis,
                        circulation,
                        core_r0,
                    } => {
                        out.push_str("{\"kind\":\"lamb_oseen\",\"center\":");
                        push_json_vec3(out, center)?;
                        out.push_str(",\"axis\":");
                        push_json_vec3(out, axis)?;
                        out.push_str(",\"circulation\":");
                        push_json_f64(out, circulation)?;
                        out.push_str(",\"core_r0\":");
                        push_json_f64(out, core_r0)?;
                        out.push('}');
                    }
                    VectorFieldSpec::WendlandCursor {
                        center,
                        radius,
                        strength,
                    } => {
                        out.push_str("{\"kind\":\"wendland\",\"center\":");
                        push_json_vec3(out, center)?;
                        out.push_str(",\"radius\":");
                        push_json_f64(out, radius)?;
                        out.push_str(",\"strength\":");
                        push_json_f64(out, strength)?;
                        out.push('}');
                    }
                },
                None => out.push_str("null"),
            }
            out.push_str(",\"smin_k\":");
            match n.smin_k {
                Some(k) => push_json_f64(out, k)?,
                None => out.push_str("null"),
            }
            out.push_str(",\"morph_target_center\":");
            match n.morph_target_center {
                Some(c) => push_json_vec3(out, c)?,
                None => out.push_str("null"),
            }
            out.push_str(",\"visible_in_states\":");
            match &n.visible_in_states {
                Some(vs) => {
                    out.push('[');
                    for (vi, v) in vs.iter().enumerate() {
                        if vi > 0 {
                            out.push(',');
                        }
                        let _ = write!(out, "{v}");
                    }
                    out.push(']');
                }
                None => out.push_str("null"),
            }
            out.push_str(",\"source_node_id\":");
            match &n.source_node_id {
                Some(sid) => push_json_str(out, sid),
                None => out.push_str("null"),
            }
            out.push_str(",\"fractional_order\":");
            push_json_str(out, &n.fractional_order);
            out.push('}');
        }
        out.push(']');

        // Gradient stops
        out.push_str(",\"gradient_stops\":[");
        for (i, st) in g.gradient_stops.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"offset\":");
            push_json_f64(out, st.offset)?;
            out.push_str(",\"color\":");
            push_json_oklch(out, st.color)?;
            out.push('}');
        }
        out.push(']');

        // Contour segs
        out.push_str(",\"contour_segs\":[");
        for (i, seg) in g.contour_segs.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            match *seg {
                ContourSeg2D::Line { p0, p1 } => {
                    out.push_str("{\"kind\":\"line\",\"p0\":");
                    push_json_vec2(out, p0)?;
                    out.push_str(",\"p1\":");
                    push_json_vec2(out, p1)?;
                    out.push('}');
                }
                ContourSeg2D::Quad { p0, p1, p2 } => {
                    out.push_str("{\"kind\":\"quad\",\"p0\":");
                    push_json_vec2(out, p0)?;
                    out.push_str(",\"p1\":");
                    push_json_vec2(out, p1)?;
                    out.push_str(",\"p2\":");
                    push_json_vec2(out, p2)?;
                    out.push('}');
                }
                ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                    out.push_str("{\"kind\":\"cubic\",\"p0\":");
                    push_json_vec2(out, p0)?;
                    out.push_str(",\"p1\":");
                    push_json_vec2(out, p1)?;
                    out.push_str(",\"p2\":");
                    push_json_vec2(out, p2)?;
                    out.push_str(",\"p3\":");
                    push_json_vec2(out, p3)?;
                    out.push('}');
                }
            }
        }
        out.push(']');

        // Snap blocks
        out.push_str(",\"snap_blocks\":[");
        for (i, b) in g.snap_blocks.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"id\":{},\"target_node_id\":{},\"port\":",
                b.id, b.target_node_id
            );
            push_json_str(out, b.port.as_str());
            out.push_str(",\"op\":");
            match b.op {
                SnapBlockOp::MeltGlue(k) => {
                    out.push_str("{\"kind\":\"melt_glue\",\"v\":");
                    push_json_f64(out, k)?;
                    out.push('}');
                }
                SnapBlockOp::StackRow(gap) => {
                    out.push_str("{\"kind\":\"stack_row\",\"v\":");
                    push_json_f64(out, gap)?;
                    out.push('}');
                }
                SnapBlockOp::StackColumn(gap) => {
                    out.push_str("{\"kind\":\"stack_column\",\"v\":");
                    push_json_f64(out, gap)?;
                    out.push('}');
                }
                SnapBlockOp::BounceSpring(pr) => {
                    out.push_str("{\"kind\":\"bounce_spring\",\"preset\":");
                    push_json_str(out, pr.as_str());
                    out.push('}');
                }
                SnapBlockOp::SwirlField(c) => {
                    out.push_str("{\"kind\":\"swirl_field\",\"v\":");
                    push_json_f64(out, c)?;
                    out.push('}');
                }
                SnapBlockOp::StateFlip(st) => {
                    let _ = write!(out, "{{\"kind\":\"state_flip\",\"state\":{st}}}");
                }
            }
            out.push('}');
        }
        out.push(']');

        // State machine
        let _ = write!(
            out,
            ",\"state_machine\":{{\"initial_state\":{},\"states\":[",
            g.state_machine.initial_state
        );
        for (i, st) in g.state_machine.states.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "{{\"id\":{},\"name\":", st.id);
            push_json_str(out, &st.name);
            out.push_str(",\"overrides\":[");
            for (oi, ov) in st.overrides.iter().enumerate() {
                if oi > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{{\"node_id\":{},\"visible\":", ov.node_id);
                match ov.visible {
                    Some(b) => {
                        let _ = write!(out, "{b}");
                    }
                    None => out.push_str("null"),
                }
                out.push_str(",\"offset\":");
                match ov.offset {
                    Some(v) => push_json_vec3(out, v)?,
                    None => out.push_str("null"),
                }
                out.push_str(",\"fill_color\":");
                match ov.fill_color {
                    Some(c) => push_json_oklch(out, c)?,
                    None => out.push_str("null"),
                }
                out.push_str(",\"text_color\":");
                match ov.text_color {
                    Some(c) => push_json_oklch(out, c)?,
                    None => out.push_str("null"),
                }
                out.push_str(",\"scale\":");
                match ov.scale {
                    Some(sc) => push_json_f64(out, sc)?,
                    None => out.push_str("null"),
                }
                out.push('}');
            }
            out.push_str("]}");
        }
        out.push_str("],\"transitions\":[");
        for (i, tr) in g.state_machine.transitions.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "{{\"from_state\":{},\"trigger\":", tr.from_state);
            push_json_str(out, &tr.trigger);
            let _ = write!(out, ",\"to_state\":{}}}", tr.to_state);
        }
        out.push_str("],\"vars\":[");
        for (i, var) in g.state_machine.vars.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"name\":");
            push_json_str(out, &var.name);
            out.push_str(",\"value\":");
            match &var.value {
                ViewModelValue::Number(v) => {
                    out.push_str("{\"kind\":\"number\",\"v\":");
                    push_json_f64(out, *v)?;
                    out.push('}');
                }
                ViewModelValue::Bool(b) => {
                    let _ = write!(out, "{{\"kind\":\"bool\",\"v\":{b}}}");
                }
                ViewModelValue::StateIndex(si) => {
                    let _ = write!(out, "{{\"kind\":\"state_index\",\"v\":{si}}}");
                }
                ViewModelValue::Text(t) => {
                    out.push_str("{\"kind\":\"text\",\"v\":");
                    push_json_str(out, t);
                    out.push('}');
                }
            }
            out.push('}');
        }
        out.push_str("]}");

        // Keyframes
        out.push_str(",\"keyframes\":[");
        for (i, trk) in g.keyframes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "{{\"node_id\":{},\"channel\":", trk.node_id);
            push_json_str(out, trk.channel.as_str());
            out.push_str(",\"samples\":[");
            for (si, smp) in trk.samples.iter().enumerate() {
                if si > 0 {
                    out.push(',');
                }
                out.push_str("{\"time_s\":");
                push_json_f64(out, smp.time_s)?;
                out.push_str(",\"value\":");
                push_json_f64(out, smp.value)?;
                out.push_str(",\"easing\":");
                match smp.easing {
                    KeyframeEasing::Linear => out.push_str("{\"kind\":\"linear\"}"),
                    KeyframeEasing::Step => out.push_str("{\"kind\":\"step\"}"),
                    KeyframeEasing::CubicBezier2D { c1x, c1y, c2x, c2y } => {
                        out.push_str("{\"kind\":\"cubic_bezier\",\"c1x\":");
                        push_json_f64(out, c1x)?;
                        out.push_str(",\"c1y\":");
                        push_json_f64(out, c1y)?;
                        out.push_str(",\"c2x\":");
                        push_json_f64(out, c2x)?;
                        out.push_str(",\"c2y\":");
                        push_json_f64(out, c2y)?;
                        out.push('}');
                    }
                }
                out.push('}');
            }
            out.push_str("]}");
        }
        out.push_str("]}");
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Pure-Rust Hand-Rolled Recursive-Descent JSON Parser + Bomb Guards
    // ------------------------------------------------------------------------

    #[derive(Debug, Clone)]
    enum JsonVal {
        Null,
        Bool(bool),
        Num(f64),
        Str(String),
        Arr(Vec<JsonVal>),
        Obj(Vec<(String, JsonVal)>),
    }

    impl JsonVal {
        fn as_obj(&self) -> Result<&[(String, JsonVal)], VuxError> {
            match self {
                Self::Obj(m) => Ok(m),
                _ => Err(VuxError::ParseFailure),
            }
        }

        fn as_arr(&self) -> Result<&[JsonVal], VuxError> {
            match self {
                Self::Arr(a) => Ok(a),
                _ => Err(VuxError::ParseFailure),
            }
        }

        fn as_str(&self) -> Result<&str, VuxError> {
            match self {
                Self::Str(s) => Ok(s),
                _ => Err(VuxError::ParseFailure),
            }
        }

        fn as_bool(&self) -> Result<bool, VuxError> {
            match *self {
                Self::Bool(b) => Ok(b),
                _ => Err(VuxError::ParseFailure),
            }
        }

        fn as_f64(&self) -> Result<f64, VuxError> {
            match *self {
                Self::Num(v) => require_finite(v),
                _ => Err(VuxError::ParseFailure),
            }
        }

        fn as_u32(&self) -> Result<u32, VuxError> {
            let v = self.as_f64()?;
            if v < 0.0 || v > (u32::MAX as f64) || (v - (v as u32 as f64)).abs() > 0.0 {
                return Err(VuxError::InvalidFormat);
            }
            Ok(v as u32)
        }

        fn as_i32(&self) -> Result<i32, VuxError> {
            let v = self.as_f64()?;
            if v < (i32::MIN as f64)
                || v > (i32::MAX as f64)
                || (v - (v as i32 as f64)).abs() > 0.0
            {
                return Err(VuxError::InvalidFormat);
            }
            Ok(v as i32)
        }

        fn as_u16(&self) -> Result<u16, VuxError> {
            let v = self.as_u32()?;
            u16::try_from(v).map_err(|_| VuxError::InvalidFormat)
        }

        fn as_u8(&self) -> Result<u8, VuxError> {
            let v = self.as_u32()?;
            u8::try_from(v).map_err(|_| VuxError::InvalidFormat)
        }

        fn field(&self, key: &str) -> Result<&JsonVal, VuxError> {
            for (k, v) in self.as_obj()? {
                if k == key {
                    return Ok(v);
                }
            }
            Err(VuxError::ParseFailure)
        }

        fn opt_field(&self, key: &str) -> Result<Option<&JsonVal>, VuxError> {
            let v = self.field(key)?;
            if matches!(v, JsonVal::Null) {
                Ok(None)
            } else {
                Ok(Some(v))
            }
        }

        fn maybe_field(&self, key: &str) -> Result<Option<&JsonVal>, VuxError> {
            for (k, v) in self.as_obj()? {
                if k == key {
                    if matches!(v, JsonVal::Null) {
                        return Ok(None);
                    }
                    return Ok(Some(v));
                }
            }
            Ok(None)
        }
    }

    struct JsonParser<'a> {
        bytes: &'a [u8],
        pos: usize,
        total_items: usize,
    }

    impl<'a> JsonParser<'a> {
        fn new(bytes: &'a [u8]) -> Self {
            Self {
                bytes,
                pos: 0,
                total_items: 0,
            }
        }

        fn bump_items(&mut self) -> Result<(), VuxError> {
            self.total_items += 1;
            if self.total_items > MAX_JSON_ITEMS {
                return Err(VuxError::ResourceLimitExceeded {
                    limit: MAX_JSON_ITEMS,
                    requested: self.total_items,
                });
            }
            Ok(())
        }

        fn skip_ws(&mut self) {
            while self.pos < self.bytes.len() {
                match self.bytes[self.pos] {
                    b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                    _ => break,
                }
            }
        }

        fn peek(&self) -> Option<u8> {
            self.bytes.get(self.pos).copied()
        }

        fn expect_byte(&mut self, b: u8) -> Result<(), VuxError> {
            self.skip_ws();
            if self.peek() == Some(b) {
                self.pos += 1;
                Ok(())
            } else {
                Err(VuxError::ParseFailure)
            }
        }

        fn parse_value(&mut self, depth: u16) -> Result<JsonVal, VuxError> {
            if depth >= MAX_JSON_DEPTH {
                return Err(VuxError::MaxNestingExceeded {
                    limit: MAX_JSON_DEPTH,
                });
            }
            self.bump_items()?;
            self.skip_ws();
            match self.peek().ok_or(VuxError::ParseFailure)? {
                b'n' => {
                    if self.bytes[self.pos..].starts_with(b"null") {
                        self.pos += 4;
                        Ok(JsonVal::Null)
                    } else {
                        Err(VuxError::ParseFailure)
                    }
                }
                b't' => {
                    if self.bytes[self.pos..].starts_with(b"true") {
                        self.pos += 4;
                        Ok(JsonVal::Bool(true))
                    } else {
                        Err(VuxError::ParseFailure)
                    }
                }
                b'f' => {
                    if self.bytes[self.pos..].starts_with(b"false") {
                        self.pos += 5;
                        Ok(JsonVal::Bool(false))
                    } else {
                        Err(VuxError::ParseFailure)
                    }
                }
                b'"' => Ok(JsonVal::Str(self.parse_string()?)),
                b'[' => self.parse_array(depth + 1),
                b'{' => self.parse_object(depth + 1),
                b'-' | b'0'..=b'9' => Ok(JsonVal::Num(self.parse_number()?)),
                b'N' | b'I' => Err(VuxError::NonFiniteInput),
                _ => Err(VuxError::ParseFailure),
            }
        }

        fn parse_hex4(&mut self) -> Result<u16, VuxError> {
            if self.pos + 4 > self.bytes.len() {
                return Err(VuxError::ParseFailure);
            }
            let mut val = 0u16;
            for _ in 0..4 {
                let b = self.bytes[self.pos];
                self.pos += 1;
                let nib = match b {
                    b'0'..=b'9' => (b - b'0') as u16,
                    b'a'..=b'f' => (b - b'a' + 10) as u16,
                    b'A'..=b'F' => (b - b'A' + 10) as u16,
                    _ => return Err(VuxError::ParseFailure),
                };
                val = (val << 4) | nib;
            }
            Ok(val)
        }

        fn parse_string(&mut self) -> Result<String, VuxError> {
            if self.peek() != Some(b'"') {
                return Err(VuxError::ParseFailure);
            }
            self.pos += 1;
            let mut out = String::new();
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if b == b'"' {
                    self.pos += 1;
                    return Ok(out);
                }
                if b < 0x20 {
                    return Err(VuxError::ParseFailure);
                }
                if b == b'\\' {
                    self.pos += 1;
                    let esc = self.peek().ok_or(VuxError::ParseFailure)?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.pos + 2 <= self.bytes.len()
                                    && self.bytes[self.pos] == b'\\'
                                    && self.bytes[self.pos + 1] == b'u'
                                {
                                    self.pos += 2;
                                    let low = self.parse_hex4()?;
                                    if !(0xDC00..=0xDFFF).contains(&low) {
                                        return Err(VuxError::ParseFailure);
                                    }
                                    let cp = 0x10000
                                        + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                    out.push(char::from_u32(cp).ok_or(VuxError::ParseFailure)?);
                                } else {
                                    return Err(VuxError::ParseFailure);
                                }
                            } else {
                                out.push(char::from_u32(code as u32).ok_or(VuxError::ParseFailure)?);
                            }
                        }
                        _ => return Err(VuxError::ParseFailure),
                    }
                } else if b < 0x80 {
                    out.push(b as char);
                    self.pos += 1;
                } else {
                    let char_len = if (b & 0xE0) == 0xC0 {
                        2
                    } else if (b & 0xF0) == 0xE0 {
                        3
                    } else if (b & 0xF8) == 0xF0 {
                        4
                    } else {
                        return Err(VuxError::ParseFailure);
                    };
                    if self.pos + char_len > self.bytes.len() {
                        return Err(VuxError::ParseFailure);
                    }
                    let s = core::str::from_utf8(&self.bytes[self.pos..self.pos + char_len])
                        .map_err(|_| VuxError::ParseFailure)?;
                    let ch = s.chars().next().ok_or(VuxError::ParseFailure)?;
                    out.push(ch);
                    self.pos += char_len;
                }
            }
            Err(VuxError::ParseFailure)
        }

        fn parse_number(&mut self) -> Result<f64, VuxError> {
            let start = self.pos;
            if self.peek() == Some(b'-') {
                self.pos += 1;
            }
            if self.bytes[self.pos..].starts_with(b"Infinity")
                || self.bytes[self.pos..].starts_with(b"NaN")
            {
                return Err(VuxError::NonFiniteInput);
            }
            match self.peek() {
                Some(b'0') => {
                    self.pos += 1;
                    if matches!(self.peek(), Some(b'0'..=b'9')) {
                        return Err(VuxError::ParseFailure);
                    }
                }
                Some(b'1'..=b'9') => {
                    self.pos += 1;
                    while matches!(self.peek(), Some(b'0'..=b'9')) {
                        self.pos += 1;
                    }
                }
                _ => return Err(VuxError::ParseFailure),
            }
            if self.peek() == Some(b'.') {
                self.pos += 1;
                if !matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(VuxError::ParseFailure);
                }
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            if matches!(self.peek(), Some(b'e' | b'E')) {
                self.pos += 1;
                if matches!(self.peek(), Some(b'+' | b'-')) {
                    self.pos += 1;
                }
                if !matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(VuxError::ParseFailure);
                }
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            let slice = core::str::from_utf8(&self.bytes[start..self.pos])
                .map_err(|_| VuxError::ParseFailure)?;
            let val: f64 = slice.parse().map_err(|_| VuxError::ParseFailure)?;
            require_finite(val)?;
            Ok(norm_zero(val))
        }

        fn parse_array(&mut self, depth: u16) -> Result<JsonVal, VuxError> {
            self.expect_byte(b'[')?;
            let mut items = Vec::new();
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(JsonVal::Arr(items));
            }
            loop {
                items.push(self.parse_value(depth)?);
                self.skip_ws();
                match self.peek() {
                    Some(b',') => self.pos += 1,
                    Some(b']') => {
                        self.pos += 1;
                        return Ok(JsonVal::Arr(items));
                    }
                    _ => return Err(VuxError::ParseFailure),
                }
            }
        }

        fn parse_object(&mut self, depth: u16) -> Result<JsonVal, VuxError> {
            self.expect_byte(b'{')?;
            let mut entries = Vec::new();
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(JsonVal::Obj(entries));
            }
            loop {
                self.skip_ws();
                let key = self.parse_string()?;
                if entries.iter().any(|(k, _)| k == &key) {
                    return Err(VuxError::ParseFailure);
                }
                self.expect_byte(b':')?;
                let val = self.parse_value(depth)?;
                entries.push((key, val));
                self.skip_ws();
                match self.peek() {
                    Some(b',') => self.pos += 1,
                    Some(b'}') => {
                        self.pos += 1;
                        return Ok(JsonVal::Obj(entries));
                    }
                    _ => return Err(VuxError::ParseFailure),
                }
            }
        }
    }

    fn decode_vec2(v: &JsonVal) -> Result<Vec2, VuxError> {
        let a = v.as_arr()?;
        if a.len() != 2 {
            return Err(VuxError::InvalidFormat);
        }
        Ok(Vec2::new(a[0].as_f64()?, a[1].as_f64()?))
    }

    fn decode_vec3(v: &JsonVal) -> Result<Vec3, VuxError> {
        let a = v.as_arr()?;
        if a.len() != 3 {
            return Err(VuxError::InvalidFormat);
        }
        Ok(Vec3::new(a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?))
    }

    fn decode_oklch(v: &JsonVal) -> Result<OklchColor, VuxError> {
        Ok(OklchColor::new(
            v.field("l")?.as_f64()?,
            v.field("c")?.as_f64()?,
            v.field("h")?.as_f64()?,
            v.field("a")?.as_f64()?,
        ))
    }

    fn decode_transform(v: &JsonVal) -> Result<Transform3D, VuxError> {
        let a = v.as_arr()?;
        if a.len() != 16 {
            return Err(VuxError::InvalidFormat);
        }
        let mut m = [[0.0; 4]; 4];
        for r in 0..4 {
            for c in 0..4 {
                m[r][c] = a[r * 4 + c].as_f64()?;
            }
        }
        Ok(Transform3D { m })
    }

    fn decode_paint(v: &JsonVal) -> Result<PaintStyle, VuxError> {
        match v.field("kind")?.as_str()? {
            "solid" => Ok(PaintStyle::Solid(decode_oklch(v.field("color")?)?)),
            "linear_gradient" => Ok(PaintStyle::LinearGradient {
                p0: decode_vec2(v.field("p0")?)?,
                p1: decode_vec2(v.field("p1")?)?,
                stops_offset: v.field("stops_offset")?.as_u32()?,
                stops_len: v.field("stops_len")?.as_u16()?,
            }),
            "radial_gradient" => Ok(PaintStyle::RadialGradient {
                c0: decode_vec2(v.field("c0")?)?,
                r0: v.field("r0")?.as_f64()?,
                c1: decode_vec2(v.field("c1")?)?,
                r1: v.field("r1")?.as_f64()?,
                stops_offset: v.field("stops_offset")?.as_u32()?,
                stops_len: v.field("stops_len")?.as_u16()?,
            }),
            "pattern" => Ok(PaintStyle::Pattern {
                tile_w: v.field("tile_w")?.as_f64()?,
                tile_h: v.field("tile_h")?.as_f64()?,
                prim_offset: v.field("prim_offset")?.as_u32()?,
                prim_len: v.field("prim_len")?.as_u16()?,
            }),
            _ => Err(VuxError::InvalidFormat),
        }
    }

    fn decode_material(v: &JsonVal) -> Result<MaterialStyle, VuxError> {
        Ok(MaterialStyle {
            fill: decode_paint(v.field("fill")?)?,
            stroke: decode_paint(v.field("stroke")?)?,
            stroke_width: v.field("stroke_width")?.as_f64()?,
            bevel_radius: v.field("bevel_radius")?.as_f64()?,
            sdf_feather: v.field("sdf_feather")?.as_f64()?,
            clip_id: match v.opt_field("clip_id")? {
                Some(x) => Some(x.as_u32()?),
                None => None,
            },
            mask_id: match v.opt_field("mask_id")? {
                Some(x) => Some(x.as_u32()?),
                None => None,
            },
            opaque: v.field("opaque")?.as_bool()?,
            zero_thickness_cull: v.field("zero_thickness_cull")?.as_bool()?,
        })
    }

    fn decode_geom(v: &JsonVal) -> Result<PrimitiveGeom, VuxError> {
        match v.field("kind")?.as_str()? {
            "line" => Ok(PrimitiveGeom::Line(Line3::new(
                decode_vec3(v.field("p0")?)?,
                decode_vec3(v.field("p1")?)?,
            ))),
            "quad_bezier" => Ok(PrimitiveGeom::QuadBezier(QuadBezier3::new(
                decode_vec3(v.field("p0")?)?,
                decode_vec3(v.field("p1")?)?,
                decode_vec3(v.field("p2")?)?,
            ))),
            "cubic_bezier" => Ok(PrimitiveGeom::CubicBezier(CubicBezier3::new(
                decode_vec3(v.field("p0")?)?,
                decode_vec3(v.field("p1")?)?,
                decode_vec3(v.field("p2")?)?,
                decode_vec3(v.field("p3")?)?,
            ))),
            "rational_arc" => Ok(PrimitiveGeom::RationalArc(RationalConicArc3::new(
                decode_vec3(v.field("p0")?)?,
                decode_vec3(v.field("p1")?)?,
                decode_vec3(v.field("p2")?)?,
                v.field("w0")?.as_f64()?,
                v.field("w1")?.as_f64()?,
                v.field("w2")?.as_f64()?,
            ))),
            "superellipse" => Ok(PrimitiveGeom::Superellipse(Superellipse3 {
                center: decode_vec3(v.field("center")?)?,
                e1: decode_vec3(v.field("e1")?)?,
                e2: decode_vec3(v.field("e2")?)?,
                a: v.field("a")?.as_f64()?,
                b: v.field("b")?.as_f64()?,
                eps: v.field("eps")?.as_f64()?,
            })),
            "sphere" => Ok(PrimitiveGeom::Sphere {
                center: decode_vec3(v.field("center")?)?,
                radius: v.field("radius")?.as_f64()?,
            }),
            "rounded_box" => Ok(PrimitiveGeom::RoundedBox {
                center: decode_vec3(v.field("center")?)?,
                half_extents: decode_vec3(v.field("half_extents")?)?,
                radius: v.field("radius")?.as_f64()?,
            }),
            "extruded_rounded_rect" => Ok(PrimitiveGeom::ExtrudedRoundedRect {
                center: decode_vec3(v.field("center")?)?,
                half_extents_xy: [v.field("hx")?.as_f64()?, v.field("hy")?.as_f64()?],
                corner_radius: v.field("corner_radius")?.as_f64()?,
                half_depth_z: v.field("half_depth_z")?.as_f64()?,
                bevel_radius: v.field("bevel_radius")?.as_f64()?,
            }),
            "closed_contour_2d" => Ok(PrimitiveGeom::ClosedContour2D {
                seg_offset: v.field("seg_offset")?.as_u32()?,
                seg_len: v.field("seg_len")?.as_u32()?,
                z_center: v.field("z_center")?.as_f64()?,
                half_depth_z: v.field("half_depth_z")?.as_f64()?,
                fill_rule_evenodd: v.field("fill_rule_evenodd")?.as_bool()?,
            }),
            "capsule" => Ok(PrimitiveGeom::Capsule {
                a: decode_vec3(v.field("a")?)?,
                b: decode_vec3(v.field("b")?)?,
                radius: v.field("radius")?.as_f64()?,
            }),
            "torus" => Ok(PrimitiveGeom::Torus {
                center: decode_vec3(v.field("center")?)?,
                normal: decode_vec3(v.field("normal")?)?,
                major_r: v.field("major_r")?.as_f64()?,
                minor_r: v.field("minor_r")?.as_f64()?,
            }),
            "superquadric" => Ok(PrimitiveGeom::Superquadric {
                center: decode_vec3(v.field("center")?)?,
                semi_axes: decode_vec3(v.field("semi_axes")?)?,
                eps1: v.field("eps1")?.as_f64()?,
                eps2: v.field("eps2")?.as_f64()?,
                leaf_id: v.field("leaf_id")?.as_u32()?,
            }),
            "quad_panel" => {
                let cs = v.field("corners")?.as_arr()?;
                if cs.len() != 4 {
                    return Err(VuxError::InvalidFormat);
                }
                Ok(PrimitiveGeom::QuadPanel {
                    corners: [
                        decode_vec3(&cs[0])?,
                        decode_vec3(&cs[1])?,
                        decode_vec3(&cs[2])?,
                        decode_vec3(&cs[3])?,
                    ],
                    corner_radius: v.field("corner_radius")?.as_f64()?,
                    thickness: v.field("thickness")?.as_f64()?,
                })
            }
            "color_slice_2d" => Ok(PrimitiveGeom::ColorSlice2D {
                center: decode_vec3(v.field("center")?)?,
                half_extents: decode_vec2(v.field("half_extents")?)?,
                hue_rad: v.field("hue_rad")?.as_f64()?,
            }),
            _ => Err(VuxError::InvalidFormat),
        }
    }

    fn decode_layout(v: &JsonVal) -> Result<LayoutRule, VuxError> {
        match v.field("kind")?.as_str()? {
            "fixed" => Ok(LayoutRule::Fixed {
                x: v.field("x")?.as_f64()?,
                y: v.field("y")?.as_f64()?,
                w: v.field("w")?.as_f64()?,
                h: v.field("h")?.as_f64()?,
                depth_z: v.field("depth_z")?.as_f64()?,
            }),
            "hug" => Ok(LayoutRule::Hug {
                pad_x: v.field("pad_x")?.as_f64()?,
                pad_y: v.field("pad_y")?.as_f64()?,
                depth_z: v.field("depth_z")?.as_f64()?,
            }),
            "fill" => Ok(LayoutRule::Fill {
                margin: v.field("margin")?.as_f64()?,
                depth_z: v.field("depth_z")?.as_f64()?,
            }),
            "stack_row" => Ok(LayoutRule::StackRow {
                x: v.field("x")?.as_f64()?,
                y: v.field("y")?.as_f64()?,
                gap: v.field("gap")?.as_f64()?,
                align_y: v.field("align_y")?.as_f64()?,
                depth_z: v.field("depth_z")?.as_f64()?,
            }),
            "stack_col" => Ok(LayoutRule::StackCol {
                x: v.field("x")?.as_f64()?,
                y: v.field("y")?.as_f64()?,
                gap: v.field("gap")?.as_f64()?,
                align_x: v.field("align_x")?.as_f64()?,
                depth_z: v.field("depth_z")?.as_f64()?,
            }),
            "anchor" => Ok(LayoutRule::Anchor {
                anchor_x: v.field("anchor_x")?.as_f64()?,
                anchor_y: v.field("anchor_y")?.as_f64()?,
                offset_x: v.field("offset_x")?.as_f64()?,
                offset_y: v.field("offset_y")?.as_f64()?,
                depth_z: v.field("depth_z")?.as_f64()?,
            }),
            _ => Err(VuxError::InvalidFormat),
        }
    }

    fn decode_conformance_tier(v: &JsonVal) -> Result<ConformanceTier, VuxError> {
        match v.as_str()? {
            "certified" => Ok(ConformanceTier::Certified),
            "compat" => Ok(ConformanceTier::Compat),
            _ => Err(VuxError::InvalidFormat),
        }
    }

    fn decode_bsp_occlusion_bound(v: &JsonVal) -> Result<BspOcclusionBound, VuxError> {
        match v.field("kind")?.as_str()? {
            "exact_planar_zero_inversion" => Ok(BspOcclusionBound::ExactPlanarZeroInversion),
            "bounded_convex_proxy" => Ok(BspOcclusionBound::BoundedConvexProxy {
                non_planar_count: v.field("non_planar_count")?.as_u32()? as usize,
                thick_slab_count: v.field("thick_slab_count")?.as_u32()? as usize,
                overlapping_pairs: v.field("overlapping_pairs")?.as_u32()? as usize,
            }),
            "requires_volumetric_subdivision" => {
                let mut offending = Vec::new();
                for item in v.field("offending_prims")?.as_arr()? {
                    offending.push(item.as_u32()?);
                }
                Ok(BspOcclusionBound::RequiresVolumetricSubdivision {
                    offending_prims: offending,
                })
            }
            _ => Err(VuxError::InvalidFormat),
        }
    }

    fn decode_graph(v: &JsonVal, allow_v1_upgrade: bool) -> Result<VuxScreenGraph, VuxError> {
        let schema_version = v.field("schema_version")?.as_u32()?;
        let is_v1 = allow_v1_upgrade && schema_version == SCREEN_SOR_SCHEMA_VERSION_V1;
        if schema_version != SCREEN_SOR_SCHEMA_VERSION && !is_v1 {
            return Err(VuxError::InvalidFormat);
        }
        let id = v.field("id")?.as_str()?.to_string();
        let title = v.field("title")?.as_str()?.to_string();
        let mode_hint =
            BuilderMode::from_name(v.field("mode_hint")?.as_str()?).ok_or(VuxError::InvalidFormat)?;
        let conformance_tier = if is_v1 {
            match v.maybe_field("conformance_tier")? {
                Some(ct) => decode_conformance_tier(ct)?,
                None => ConformanceTier::Certified,
            }
        } else {
            decode_conformance_tier(v.field("conformance_tier")?)?
        };
        let bsp_occlusion_bound = if is_v1 {
            match v.maybe_field("bsp_occlusion_bound")? {
                Some(b) => Some(decode_bsp_occlusion_bound(b)?),
                None => None,
            }
        } else {
            match v.opt_field("bsp_occlusion_bound")? {
                Some(b) => Some(decode_bsp_occlusion_bound(b)?),
                None => None,
            }
        };

        let cam_v = v.field("camera")?;
        let camera = Camera3D {
            eye: decode_vec3(cam_v.field("eye")?)?,
            target: decode_vec3(cam_v.field("target")?)?,
            up: decode_vec3(cam_v.field("up")?)?,
            fov_y_rad: cam_v.field("fov_y_rad")?.as_f64()?,
            z_near: cam_v.field("z_near")?.as_f64()?,
            z_far: cam_v.field("z_far")?.as_f64()?,
            zoom: cam_v.field("zoom")?.as_f64()?,
            orthographic: cam_v.field("orthographic")?.as_bool()?,
        };
        let background = decode_oklch(v.field("background")?)?;
        let vp_v = v.field("design_viewport")?;
        let design_viewport = Viewport::new(
            vp_v.field("width")?.as_u32()?,
            vp_v.field("height")?.as_u32()?,
            vp_v.field("dpi_scale")?.as_f64()?,
            vp_v.field("bit_depth")?.as_u8()?,
        );

        let mut nodes = Vec::new();
        for nv in v.field("nodes")?.as_arr()? {
            let text = match nv.opt_field("text")? {
                Some(tv) => Some(ScreenTextSpec {
                    content: tv.field("content")?.as_str()?.to_string(),
                    style: FontStyle {
                        size_em: tv.field("size_em")?.as_f64()?,
                        weight: tv.field("weight")?.as_u16()?,
                        slant_rad: tv.field("slant_rad")?.as_f64()?,
                        extrude_depth: tv.field("extrude_depth")?.as_f64()?,
                        tracking: tv.field("tracking")?.as_f64()?,
                        mode: match tv.field("mode")?.as_str()? {
                            "mode1" => FontMode::Mode1MinkowskiStroke,
                            "mode2" => FontMode::Mode2MultiMasterClosed,
                            _ => return Err(VuxError::InvalidFormat),
                        },
                        direction: match tv.field("direction")?.as_str()? {
                            "ltr" => TextDirection::Ltr,
                            "rtl" => TextDirection::Rtl,
                            "auto" => TextDirection::Auto,
                            _ => return Err(VuxError::InvalidFormat),
                        },
                    },
                    color: decode_oklch(tv.field("color")?)?,
                    offset: decode_vec3(tv.field("offset")?)?,
                }),
                None => None,
            };
            let spring = match nv.opt_field("spring")? {
                Some(sv) => Some(SpringBinding {
                    preset: SpringPreset::from_name(sv.field("preset")?.as_str()?)
                        .ok_or(VuxError::InvalidFormat)?,
                    params: SpringParams {
                        omega0: sv.field("omega0")?.as_f64()?,
                        zeta: sv.field("zeta")?.as_f64()?,
                        eps_pos: sv.field("eps_pos")?.as_f64()?,
                        eps_vel: sv.field("eps_vel")?.as_f64()?,
                    },
                    initial: SpringState::new(
                        decode_vec3(sv.field("pos")?)?,
                        decode_vec3(sv.field("vel")?)?,
                    ),
                }),
                None => None,
            };
            let field = match nv.opt_field("field")? {
                Some(fv) => Some(match fv.field("kind")?.as_str()? {
                    "plummer" => VectorFieldSpec::PlummerGravity {
                        center: decode_vec3(fv.field("center")?)?,
                        strength: fv.field("strength")?.as_f64()?,
                        softening_r0: fv.field("softening_r0")?.as_f64()?,
                    },
                    "lamb_oseen" => VectorFieldSpec::LambOseenVortex {
                        center: decode_vec3(fv.field("center")?)?,
                        axis: decode_vec3(fv.field("axis")?)?,
                        circulation: fv.field("circulation")?.as_f64()?,
                        core_r0: fv.field("core_r0")?.as_f64()?,
                    },
                    "wendland" => VectorFieldSpec::WendlandCursor {
                        center: decode_vec3(fv.field("center")?)?,
                        radius: fv.field("radius")?.as_f64()?,
                        strength: fv.field("strength")?.as_f64()?,
                    },
                    _ => return Err(VuxError::InvalidFormat),
                }),
                None => None,
            };
            let visible_in_states = match nv.opt_field("visible_in_states")? {
                Some(arr) => {
                    let mut vs = Vec::new();
                    for item in arr.as_arr()? {
                        vs.push(item.as_u8()?);
                    }
                    Some(vs)
                }
                None => None,
            };
            nodes.push(ScreenNode {
                id: nv.field("id")?.as_u32()?,
                name: nv.field("name")?.as_str()?.to_string(),
                role: nv.field("role")?.as_str()?.to_string(),
                aria_label: nv.field("aria_label")?.as_str()?.to_string(),
                focusable: nv.field("focusable")?.as_bool()?,
                tab_index: match nv.opt_field("tab_index")? {
                    Some(ti) => Some(ti.as_i32()?),
                    None => None,
                },
                parent: match nv.opt_field("parent")? {
                    Some(p) => Some(p.as_u32()?),
                    None => None,
                },
                layout: decode_layout(nv.field("layout")?)?,
                geom: match nv.opt_field("geom")? {
                    Some(gm) => Some(decode_geom(gm)?),
                    None => None,
                },
                material: decode_material(nv.field("material")?)?,
                transform: decode_transform(nv.field("transform")?)?,
                text,
                spring,
                field,
                smin_k: match nv.opt_field("smin_k")? {
                    Some(k) => Some(k.as_f64()?),
                    None => None,
                },
                morph_target_center: match nv.opt_field("morph_target_center")? {
                    Some(c) => Some(decode_vec3(c)?),
                    None => None,
                },
                visible_in_states,
                source_node_id: if is_v1 {
                    match nv.maybe_field("source_node_id")? {
                        Some(s) => Some(s.as_str()?.to_string()),
                        None => None,
                    }
                } else {
                    match nv.opt_field("source_node_id")? {
                        Some(s) => Some(s.as_str()?.to_string()),
                        None => None,
                    }
                },
                fractional_order: if is_v1 {
                    match nv.maybe_field("fractional_order")? {
                        Some(s) => s.as_str()?.to_string(),
                        None => String::new(),
                    }
                } else {
                    nv.field("fractional_order")?.as_str()?.to_string()
                },
            });
        }

        let mut gradient_stops = Vec::new();
        for sv in v.field("gradient_stops")?.as_arr()? {
            gradient_stops.push(GradientStop {
                offset: sv.field("offset")?.as_f64()?,
                color: decode_oklch(sv.field("color")?)?,
            });
        }

        let mut contour_segs = Vec::new();
        for cv in v.field("contour_segs")?.as_arr()? {
            contour_segs.push(match cv.field("kind")?.as_str()? {
                "line" => ContourSeg2D::Line {
                    p0: decode_vec2(cv.field("p0")?)?,
                    p1: decode_vec2(cv.field("p1")?)?,
                },
                "quad" => ContourSeg2D::Quad {
                    p0: decode_vec2(cv.field("p0")?)?,
                    p1: decode_vec2(cv.field("p1")?)?,
                    p2: decode_vec2(cv.field("p2")?)?,
                },
                "cubic" => ContourSeg2D::Cubic {
                    p0: decode_vec2(cv.field("p0")?)?,
                    p1: decode_vec2(cv.field("p1")?)?,
                    p2: decode_vec2(cv.field("p2")?)?,
                    p3: decode_vec2(cv.field("p3")?)?,
                },
                _ => return Err(VuxError::InvalidFormat),
            });
        }

        let mut snap_blocks = Vec::new();
        for bv in v.field("snap_blocks")?.as_arr()? {
            let port = SnapBlockPortKind::from_name(bv.field("port")?.as_str()?)
                .ok_or(VuxError::InvalidFormat)?;
            let op_v = bv.field("op")?;
            let op = match op_v.field("kind")?.as_str()? {
                "melt_glue" => SnapBlockOp::MeltGlue(op_v.field("v")?.as_f64()?),
                "stack_row" => SnapBlockOp::StackRow(op_v.field("v")?.as_f64()?),
                "stack_column" => SnapBlockOp::StackColumn(op_v.field("v")?.as_f64()?),
                "bounce_spring" => SnapBlockOp::BounceSpring(
                    SpringPreset::from_name(op_v.field("preset")?.as_str()?)
                        .ok_or(VuxError::InvalidFormat)?,
                ),
                "swirl_field" => SnapBlockOp::SwirlField(op_v.field("v")?.as_f64()?),
                "state_flip" => SnapBlockOp::StateFlip(op_v.field("state")?.as_u8()?),
                _ => return Err(VuxError::InvalidFormat),
            };
            snap_blocks.push(SnapBlockBinding {
                id: bv.field("id")?.as_u32()?,
                target_node_id: bv.field("target_node_id")?.as_u32()?,
                port,
                op,
            });
        }

        let sm_v = v.field("state_machine")?;
        let mut states = Vec::new();
        for sv in sm_v.field("states")?.as_arr()? {
            let mut overrides = Vec::new();
            for ov in sv.field("overrides")?.as_arr()? {
                overrides.push(NodeStateOverride {
                    node_id: ov.field("node_id")?.as_u32()?,
                    visible: match ov.opt_field("visible")? {
                        Some(x) => Some(x.as_bool()?),
                        None => None,
                    },
                    offset: match ov.opt_field("offset")? {
                        Some(x) => Some(decode_vec3(x)?),
                        None => None,
                    },
                    fill_color: match ov.opt_field("fill_color")? {
                        Some(x) => Some(decode_oklch(x)?),
                        None => None,
                    },
                    text_color: match ov.opt_field("text_color")? {
                        Some(x) => Some(decode_oklch(x)?),
                        None => None,
                    },
                    scale: match ov.opt_field("scale")? {
                        Some(x) => Some(x.as_f64()?),
                        None => None,
                    },
                });
            }
            states.push(ScreenStateDef {
                id: sv.field("id")?.as_u8()?,
                name: sv.field("name")?.as_str()?.to_string(),
                overrides,
            });
        }
        let mut transitions = Vec::new();
        for trv in sm_v.field("transitions")?.as_arr()? {
            transitions.push(StateTransition {
                from_state: trv.field("from_state")?.as_u8()?,
                trigger: trv.field("trigger")?.as_str()?.to_string(),
                to_state: trv.field("to_state")?.as_u8()?,
            });
        }
        let mut vars = Vec::new();
        for vv in sm_v.field("vars")?.as_arr()? {
            let val_v = vv.field("value")?;
            let value = match val_v.field("kind")?.as_str()? {
                "number" => ViewModelValue::Number(val_v.field("v")?.as_f64()?),
                "bool" => ViewModelValue::Bool(val_v.field("v")?.as_bool()?),
                "state_index" => ViewModelValue::StateIndex(val_v.field("v")?.as_u8()?),
                "text" => ViewModelValue::Text(val_v.field("v")?.as_str()?.to_string()),
                _ => return Err(VuxError::InvalidFormat),
            };
            vars.push(ViewModelVar {
                name: vv.field("name")?.as_str()?.to_string(),
                value,
            });
        }
        let state_machine = StateMachineSpec {
            initial_state: sm_v.field("initial_state")?.as_u8()?,
            states,
            transitions,
            vars,
        };

        let mut keyframes = Vec::new();
        for kv in v.field("keyframes")?.as_arr()? {
            let channel = KeyframeChannel::from_name(kv.field("channel")?.as_str()?)
                .ok_or(VuxError::InvalidFormat)?;
            let mut samples = Vec::new();
            for sv in kv.field("samples")?.as_arr()? {
                let ev = sv.field("easing")?;
                let easing = match ev.field("kind")?.as_str()? {
                    "linear" => KeyframeEasing::Linear,
                    "step" => KeyframeEasing::Step,
                    "cubic_bezier" => KeyframeEasing::CubicBezier2D {
                        c1x: ev.field("c1x")?.as_f64()?,
                        c1y: ev.field("c1y")?.as_f64()?,
                        c2x: ev.field("c2x")?.as_f64()?,
                        c2y: ev.field("c2y")?.as_f64()?,
                    },
                    _ => return Err(VuxError::InvalidFormat),
                };
                samples.push(KeyframeSample {
                    time_s: sv.field("time_s")?.as_f64()?,
                    value: sv.field("value")?.as_f64()?,
                    easing,
                });
            }
            keyframes.push(KeyframeTrack {
                node_id: kv.field("node_id")?.as_u32()?,
                channel,
                samples,
            });
        }

        Ok(VuxScreenGraph {
            schema_version,
            id,
            title,
            mode_hint,
            camera,
            background,
            design_viewport,
            nodes,
            gradient_stops,
            contour_segs,
            snap_blocks,
            state_machine,
            keyframes,
            conformance_tier,
            bsp_occlusion_bound,
        })
    }

    // ------------------------------------------------------------------------
    // Self-Contained `vux-aria/1.0`-Compatible Accessibility Tree
    // ------------------------------------------------------------------------

    #[derive(Debug, Clone, PartialEq)]
    pub struct ScreenAriaNode {
        pub dom_node_id: u32,
        pub role: String,
        pub name: String,
        pub value: String,
        pub focusable: bool,
        pub tab_index: Option<i32>,
        pub bounds_3d: Aabb3,
        pub wcag_contrast: Option<f64>,
        pub children: Vec<u32>,
    }

    #[derive(Debug, Clone, PartialEq)]
    pub struct ScreenAriaTree {
        pub schema_version: &'static str,
        pub nodes: Vec<ScreenAriaNode>,
        pub root_indices: Vec<u32>,
        pub focus_order: Vec<u32>,
    }

    impl ScreenAriaTree {
        pub fn to_json(&self) -> Result<String, VuxError> {
            let mut out = String::with_capacity(512);
            out.push_str("{\"schema_version\":");
            push_json_str(&mut out, self.schema_version);
            out.push_str(",\"root_indices\":[");
            for (i, r) in self.root_indices.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{r}");
            }
            out.push_str("],\"focus_order\":[");
            for (i, f) in self.focus_order.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{f}");
            }
            out.push_str("],\"nodes\":[");
            for (i, n) in self.nodes.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{{\"dom_node_id\":{},\"role\":", n.dom_node_id);
                push_json_str(&mut out, &n.role);
                out.push_str(",\"name\":");
                push_json_str(&mut out, &n.name);
                out.push_str(",\"value\":");
                push_json_str(&mut out, &n.value);
                let _ = write!(out, ",\"focusable\":{},\"tab_index\":", n.focusable);
                match n.tab_index {
                    Some(ti) => {
                        let _ = write!(out, "{ti}");
                    }
                    None => out.push_str("null"),
                }
                out.push_str(",\"bounds_3d\":{\"min\":");
                push_json_vec3(&mut out, n.bounds_3d.min)?;
                out.push_str(",\"max\":");
                push_json_vec3(&mut out, n.bounds_3d.max)?;
                out.push_str("},\"wcag_contrast\":");
                match n.wcag_contrast {
                    Some(c) => push_json_f64(&mut out, c)?,
                    None => out.push_str("null"),
                }
                out.push_str(",\"children\":[");
                for (ci, cidx) in n.children.iter().enumerate() {
                    if ci > 0 {
                        out.push(',');
                    }
                    let _ = write!(out, "{cidx}");
                }
                out.push_str("]}");
            }
            out.push_str("]}");
            Ok(out)
        }
    }

    // ------------------------------------------------------------------------
    // Stateless Multi-Runtime Projection & TargetDiagnostics
    // ------------------------------------------------------------------------

    /// Full host-side diagnostic bundle produced alongside `ProjectionResult`.
    #[derive(Debug, Clone, PartialEq)]
    pub struct TargetDiagnostics {
        pub dq_in_bounds: bool,
        pub out_of_dq_nodes: Vec<u32>,
        pub nyquist_worst: NyquistStatus,
        pub nyquist_warnings: u16,
        pub braille_estimated_bytes: u32,
        pub braille_within_cap: bool,
        pub min_wcag_contrast: f64,
        pub wcag_aa_failures: u16,
        pub wcag_warnings: Vec<u32>,
        pub bsp_max_depth: u8,
        pub bsp_depth_ok: bool,
        pub smin_samples: Vec<f64>,
        pub morph_samples: Vec<f64>,
    }

    impl TargetDiagnostics {
        pub fn to_q16(&self) -> ScreenDiagnosticsQ16 {
            let min_c = round_ties_even_f64(self.min_wcag_contrast.clamp(1.0, 21.0) * 1000.0)
                .clamp(1000.0, 21_000.0) as u32;
            ScreenDiagnosticsQ16 {
                out_of_dq_count: self.out_of_dq_nodes.len().min(u16::MAX as usize) as u16,
                nyquist_status: self.nyquist_worst,
                nyquist_warnings: self.nyquist_warnings,
                braille_bytes: self.braille_estimated_bytes,
                braille_within_cap: self.braille_within_cap,
                bsp_depth: self.bsp_max_depth,
                min_contrast_milli: min_c,
                wcag_aa_failures: self.wcag_aa_failures,
            }
        }
    }

    /// Stateless runtime projection output derived from `&VuxScreenGraph`.
    #[derive(Debug, Clone)]
    pub struct ProjectionResult {
        pub target: RuntimeTarget,
        pub time_s: f64,
        pub state_id: u8,
        pub primitives: Vec<RenderPrimitive>,
        pub positioned_glyphs: Vec<PositionedGlyph>,
        pub glyph_runs: Vec<GlyphRunSpan>,
        pub gradient_stops: Vec<GradientStop>,
        pub contour_segs: Vec<ContourSeg2D>,
        pub camera: Camera3D,
        pub viewport: Viewport,
        pub background: OklchColor,
        pub bsp: Option<RenderBsp3D>,
        pub q16_input: Option<OwnedRenderInputQ16>,
        pub aria_tree: ScreenAriaTree,
        pub focus_order: Vec<u32>,
        pub diagnostics: TargetDiagnostics,
        pub sor_sha256: [u8; 32],
        pub projection_sha256: [u8; 32],
    }

    impl ProjectionResult {
        #[inline]
        pub fn as_render_input(&self) -> RenderInput<'_> {
            RenderInput {
                primitives: &self.primitives,
                positioned_glyphs: &self.positioned_glyphs,
                glyph_runs: &self.glyph_runs,
                gradient_stops: &self.gradient_stops,
                contour_segs: &self.contour_segs,
                pattern_prims: &[],
                clip_contours: &[],
                dynamic_slabs: &[],
                portals: &[],
                camera: self.camera,
                viewport: self.viewport,
                background: self.background,
                bsp: self.bsp.as_ref(),
                time_sec: self.time_s,
            }
        }

        #[inline]
        pub fn as_q16_projection(&self) -> Option<ScreenProjectionQ16<'_>> {
            self.q16_input.as_ref().map(|q16| {
                ScreenProjectionQ16::new(
                    self.target,
                    q16.as_ref(),
                    q16.bsp_slice(),
                    self.diagnostics.to_q16(),
                    self.sor_sha256,
                )
            })
        }
    }

    fn resolve_target_viewport_and_camera(
        graph: &VuxScreenGraph,
        target: RuntimeTarget,
    ) -> (Viewport, Camera3D) {
        match target {
            RuntimeTarget::AppUi => {
                let vp = if graph.design_viewport.width >= 320
                    && graph.design_viewport.height >= 240
                {
                    Viewport::new(graph.design_viewport.width, graph.design_viewport.height, 1.0, 8)
                } else {
                    Viewport::new(1280, 720, 1.0, 8)
                };
                let mut cam = graph.camera;
                cam.orthographic = true;
                (vp, cam)
            }
            RuntimeTarget::GamingHud => {
                let vp = Viewport::new(1280, 720, 1.0, 8);
                let mut cam = graph.camera;
                cam.orthographic = false;
                (vp, cam)
            }
            RuntimeTarget::Cinematic => {
                let vp = Viewport::new(640, 360, 1.0, 8);
                let mut cam = graph.camera;
                cam.orthographic = false;
                (vp, cam)
            }
            RuntimeTarget::PhysicalOled => {
                let vp = Viewport::new(128, 64, 1.0, 1);
                let mut cam = graph.camera;
                cam.orthographic = true;
                (vp, cam)
            }
            RuntimeTarget::PhysicalBraille => {
                let vp = Viewport::new(80, 24, 1.0, 1);
                let mut cam = graph.camera;
                cam.orthographic = true;
                (vp, cam)
            }
            RuntimeTarget::PhysicalPlotter => {
                let vp = Viewport::new(640, 480, 1.0, 1);
                let mut cam = graph.camera;
                cam.orthographic = true;
                (vp, cam)
            }
        }
    }

    fn resolve_paint_solid_color(
        paint: PaintStyle,
        stops: &[GradientStop],
    ) -> OklchColor {
        match paint {
            PaintStyle::Solid(c) => c,
            PaintStyle::LinearGradient {
                stops_offset,
                stops_len,
                ..
            }
            | PaintStyle::RadialGradient {
                stops_offset,
                stops_len,
                ..
            } => {
                let idx = stops_offset as usize;
                if stops_len > 0 && idx < stops.len() {
                    stops[idx].color
                } else {
                    OklchColor::new(0.85, 0.0, 0.0, 1.0)
                }
            }
            PaintStyle::Pattern { .. } => OklchColor::new(0.85, 0.0, 0.0, 1.0),
        }
    }

    fn push_unique_u32(v: &mut Vec<u32>, id: u32) {
        if !v.contains(&id) {
            v.push(id);
        }
    }

    fn own_layout_offset(layout: LayoutRule) -> Vec3 {
        match layout {
            LayoutRule::Fixed { x, y, depth_z, .. }
            | LayoutRule::StackRow { x, y, depth_z, .. }
            | LayoutRule::StackCol { x, y, depth_z, .. } => Vec3::new(x, y, depth_z),
            LayoutRule::Hug { depth_z, .. } | LayoutRule::Fill { depth_z, .. } => {
                Vec3::new(0.0, 0.0, depth_z)
            }
            LayoutRule::Anchor {
                anchor_x,
                anchor_y,
                offset_x,
                offset_y,
                depth_z,
            } => Vec3::new(anchor_x + offset_x, anchor_y + offset_y, depth_z),
        }
    }

    fn resolve_effective_visible(
        start_idx: usize,
        parent_idx: &[Option<usize>],
        own_visible: &[bool],
        cache: &mut [Option<bool>],
        visiting: &mut [bool],
    ) -> bool {
        if let Some(v) = cache[start_idx] {
            return v;
        }
        let mut chain: Vec<usize> = Vec::new();
        let mut cur = start_idx;
        let result = loop {
            if let Some(v) = cache[cur] {
                break v;
            }
            if visiting[cur] {
                break false;
            }
            if !own_visible[cur] {
                cache[cur] = Some(false);
                break false;
            }
            visiting[cur] = true;
            chain.push(cur);
            if let Some(p_idx) = parent_idx[cur] {
                cur = p_idx;
            } else {
                break true;
            }
        };
        for idx in chain {
            visiting[idx] = false;
            cache[idx] = Some(result);
        }
        result
    }

    fn resolve_node_layout(
        start_idx: usize,
        nodes: &[ScreenNode],
        parent_idx: &[Option<usize>],
        stack_steps: &[Vec3],
        cache: &mut [Option<Vec3>],
    ) -> Vec3 {
        if let Some(v) = cache[start_idx] {
            return v;
        }
        let mut chain: Vec<usize> = Vec::new();
        let mut cur = start_idx;
        let mut base = Vec3::ZERO;
        while chain.len() <= nodes.len() {
            if let Some(v) = cache[cur] {
                base = v;
                break;
            }
            chain.push(cur);
            if let Some(p_idx) = parent_idx[cur] {
                cur = p_idx;
            } else {
                break;
            }
        }
        for &idx in chain.iter().rev() {
            let own = own_layout_offset(nodes[idx].layout) + stack_steps[idx];
            base = base + own;
            cache[idx] = Some(base);
        }
        cache[start_idx].unwrap_or(Vec3::ZERO)
    }

    /// Statelessly projects an immutable `&VuxScreenGraph` onto any `RuntimeTarget` at `(time_s, state_id)`.
    pub fn project_screen(
        graph: &VuxScreenGraph,
        target: RuntimeTarget,
        time_s: f64,
        state_id: u8,
    ) -> Result<ProjectionResult, VuxError> {
        require_finite(time_s)?;
        graph.validate()?;
        let sor_sha256 = graph.sha256()?;

        let (viewport, camera) = resolve_target_viewport_and_camera(graph, target);
        let state_def = graph.state_machine.states.iter().find(|s| s.id == state_id);

        let mut primitives: Vec<RenderPrimitive> = Vec::with_capacity(graph.nodes.len() + 4);
        let mut positioned_glyphs: Vec<PositionedGlyph> = Vec::new();
        let mut glyph_runs: Vec<GlyphRunSpan> = Vec::new();
        let mut shape_diags: Vec<VuxDiagnostic> = Vec::new();

        let mut aria_nodes: Vec<ScreenAriaNode> = Vec::with_capacity(graph.nodes.len());
        let mut root_indices: Vec<u32> = Vec::new();
        let mut focus_candidates: Vec<(i32, usize, u32)> = Vec::new();

        let mut min_wcag_contrast = 21.0_f64;
        let mut wcag_aa_failures: u16 = 0;
        let mut wcag_warnings: Vec<u32> = Vec::new();
        let mut smin_samples: Vec<f64> = Vec::new();
        let mut morph_samples: Vec<f64> = Vec::new();

        let mut next_prim_id: u32 = 1;

        // Precompute own visibility and state overrides, then propagate ancestor visibility
        // across parent chains (order-independent) before stack cursor and layout resolution.
        let mut own_visible_flags: Vec<bool> = Vec::with_capacity(graph.nodes.len());
        let mut state_offsets: Vec<Vec3> = Vec::with_capacity(graph.nodes.len());
        let mut state_fill_overrides: Vec<Option<OklchColor>> =
            Vec::with_capacity(graph.nodes.len());
        let mut state_text_overrides: Vec<Option<OklchColor>> =
            Vec::with_capacity(graph.nodes.len());
        let mut state_scales: Vec<f64> = Vec::with_capacity(graph.nodes.len());

        for node in &graph.nodes {
            let mut visible = node
                .visible_in_states
                .as_ref()
                .is_none_or(|vs| vs.contains(&state_id));
            let mut state_offset = Vec3::ZERO;
            let mut state_fill_override: Option<OklchColor> = None;
            let mut state_text_override: Option<OklchColor> = None;
            let mut state_scale = 1.0_f64;

            if let Some(st) = state_def {
                for ov in &st.overrides {
                    if ov.node_id == node.id {
                        if let Some(vis) = ov.visible {
                            visible = vis;
                        }
                        if let Some(off) = ov.offset {
                            state_offset = off;
                        }
                        if ov.fill_color.is_some() {
                            state_fill_override = ov.fill_color;
                        }
                        if ov.text_color.is_some() {
                            state_text_override = ov.text_color;
                        }
                        if let Some(sc) = ov.scale {
                            state_scale = sc;
                        }
                    }
                }
            }
            own_visible_flags.push(visible);
            state_offsets.push(state_offset);
            state_fill_overrides.push(state_fill_override);
            state_text_overrides.push(state_text_override);
            state_scales.push(state_scale);
        }

        let id_to_idx: alloc::collections::BTreeMap<u32, usize> = graph
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id, i))
            .collect();
        let parent_idx: Vec<Option<usize>> = graph
            .nodes
            .iter()
            .map(|n| n.parent.and_then(|pid| id_to_idx.get(&pid).copied()))
            .collect();

        let mut visible_cache: Vec<Option<bool>> = vec![None; graph.nodes.len()];
        let mut visible_visiting: Vec<bool> = vec![false; graph.nodes.len()];
        let mut visible_flags: Vec<bool> = Vec::with_capacity(graph.nodes.len());
        for i in 0..graph.nodes.len() {
            visible_flags.push(resolve_effective_visible(
                i,
                &parent_idx,
                &own_visible_flags,
                &mut visible_cache,
                &mut visible_visiting,
            ));
        }

        let mut stack_steps: Vec<Vec3> = vec![Vec3::ZERO; graph.nodes.len()];
        let mut child_cursor: alloc::collections::BTreeMap<u32, f64> =
            alloc::collections::BTreeMap::new();
        for (node_idx, node) in graph.nodes.iter().enumerate() {
            if visible_flags[node_idx]
                && let Some(pid) = node.parent
                && let Some(p_i) = parent_idx[node_idx]
            {
                let pnode = &graph.nodes[p_i];
                stack_steps[node_idx] = match pnode.layout {
                    LayoutRule::StackRow { gap, align_y, .. } => {
                        let entry = child_cursor.entry(pid).or_insert(0.0);
                        let off = *entry;
                        *entry += 4.0 + gap;
                        Vec3::new(off, align_y, 0.0)
                    }
                    LayoutRule::StackCol { gap, align_x, .. } => {
                        let entry = child_cursor.entry(pid).or_insert(0.0);
                        let off = *entry;
                        *entry -= 3.0 + gap;
                        Vec3::new(align_x, off, 0.0)
                    }
                    _ => Vec3::ZERO,
                };
            }
        }

        let mut layout_cache: Vec<Option<Vec3>> = vec![None; graph.nodes.len()];
        for i in 0..graph.nodes.len() {
            let _ = resolve_node_layout(
                i,
                &graph.nodes,
                &parent_idx,
                &stack_steps,
                &mut layout_cache,
            );
        }

        // Precompute visible node centers for smin_cubic_f64 evaluation.
        let mut prev_sphere_sample: Option<(Vec3, f64)> = None;

        for (node_idx, node) in graph.nodes.iter().enumerate() {
            if !visible_flags[node_idx] {
                continue;
            }
            let state_offset = state_offsets[node_idx];
            let state_fill_override = state_fill_overrides[node_idx];
            let state_text_override = state_text_overrides[node_idx];
            let state_scale = state_scales[node_idx];

            // Evaluate KeyframeTrack channels for this node at `time_s`.
            let mut kf_offset = Vec3::ZERO;
            let mut kf_scale = 1.0_f64;
            let mut kf_opacity: Option<f64> = None;
            let mut kf_hue_delta = 0.0_f64;
            let mut kf_morph_alpha = 0.0_f64;
            let mut kf_weight: Option<u16> = None;

            for track in &graph.keyframes {
                if track.node_id != node.id {
                    continue;
                }
                if let Some(val) = track.evaluate(time_s)? {
                    match track.channel {
                        KeyframeChannel::TranslateX => kf_offset.x += val,
                        KeyframeChannel::TranslateY => kf_offset.y += val,
                        KeyframeChannel::TranslateZ => kf_offset.z += val,
                        KeyframeChannel::ScaleUniform => kf_scale *= val.max(0.05),
                        KeyframeChannel::Opacity => kf_opacity = Some(val.clamp(0.0, 1.0)),
                        KeyframeChannel::HueRad => kf_hue_delta += val,
                        KeyframeChannel::MorphAlpha => kf_morph_alpha = val.clamp(0.0, 1.0),
                        KeyframeChannel::FontWeight => {
                            kf_weight = Some(round_ties_even_f64(val).clamp(100.0, 900.0) as u16)
                        }
                    }
                }
            }

            // Inherit resolved parent-child layout offset cleanly.
            let layout_offset = layout_cache[node_idx].unwrap_or(Vec3::ZERO);

            // Evaluate SpringBinding at `time_s` (active for GamingHud & Cinematic, or at t>0).
            let spring_offset = if let Some(sp) = node.spring {
                let eval_t = if target == RuntimeTarget::AppUi && time_s == 0.0 {
                    0.0
                } else {
                    time_s.max(0.0)
                };
                spring_eval_f64(&sp.params, &sp.initial, eval_t)?.pos
            } else {
                Vec3::ZERO
            };

            // Evaluate OT centroid morph if configured.
            let mut morph_delta = Vec3::ZERO;
            if let Some(target_c) = node.morph_target_center
                && let Some(PrimitiveGeom::Sphere { center, radius }) = node.geom
            {
                let alpha = if target == RuntimeTarget::Cinematic {
                    kf_morph_alpha
                } else {
                    0.0
                };
                let probe = center.lerp(target_c, alpha);
                let d_morph = ot_centroid_morph_sdf(
                    probe,
                    center,
                    target_c,
                    alpha,
                    |p| sdf_sphere_f64(p - center, radius),
                    |p| sdf_sphere_f64(p - target_c, radius * 0.85),
                )?;
                morph_samples.push(d_morph);
                morph_delta = (target_c - center) * alpha;
            }

            // Evaluate smooth-min fusion sample if smin_k is attached.
            if let Some(k) = node.smin_k
                && let Some(gm) = node.geom
            {
                let c = geom_center(&gm);
                let r = match gm {
                    PrimitiveGeom::Sphere { radius, .. } => radius,
                    _ => 1.0,
                };
                if let Some((prev_c, prev_r)) = prev_sphere_sample {
                    let mid = (c + prev_c) * 0.5;
                    let d1 = sdf_sphere_f64(mid - prev_c, prev_r)?;
                    let d2 = sdf_sphere_f64(mid - c, r)?;
                    smin_samples.push(smin_cubic_f64(d1, d2, k)?);
                }
                prev_sphere_sample = Some((c, r));
            }

            let total_offset =
                layout_offset + state_offset + kf_offset + spring_offset + morph_delta;
            let total_scale = (state_scale * kf_scale).clamp(0.05, 1.95);

            let effective_bg = node
                .parent
                .and_then(|pid| graph.nodes.iter().find(|n| n.id == pid))
                .and_then(|pn| match pn.material.fill {
                    PaintStyle::Solid(c) if c.a > 0.5 => Some(c),
                    _ => None,
                })
                .unwrap_or(graph.background);

            // Emit geometry primitive.
            let mut node_bounds: Option<Aabb3> = None;
            let mut node_contrast: Option<f64> = None;

            if let Some(raw_geom) = node.geom {
                let mut mat = node.material;
                if let Some(fc) = state_fill_override {
                    mat.fill = PaintStyle::Solid(fc);
                }
                if let Some(op) = kf_opacity {
                    if let PaintStyle::Solid(mut c) = mat.fill {
                        c.a = (c.a * op).clamp(0.0, 1.0);
                        mat.fill = PaintStyle::Solid(c);
                    }
                    if let PaintStyle::Solid(mut c) = mat.stroke {
                        c.a = (c.a * op).clamp(0.0, 1.0);
                        mat.stroke = PaintStyle::Solid(c);
                    }
                }
                if kf_hue_delta != 0.0
                    && let PaintStyle::Solid(mut c) = mat.fill
                {
                    c.h += kf_hue_delta;
                    mat.fill = PaintStyle::Solid(c);
                }

                let shifted = translate_geom(raw_geom, total_offset);
                let target_geom = match target {
                    RuntimeTarget::AppUi => flatten_geom_z(shifted, 0.0),
                    RuntimeTarget::PhysicalOled | RuntimeTarget::PhysicalBraille => {
                        let z = shifted.z_center_hint().clamp(-8.0, 8.0);
                        flatten_geom_z(shifted, z)
                    }
                    RuntimeTarget::PhysicalPlotter => {
                        // Preserve Z for Front-to-Back BSP hidden-line occlusion!
                        shifted
                    }
                    RuntimeTarget::GamingHud | RuntimeTarget::Cinematic => shifted,
                };

                // Apply scale carefully keeping linear matrix entries inside [-2, 2) for Q30 safety.
                let mut xf = node.transform;
                if (total_scale - 1.0).abs() > 1.0e-9 {
                    let sxf = Transform3D::scaling(vec3_splat(total_scale))?;
                    xf = xf.mul_mat(&sxf);
                }
                let local_aabb = compute_primitive_aabb(target_geom, &graph.contour_segs);
                let aabb = if xf == Transform3D::IDENTITY {
                    local_aabb
                } else {
                    let corners = [
                        Vec3::new(local_aabb.min.x, local_aabb.min.y, local_aabb.min.z),
                        Vec3::new(local_aabb.max.x, local_aabb.min.y, local_aabb.min.z),
                        Vec3::new(local_aabb.min.x, local_aabb.max.y, local_aabb.min.z),
                        Vec3::new(local_aabb.max.x, local_aabb.max.y, local_aabb.min.z),
                        Vec3::new(local_aabb.min.x, local_aabb.min.y, local_aabb.max.z),
                        Vec3::new(local_aabb.max.x, local_aabb.min.y, local_aabb.max.z),
                        Vec3::new(local_aabb.min.x, local_aabb.max.y, local_aabb.max.z),
                        Vec3::new(local_aabb.max.x, local_aabb.max.y, local_aabb.max.z),
                    ];
                    let mut mn = xf.transform_point(corners[0]);
                    let mut mx = mn;
                    for &c in &corners[1..] {
                        let tp = xf.transform_point(c);
                        mn = mn.min(tp);
                        mx = mx.max(tp);
                    }
                    Aabb3 { min: mn, max: mx }
                };
                node_bounds = Some(aabb);

                // WCAG 2.1 SC 1.4.11 non-text contrast check for focusable/interactive geometry:
                // either visible fill OR visible border/stroke must contrast >= 3.0:1 against background.
                let fg_col = resolve_paint_solid_color(mat.fill, &graph.gradient_stops);
                let stroke_col = resolve_paint_solid_color(mat.stroke, &graph.gradient_stops);
                let fill_ratio = if fg_col.a >= 0.25 {
                    wcag_contrast_ratio(fg_col, effective_bg)?
                } else {
                    0.0
                };
                let stroke_ratio = if mat.stroke_width > 0.0 && stroke_col.a >= 0.25 {
                    wcag_contrast_ratio(stroke_col, effective_bg)?
                } else {
                    0.0
                };
                let ratio = if fill_ratio >= stroke_ratio {
                    if fill_ratio > 0.0 {
                        fill_ratio
                    } else {
                        wcag_contrast_ratio(stroke_col, effective_bg)?
                    }
                } else {
                    stroke_ratio
                };
                node_contrast = Some(ratio);
                if ratio < min_wcag_contrast {
                    min_wcag_contrast = ratio;
                }
                if node.focusable && ratio < 3.0 {
                    wcag_aa_failures = wcag_aa_failures.saturating_add(1);
                    push_unique_u32(&mut wcag_warnings, node.id);
                }

                primitives.push(RenderPrimitive {
                    id: next_prim_id,
                    dom_node_id: node.id,
                    geom: target_geom,
                    transform: xf,
                    aabb,
                    material: mat,
                    portal_id: 0,
                });
                next_prim_id = next_prim_id.saturating_add(1);

                // For GamingHud / Cinematic nodes with VectorFieldSpec, emit RK4 streamline curve!
                if matches!(target, RuntimeTarget::GamingHud | RuntimeTarget::Cinematic)
                    && let Some(fld) = node.field
                {
                    let seed = geom_center(&target_geom) + Vec3::new(0.8, 0.4, 0.0);
                    if let Some((bez, _)) = fld.rk4_step(seed, 1.2, 0.05)? {
                        let b_aabb = compute_primitive_aabb(
                            PrimitiveGeom::CubicBezier(bez),
                            &graph.contour_segs,
                        );
                        primitives.push(RenderPrimitive {
                            id: next_prim_id,
                            dom_node_id: node.id,
                            geom: PrimitiveGeom::CubicBezier(bez),
                            transform: Transform3D::IDENTITY,
                            aabb: b_aabb,
                            material: MaterialStyle {
                                fill: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
                                stroke: mat.stroke,
                                stroke_width: mat.stroke_width.max(0.25),
                                bevel_radius: 0.0,
                                sdf_feather: 0.05,
                                clip_id: None,
                                mask_id: None,
                                opaque: false,
                                zero_thickness_cull: false,
                            },
                            portal_id: 0,
                        });
                        next_prim_id = next_prim_id.saturating_add(1);
                    }
                }
            }

            // Emit text run (`vux_font::GlyphRunSpan`).
            if let Some(ref txt) = node.text {
                let mut style = txt.style;
                if let Some(w) = kf_weight {
                    style.weight = w;
                }
                style.mode = match target {
                    RuntimeTarget::PhysicalOled
                    | RuntimeTarget::PhysicalBraille
                    | RuntimeTarget::PhysicalPlotter => FontMode::Mode1MinkowskiStroke,
                    RuntimeTarget::AppUi | RuntimeTarget::GamingHud | RuntimeTarget::Cinematic => {
                        match style.mode {
                            FontMode::Mode2MultiMasterClosed => preferred_high_res_font_mode(),
                            FontMode::Mode1MinkowskiStroke => FontMode::Mode1MinkowskiStroke,
                        }
                    }
                };
                if target == RuntimeTarget::AppUi {
                    style.extrude_depth = 0.0;
                }

                let mut text_color = state_text_override.unwrap_or(txt.color);
                if let Some(op) = kf_opacity {
                    text_color.a = (text_color.a * op).clamp(0.0, 1.0);
                }

                let effective_node_fill = state_fill_override
                    .map(PaintStyle::Solid)
                    .unwrap_or(node.material.fill);
                let text_bg = node
                    .geom
                    .map(|_| resolve_paint_solid_color(effective_node_fill, &graph.gradient_stops))
                    .filter(|c| c.a > 0.5)
                    .unwrap_or(effective_bg);

                let ratio = wcag_contrast_ratio(text_color, text_bg)?;
                node_contrast = Some(ratio);
                if ratio < min_wcag_contrast {
                    min_wcag_contrast = ratio;
                }
                let aa_floor = if style.size_em >= 3.0 { 3.0 } else { 4.5 };
                if ratio < aa_floor {
                    wcag_aa_failures = wcag_aa_failures.saturating_add(1);
                    push_unique_u32(&mut wcag_warnings, node.id);
                }

                let (start, len) =
                    shape_text_run(&txt.content, &style, &mut positioned_glyphs, &mut shape_diags)?;
                let mut pos = total_offset + txt.offset;
                if target == RuntimeTarget::AppUi {
                    pos.z = 0.0;
                }
                let run_xf = Transform3D::translation(pos)?;
                if node_bounds.is_none() {
                    let w_est = (len as f64) * style.size_em * 0.6;
                    node_bounds = Some(Aabb3 {
                        min: pos,
                        max: pos + Vec3::new(w_est.max(0.1), style.size_em, 0.05),
                    });
                }
                glyph_runs.push(GlyphRunSpan {
                    start,
                    len,
                    style,
                    transform: run_xf,
                    color: text_color,
                    dom_node_id: node.id,
                });
            }

            let aria_bounds = node_bounds.unwrap_or(Aabb3 {
                min: total_offset,
                max: total_offset + Vec3::new(0.1, 0.1, 0.1),
            });
            let aria_idx = aria_nodes.len() as u32;
            if node.parent.is_none() {
                root_indices.push(aria_idx);
            }
            if node.focusable {
                let order_key = node.tab_index.unwrap_or(i32::MAX / 2);
                focus_candidates.push((order_key, node_idx, node.id));
            }
            aria_nodes.push(ScreenAriaNode {
                dom_node_id: node.id,
                role: if node.role.is_empty() {
                    "region".to_string()
                } else {
                    node.role.clone()
                },
                name: if node.aria_label.is_empty() {
                    node.name.clone()
                } else {
                    node.aria_label.clone()
                },
                value: node
                    .text
                    .as_ref()
                    .map(|t| t.content.clone())
                    .unwrap_or_default(),
                focusable: node.focusable,
                tab_index: node.tab_index,
                bounds_3d: aria_bounds,
                wcag_contrast: node_contrast,
                children: Vec::new(),
            });
        }

        // Wire ARIA children cleanly (only effectively visible nodes exist in `aria_nodes`).
        for (node_idx, node) in graph.nodes.iter().enumerate() {
            if !visible_flags[node_idx] {
                continue;
            }
            if let Some(pid) = node.parent
                && let Some(p_idx) = aria_nodes.iter().position(|a| a.dom_node_id == pid)
                && let Some(c_idx) = aria_nodes.iter().position(|a| a.dom_node_id == node.id)
            {
                aria_nodes[p_idx].children.push(c_idx as u32);
            }
        }

        focus_candidates.sort_by_key(|k| (k.0, k.1));
        let focus_order: Vec<u32> = focus_candidates.into_iter().map(|(_, _, id)| id).collect();

        let aria_tree = ScreenAriaTree {
            schema_version: SCREEN_ARIA_SCHEMA_VERSION,
            nodes: aria_nodes,
            root_indices,
            focus_order: focus_order.clone(),
        };

        // Build Tier 2 Z-buffer-free RenderBsp3D.
        let bsp = if primitives.is_empty() {
            None
        } else {
            Some(RenderBsp3D::build_static(&primitives, 2.5)?)
        };
        let bsp_max_depth = bsp.as_ref().map_or(0, |b| b.max_depth);
        let bsp_depth_ok = usize::from(bsp_max_depth) <= MAX_RENDER_BSP_DEPTH;

        // Check D_Q = [-128, 128] across primitives, camera, and glyphs.
        let mut out_of_dq_nodes: Vec<u32> = Vec::new();
        for prim in &primitives {
            if quantize_primitive_to_q16(prim).is_err() {
                push_unique_u32(&mut out_of_dq_nodes, prim.dom_node_id);
            }
        }
        let cam_in_dq = (-128.0..=128.0).contains(&camera.eye.x)
            && (-128.0..=128.0).contains(&camera.eye.y)
            && (-128.0..=128.0).contains(&camera.eye.z);
        if !cam_in_dq {
            push_unique_u32(&mut out_of_dq_nodes, 0);
        }
        for run in &glyph_runs {
            let s = run.start as usize;
            let e = s.saturating_add(run.len as usize).min(positioned_glyphs.len());
            for g in &positioned_glyphs[s..e] {
                let p = run
                    .transform
                    .transform_point(Vec3::new(g.pen_x, g.pen_y, g.pen_z));
                if !(-128.0..=128.0).contains(&p.x)
                    || !(-128.0..=128.0).contains(&p.y)
                    || !(-128.0..=128.0).contains(&p.z)
                {
                    push_unique_u32(&mut out_of_dq_nodes, run.dom_node_id);
                }
            }
        }
        let dq_in_bounds = out_of_dq_nodes.is_empty();

        // Check Theorem 3.2 Nyquist 5x7 legibility across all shaped glyphs.
        let rig = CameraRig::from_camera(camera, viewport)?;
        let (glyph_grid_w, glyph_grid_h) = match target {
            RuntimeTarget::PhysicalBraille => {
                ((viewport.width as f64) * 2.0, (viewport.height as f64) * 4.0)
            }
            _ => (viewport.width as f64, viewport.height as f64),
        };
        let scale_y_grid = glyph_grid_h / rig.height;
        let mut nyquist_worst = NyquistStatus::FullAsciiLegible;
        let mut nyquist_warnings: u16 = 0;

        for run in &glyph_runs {
            let s = run.start as usize;
            let e = s.saturating_add(run.len as usize).min(positioned_glyphs.len());
            for g in &positioned_glyphs[s..e] {
                if g.is_combining {
                    continue;
                }
                let p_base = run
                    .transform
                    .transform_point(Vec3::new(g.pen_x, g.pen_y, g.pen_z));
                let p_top = run
                    .transform
                    .transform_point(Vec3::new(g.pen_x, g.pen_y + g.scale, g.pen_z));
                let status = if let (Some((sb, _)), Some((st, _))) =
                    (rig.project_world(p_base), rig.project_world(p_top))
                {
                    let h_px_f = ((sb.y - st.y) * scale_y_grid).abs();
                    let w_px_f = h_px_f * 0.71;
                    let h_px = round_ties_even_f64(h_px_f).clamp(0.0, 65_535.0) as u16;
                    let w_px = round_ties_even_f64(w_px_f).clamp(0.0, 65_535.0) as u16;
                    check_nyquist_legibility_px(w_px, h_px)
                } else {
                    NyquistStatus::SymbolicBrailleFallback
                };
                if nyquist_rank(status) > nyquist_rank(nyquist_worst) {
                    nyquist_worst = status;
                }
                if status != NyquistStatus::FullAsciiLegible {
                    nyquist_warnings = nyquist_warnings.saturating_add(1);
                }
            }
        }

        // Check Braille 8,192 B cap.
        let (b_cols, b_rows) = if target == RuntimeTarget::PhysicalBraille {
            (viewport.width, viewport.height)
        } else {
            (80, 24)
        };
        let braille_bytes = BrailleTtyBackend::mono().min_bytes(b_cols, b_rows)?;
        let braille_within_cap = braille_bytes <= BRAILLE_MAX_FRAME_BYTES;

        // Quantize to Class 0/1A Q16.16 if D_Q holds cleanly (never panic on OOB).
        let q16_input = if dq_in_bounds {
            let tmp_input = RenderInput {
                primitives: &primitives,
                positioned_glyphs: &positioned_glyphs,
                glyph_runs: &glyph_runs,
                gradient_stops: &graph.gradient_stops,
                contour_segs: &graph.contour_segs,
                pattern_prims: &[],
                clip_contours: &[],
                dynamic_slabs: &[],
                portals: &[],
                camera,
                viewport,
                background: graph.background,
                bsp: bsp.as_ref(),
                time_sec: time_s,
            };
            let q_res = match target {
                RuntimeTarget::PhysicalBraille => {
                    quantize_scene_to_q16_with_glyph_grid(&tmp_input, glyph_grid_w, glyph_grid_h)
                }
                _ => quantize_scene_to_q16(&tmp_input),
            };
            q_res.ok()
        } else {
            None
        };

        let diagnostics = TargetDiagnostics {
            dq_in_bounds,
            out_of_dq_nodes,
            nyquist_worst,
            nyquist_warnings,
            braille_estimated_bytes: braille_bytes.min(u32::MAX as usize) as u32,
            braille_within_cap,
            min_wcag_contrast,
            wcag_aa_failures,
            wcag_warnings,
            bsp_max_depth,
            bsp_depth_ok,
            smin_samples,
            morph_samples,
        };

        // Compute deterministic projection SHA-256 over the full projected output content.
        let mut digest_buf = String::with_capacity(4096);
        let _ = write!(
            digest_buf,
            "{}|{}|{}|{}|{}|{}|{}|{}|",
            target.as_str(),
            norm_zero(time_s),
            state_id,
            viewport.width,
            viewport.height,
            norm_zero(viewport.dpi_scale),
            viewport.bit_depth,
            camera.orthographic,
        );
        push_json_vec3(&mut digest_buf, camera.eye)?;
        push_json_vec3(&mut digest_buf, camera.target)?;
        push_json_vec3(&mut digest_buf, camera.up)?;
        push_json_f64(&mut digest_buf, camera.fov_y_rad)?;
        digest_buf.push('|');
        push_json_f64(&mut digest_buf, camera.z_near)?;
        digest_buf.push('|');
        push_json_f64(&mut digest_buf, camera.z_far)?;
        digest_buf.push('|');
        push_json_f64(&mut digest_buf, camera.zoom)?;
        digest_buf.push('|');
        push_json_oklch(&mut digest_buf, graph.background)?;
        digest_buf.push('|');
        for s in &sor_sha256 {
            let _ = write!(digest_buf, "{s:02x}");
        }
        let _ = write!(digest_buf, "|P[{}]:", primitives.len());
        for prim in &primitives {
            let _ = write!(
                digest_buf,
                "({},{},{},",
                prim.id, prim.dom_node_id, prim.portal_id
            );
            push_json_geom(&mut digest_buf, &prim.geom)?;
            digest_buf.push(',');
            push_json_transform(&mut digest_buf, &prim.transform)?;
            digest_buf.push(',');
            push_json_vec3(&mut digest_buf, prim.aabb.min)?;
            digest_buf.push(',');
            push_json_vec3(&mut digest_buf, prim.aabb.max)?;
            digest_buf.push(',');
            push_json_material(&mut digest_buf, &prim.material)?;
            digest_buf.push(')');
        }
        let _ = write!(digest_buf, "|R[{}]:", glyph_runs.len());
        for run in &glyph_runs {
            let _ = write!(
                digest_buf,
                "({},{},{},{},{},{},",
                run.dom_node_id,
                run.start,
                run.len,
                run.style.weight,
                font_mode_str(run.style.mode),
                text_dir_str(run.style.direction),
            );
            push_json_f64(&mut digest_buf, run.style.size_em)?;
            digest_buf.push(',');
            push_json_f64(&mut digest_buf, run.style.slant_rad)?;
            digest_buf.push(',');
            push_json_f64(&mut digest_buf, run.style.extrude_depth)?;
            digest_buf.push(',');
            push_json_f64(&mut digest_buf, run.style.tracking)?;
            digest_buf.push(',');
            push_json_oklch(&mut digest_buf, run.color)?;
            digest_buf.push(',');
            push_json_transform(&mut digest_buf, &run.transform)?;
            digest_buf.push(')');
        }
        let _ = write!(digest_buf, "|G[{}]:", positioned_glyphs.len());
        for g in &positioned_glyphs {
            let _ = write!(
                digest_buf,
                "({},{},{},{},",
                g.codepoint, g.glyph_idx, g.weight, g.is_combining
            );
            push_json_f64(&mut digest_buf, g.pen_x)?;
            digest_buf.push(',');
            push_json_f64(&mut digest_buf, g.pen_y)?;
            digest_buf.push(',');
            push_json_f64(&mut digest_buf, g.pen_z)?;
            digest_buf.push(',');
            push_json_f64(&mut digest_buf, g.scale)?;
            digest_buf.push(',');
            push_json_f64(&mut digest_buf, g.slant_rad)?;
            digest_buf.push(')');
        }
        digest_buf.push_str("|ARIA:");
        digest_buf.push_str(&aria_tree.to_json()?);
        let _ = write!(
            digest_buf,
            "|DIAG:{},{:?},{},{},{},{},{},{},{}|",
            diagnostics.dq_in_bounds,
            diagnostics.out_of_dq_nodes,
            nyquist_rank(diagnostics.nyquist_worst),
            diagnostics.nyquist_warnings,
            diagnostics.braille_estimated_bytes,
            diagnostics.braille_within_cap,
            diagnostics.wcag_aa_failures,
            diagnostics.bsp_max_depth,
            diagnostics.bsp_depth_ok,
        );
        push_json_f64(&mut digest_buf, diagnostics.min_wcag_contrast)?;
        let _ = write!(digest_buf, ",{:?},[", diagnostics.wcag_warnings);
        for (i, v) in diagnostics.smin_samples.iter().enumerate() {
            if i > 0 {
                digest_buf.push(',');
            }
            push_json_f64(&mut digest_buf, *v)?;
        }
        digest_buf.push_str("],[");
        for (i, v) in diagnostics.morph_samples.iter().enumerate() {
            if i > 0 {
                digest_buf.push(',');
            }
            push_json_f64(&mut digest_buf, *v)?;
        }
        digest_buf.push(']');
        if let Some(ref b) = bsp {
            let _ = write!(
                digest_buf,
                "|BSP:{},{},{},{}",
                b.nodes.len(),
                b.coplanar_prim_refs.len(),
                b.root,
                b.max_depth
            );
        }
        let projection_sha256 = sha256(digest_buf.as_bytes());

        Ok(ProjectionResult {
            target,
            time_s,
            state_id,
            primitives,
            positioned_glyphs,
            glyph_runs,
            gradient_stops: graph.gradient_stops.clone(),
            contour_segs: graph.contour_segs.clone(),
            camera,
            viewport,
            background: graph.background,
            bsp,
            q16_input,
            aria_tree,
            focus_order,
            diagnostics,
            sor_sha256,
            projection_sha256,
        })
    }

    // Helper trait to inspect approximate Z center on PrimitiveGeom cleanly.
    trait GeomZHint {
        fn z_center_hint(&self) -> f64;
    }

    impl GeomZHint for PrimitiveGeom {
        fn z_center_hint(&self) -> f64 {
            geom_center(self).z
        }
    }

    // ------------------------------------------------------------------------
    // 4 Emblematic Runnable Presets
    // ------------------------------------------------------------------------

    #[inline]
    fn canonical_camera(orthographic: bool) -> Camera3D {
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
            bevel_radius: 0.1,
            sdf_feather: 0.05,
            clip_id: None,
            mask_id: None,
            opaque,
            zero_thickness_cull: false,
        }
    }

    /// Preset 1: Parametric Application UI Inspector (`AppUi` flagship, cross-projectable).
    pub fn preset_app_inspector() -> VuxScreenGraph {
        let bg = OklchColor::new(0.10, 0.02, 4.3, 1.0);
        let panel_bg = OklchColor::new(0.86, 0.02, 4.35, 1.0);
        let card_bg = OklchColor::new(0.88, 0.02, 4.35, 1.0);
        let accent = OklchColor::new(0.32, 0.14, 4.4, 1.0);
        let btn_bg = OklchColor::new(0.74, 0.14, 3.6, 1.0);
        let text_ink = OklchColor::new(0.12, 0.02, 4.3, 1.0);

        let mut g = VuxScreenGraph {
            schema_version: SCREEN_SOR_SCHEMA_VERSION,
            id: "preset_app_inspector".to_string(),
            title: "VUX Parametric Inspector".to_string(),
            mode_hint: BuilderMode::Craft,
            camera: canonical_camera(true),
            background: bg,
            design_viewport: Viewport::new(1280, 720, 1.0, 8),
            nodes: vec![
                ScreenNode {
                    id: 1,
                    name: "header_bar".to_string(),
                    role: "banner".to_string(),
                    aria_label: "VectorUX Inspector Header".to_string(),
                    focusable: false,
                    tab_index: None,
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 0.0,
                        y: 12.0,
                        w: 44.0,
                        h: 5.0,
                        depth_z: 0.0,
                    },
                    geom: Some(PrimitiveGeom::ExtrudedRoundedRect {
                        center: Vec3::ZERO,
                        half_extents_xy: [22.0, 2.5],
                        corner_radius: 0.8,
                        half_depth_z: 0.25,
                        bevel_radius: 0.1,
                    }),
                    material: solid_mat(panel_bg, accent, 0.3, true),
                    transform: Transform3D::IDENTITY,
                    text: Some(ScreenTextSpec {
                        content: "VUX INSPECTOR".to_string(),
                        style: FontStyle {
                            size_em: 2.4,
                            weight: 700,
                            mode: preferred_high_res_font_mode(),
                            ..FontStyle::default()
                        },
                        color: text_ink,
                        offset: Vec3::new(-18.0, -0.8, 0.35),
                    }),
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 2,
                    name: "sidebar_tree".to_string(),
                    role: "navigation".to_string(),
                    aria_label: "Scene Hierarchy Tree".to_string(),
                    focusable: true,
                    tab_index: Some(1),
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: -14.0,
                        y: -2.0,
                        w: 14.0,
                        h: 18.0,
                        depth_z: 0.2,
                    },
                    geom: Some(PrimitiveGeom::ExtrudedRoundedRect {
                        center: Vec3::ZERO,
                        half_extents_xy: [7.0, 9.0],
                        corner_radius: 0.9,
                        half_depth_z: 0.25,
                        bevel_radius: 0.1,
                    }),
                    material: solid_mat(panel_bg, accent, 0.25, true),
                    transform: Transform3D::IDENTITY,
                    text: Some(ScreenTextSpec {
                        content: "TREE".to_string(),
                        style: FontStyle {
                            size_em: 2.0,
                            weight: 600,
                            mode: preferred_high_res_font_mode(),
                            ..FontStyle::default()
                        },
                        color: text_ink,
                        offset: Vec3::new(-4.5, 5.5, 0.35),
                    }),
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 3,
                    name: "property_card".to_string(),
                    role: "region".to_string(),
                    aria_label: "OKLCH Property Inspector".to_string(),
                    focusable: true,
                    tab_index: Some(2),
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 8.0,
                        y: 0.0,
                        w: 24.0,
                        h: 14.0,
                        depth_z: 0.4,
                    },
                    geom: Some(PrimitiveGeom::ExtrudedRoundedRect {
                        center: Vec3::ZERO,
                        half_extents_xy: [12.0, 7.0],
                        corner_radius: 1.0,
                        half_depth_z: 0.3,
                        bevel_radius: 0.1,
                    }),
                    material: solid_mat(card_bg, accent, 0.3, true),
                    transform: Transform3D::IDENTITY,
                    text: Some(ScreenTextSpec {
                        content: "OKLCH 0.72".to_string(),
                        style: FontStyle {
                            size_em: 2.0,
                            weight: 500,
                            mode: preferred_high_res_font_mode(),
                            ..FontStyle::default()
                        },
                        color: text_ink,
                        offset: Vec3::new(-9.0, 3.0, 0.4),
                    }),
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 4,
                    name: "oklch_swatch".to_string(),
                    role: "img".to_string(),
                    aria_label: "Active OKLCH Color Slice".to_string(),
                    focusable: false,
                    tab_index: None,
                    parent: Some(3),
                    layout: LayoutRule::Fixed {
                        x: 0.0,
                        y: -1.5,
                        w: 8.0,
                        h: 4.0,
                        depth_z: 0.3,
                    },
                    geom: Some(PrimitiveGeom::ColorSlice2D {
                        center: Vec3::ZERO,
                        half_extents: Vec2::new(4.0, 2.0),
                        hue_rad: 3.6,
                    }),
                    material: solid_mat(accent, text_ink, 0.25, true),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 5,
                    name: "apply_btn".to_string(),
                    role: "button".to_string(),
                    aria_label: "Apply Equation Update".to_string(),
                    focusable: true,
                    tab_index: Some(3),
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 8.0,
                        y: -11.0,
                        w: 14.0,
                        h: 4.0,
                        depth_z: 0.6,
                    },
                    geom: Some(PrimitiveGeom::ExtrudedRoundedRect {
                        center: Vec3::ZERO,
                        half_extents_xy: [7.0, 2.0],
                        corner_radius: 0.8,
                        half_depth_z: 0.3,
                        bevel_radius: 0.1,
                    }),
                    material: solid_mat(btn_bg, text_ink, 0.3, true),
                    transform: Transform3D::IDENTITY,
                    text: Some(ScreenTextSpec {
                        content: "APPLY".to_string(),
                        style: FontStyle {
                            size_em: 2.0,
                            weight: 700,
                            mode: preferred_high_res_font_mode(),
                            ..FontStyle::default()
                        },
                        color: text_ink,
                        offset: Vec3::new(-4.5, -0.7, 0.4),
                    }),
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
            ],
            gradient_stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: panel_bg,
                },
                GradientStop {
                    offset: 1.0,
                    color: accent,
                },
            ],
            contour_segs: Vec::new(),
            snap_blocks: vec![
                SnapBlockBinding {
                    id: 1,
                    target_node_id: 3,
                    port: SnapBlockPortKind::ContainerLayout,
                    op: SnapBlockOp::StackColumn(1.5),
                },
                SnapBlockBinding {
                    id: 2,
                    target_node_id: 5,
                    port: SnapBlockPortKind::StateTrigger,
                    op: SnapBlockOp::StateFlip(1),
                },
            ],
            state_machine: StateMachineSpec {
                initial_state: 0,
                states: vec![
                    ScreenStateDef {
                        id: 0,
                        name: "Idle".to_string(),
                        overrides: Vec::new(),
                    },
                    ScreenStateDef {
                        id: 1,
                        name: "Applied".to_string(),
                        overrides: vec![NodeStateOverride {
                            node_id: 5,
                            visible: Some(true),
                            offset: Some(Vec3::new(0.0, 0.5, 0.2)),
                            fill_color: Some(OklchColor::new(0.78, 0.14, 2.7, 1.0)),
                            text_color: Some(text_ink),
                            scale: Some(1.05),
                        }],
                    },
                ],
                transitions: vec![StateTransition {
                    from_state: 0,
                    trigger: "click_apply".to_string(),
                    to_state: 1,
                }],
                vars: vec![ViewModelVar {
                    name: "zoom".to_string(),
                    value: ViewModelValue::Number(1.0),
                }],
            },
            keyframes: Vec::new(),
            conformance_tier: ConformanceTier::Certified,
            bsp_occlusion_bound: None,
        };
        g.assign_default_fractional_orders();
        let _ = g.compile_snap_blocks();
        g
    }

    /// Preset 2: Zero-Z Diegetic 3D Mech HUD (`GamingHud` flagship, cross-projectable).
    pub fn preset_gaming_mech_hud() -> VuxScreenGraph {
        let bg = OklchColor::new(0.10, 0.02, 4.4, 1.0);
        let visor_bg = OklchColor::new(0.28, 0.06, 4.1, 0.22);
        let cyan = OklchColor::new(0.88, 0.14, 3.4, 1.0);
        let amber = OklchColor::new(0.88, 0.15, 1.35, 1.0);

        let mut g = VuxScreenGraph {
            schema_version: SCREEN_SOR_SCHEMA_VERSION,
            id: "preset_gaming_mech_hud".to_string(),
            title: "Zero-Z Mech Visor HUD".to_string(),
            mode_hint: BuilderMode::Engineer,
            camera: canonical_camera(false),
            background: bg,
            design_viewport: Viewport::new(1280, 720, 1.0, 8),
            nodes: vec![
                ScreenNode {
                    id: 1,
                    name: "left_visor_wing".to_string(),
                    role: "status".to_string(),
                    aria_label: "Shield Integrity Readout".to_string(),
                    focusable: true,
                    tab_index: Some(1),
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 0.0,
                        y: 0.0,
                        w: 10.0,
                        h: 14.0,
                        depth_z: -2.0,
                    },
                    geom: Some(PrimitiveGeom::QuadPanel {
                        corners: [
                            Vec3::new(-24.0, -7.0, -2.0),
                            Vec3::new(-12.0, -6.0, 0.0),
                            Vec3::new(-12.0, 6.0, 0.0),
                            Vec3::new(-24.0, 7.0, -2.0),
                        ],
                        corner_radius: 0.6,
                        thickness: 0.4,
                    }),
                    material: solid_mat(visor_bg, cyan, 0.35, true),
                    transform: Transform3D::IDENTITY,
                    text: Some(ScreenTextSpec {
                        content: "SHD 92".to_string(),
                        style: FontStyle {
                            size_em: 2.2,
                            weight: 700,
                            mode: preferred_high_res_font_mode(),
                            ..FontStyle::default()
                        },
                        color: cyan,
                        offset: Vec3::new(-22.0, 0.0, 1.0),
                    }),
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 2,
                    name: "right_visor_wing".to_string(),
                    role: "status".to_string(),
                    aria_label: "Thruster Output Readout".to_string(),
                    focusable: true,
                    tab_index: Some(2),
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 0.0,
                        y: 0.0,
                        w: 10.0,
                        h: 14.0,
                        depth_z: -2.0,
                    },
                    geom: Some(PrimitiveGeom::QuadPanel {
                        corners: [
                            Vec3::new(12.0, -6.0, 0.0),
                            Vec3::new(24.0, -7.0, -2.0),
                            Vec3::new(24.0, 7.0, -2.0),
                            Vec3::new(12.0, 6.0, 0.0),
                        ],
                        corner_radius: 0.6,
                        thickness: 0.4,
                    }),
                    material: solid_mat(visor_bg, amber, 0.35, true),
                    transform: Transform3D::IDENTITY,
                    text: Some(ScreenTextSpec {
                        content: "THR 78".to_string(),
                        style: FontStyle {
                            size_em: 2.2,
                            weight: 700,
                            mode: preferred_high_res_font_mode(),
                            ..FontStyle::default()
                        },
                        color: amber,
                        offset: Vec3::new(13.5, 0.0, 1.0),
                    }),
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 3,
                    name: "targeting_reticle".to_string(),
                    role: "img".to_string(),
                    aria_label: "Primary Lock Reticle".to_string(),
                    focusable: true,
                    tab_index: Some(3),
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 0.0,
                        y: 0.0,
                        w: 11.0,
                        h: 11.0,
                        depth_z: 1.5,
                    },
                    geom: Some(PrimitiveGeom::Torus {
                        center: Vec3::ZERO,
                        normal: Vec3::Z,
                        major_r: 5.5,
                        minor_r: 0.45,
                    }),
                    material: solid_mat(cyan, cyan, 0.4, true),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: Some(SpringBinding::from_preset(
                        SpringPreset::Snappy,
                        SpringState::new(Vec3::new(0.0, 1.2, 0.0), Vec3::new(0.0, -0.5, 0.0)),
                    )),
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 4,
                    name: "radar_core".to_string(),
                    role: "img".to_string(),
                    aria_label: "Ballistic Radar Core".to_string(),
                    focusable: false,
                    tab_index: None,
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 0.0,
                        y: 0.0,
                        w: 3.0,
                        h: 3.0,
                        depth_z: 2.5,
                    },
                    geom: Some(PrimitiveGeom::Sphere {
                        center: Vec3::ZERO,
                        radius: 1.4,
                    }),
                    material: solid_mat(amber, cyan, 0.3, true),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: None,
                    field: Some(VectorFieldSpec::WendlandCursor {
                        center: Vec3::ZERO,
                        radius: 6.0,
                        strength: 2.5,
                    }),
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 5,
                    name: "ballistic_arc".to_string(),
                    role: "presentation".to_string(),
                    aria_label: "Predicted Trajectory Arc".to_string(),
                    focusable: false,
                    tab_index: None,
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 0.0,
                        y: 0.0,
                        w: 24.0,
                        h: 6.0,
                        depth_z: 0.5,
                    },
                    geom: Some(PrimitiveGeom::CubicBezier(CubicBezier3::new(
                        Vec3::new(-12.0, -9.0, 0.0),
                        Vec3::new(-4.0, -3.0, 0.0),
                        Vec3::new(4.0, -3.0, 0.0),
                        Vec3::new(12.0, -9.0, 0.0),
                    ))),
                    material: solid_mat(
                        OklchColor::new(0.0, 0.0, 0.0, 0.0),
                        cyan,
                        0.4,
                        false,
                    ),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
            ],
            gradient_stops: Vec::new(),
            contour_segs: Vec::new(),
            snap_blocks: vec![
                SnapBlockBinding {
                    id: 1,
                    target_node_id: 3,
                    port: SnapBlockPortKind::MotionKinematics,
                    op: SnapBlockOp::BounceSpring(SpringPreset::Bouncy),
                },
                SnapBlockBinding {
                    id: 2,
                    target_node_id: 4,
                    port: SnapBlockPortKind::FieldMotion,
                    op: SnapBlockOp::SwirlField(6.0),
                },
            ],
            state_machine: StateMachineSpec {
                initial_state: 0,
                states: vec![
                    ScreenStateDef {
                        id: 0,
                        name: "Patrol".to_string(),
                        overrides: Vec::new(),
                    },
                    ScreenStateDef {
                        id: 1,
                        name: "TargetLock".to_string(),
                        overrides: vec![NodeStateOverride {
                            node_id: 3,
                            visible: Some(true),
                            offset: Some(Vec3::new(0.0, 0.0, 1.0)),
                            fill_color: Some(amber),
                            text_color: None,
                            scale: Some(0.85),
                        }],
                    },
                ],
                transitions: vec![StateTransition {
                    from_state: 0,
                    trigger: "lock_on".to_string(),
                    to_state: 1,
                }],
                vars: vec![ViewModelVar {
                    name: "shields_pct".to_string(),
                    value: ViewModelValue::Number(92.0),
                }],
            },
            keyframes: Vec::new(),
            conformance_tier: ConformanceTier::Certified,
            bsp_occlusion_bound: None,
        };
        g.assign_default_fractional_orders();
        let _ = g.compile_snap_blocks();
        g
    }

    /// Preset 3: Audio/Parametric Pulse Cinematic Title (`Cinematic` flagship, cross-projectable).
    pub fn preset_cinematic_pulse() -> VuxScreenGraph {
        let bg = OklchColor::new(0.08, 0.01, 4.7, 1.0);
        let mag = OklchColor::new(0.75, 0.20, 5.8, 1.0);
        let gold = OklchColor::new(0.88, 0.16, 1.4, 1.0);
        let title_col = OklchColor::new(0.97, 0.01, 4.5, 1.0);

        let mut g = VuxScreenGraph {
            schema_version: SCREEN_SOR_SCHEMA_VERSION,
            id: "preset_cinematic_pulse".to_string(),
            title: "Vector Pulse Title".to_string(),
            mode_hint: BuilderMode::Play,
            camera: canonical_camera(false),
            background: bg,
            design_viewport: Viewport::new(1280, 720, 1.0, 8),
            nodes: vec![
                ScreenNode {
                    id: 1,
                    name: "pulse_orb_a".to_string(),
                    role: "img".to_string(),
                    aria_label: "Primary Morphing Pulse Orb".to_string(),
                    focusable: true,
                    tab_index: Some(1),
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: -4.5,
                        y: 2.0,
                        w: 8.0,
                        h: 8.0,
                        depth_z: 0.0,
                    },
                    geom: Some(PrimitiveGeom::Sphere {
                        center: Vec3::ZERO,
                        radius: 3.8,
                    }),
                    material: solid_mat(mag, gold, 0.35, true),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: None,
                    field: None,
                    smin_k: Some(2.4),
                    morph_target_center: Some(Vec3::new(0.0, 2.0, 1.0)),
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 2,
                    name: "pulse_orb_b".to_string(),
                    role: "img".to_string(),
                    aria_label: "Secondary Fusion Orb".to_string(),
                    focusable: false,
                    tab_index: None,
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 4.5,
                        y: 2.0,
                        w: 7.0,
                        h: 7.0,
                        depth_z: 0.5,
                    },
                    geom: Some(PrimitiveGeom::Sphere {
                        center: Vec3::ZERO,
                        radius: 3.2,
                    }),
                    material: solid_mat(gold, title_col, 0.3, true),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: None,
                    field: None,
                    smin_k: Some(2.4),
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 3,
                    name: "kinetic_wave".to_string(),
                    role: "presentation".to_string(),
                    aria_label: "Harmonic Ribbon Wave".to_string(),
                    focusable: false,
                    tab_index: None,
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 0.0,
                        y: -3.0,
                        w: 36.0,
                        h: 8.0,
                        depth_z: 1.0,
                    },
                    geom: Some(PrimitiveGeom::CubicBezier(CubicBezier3::new(
                        Vec3::new(-18.0, 0.0, 0.0),
                        Vec3::new(-6.0, 7.0, 0.0),
                        Vec3::new(6.0, -7.0, 0.0),
                        Vec3::new(18.0, 0.0, 0.0),
                    ))),
                    material: solid_mat(
                        OklchColor::new(0.0, 0.0, 0.0, 0.0),
                        gold,
                        0.6,
                        false,
                    ),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: None,
                    field: Some(VectorFieldSpec::LambOseenVortex {
                        center: Vec3::ZERO,
                        axis: Vec3::Z,
                        circulation: 8.0,
                        core_r0: 1.5,
                    }),
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 4,
                    name: "hero_title".to_string(),
                    role: "heading".to_string(),
                    aria_label: "Vector Pulse Title".to_string(),
                    focusable: true,
                    tab_index: Some(2),
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: -14.0,
                        y: -10.5,
                        w: 28.0,
                        h: 4.0,
                        depth_z: 2.0,
                    },
                    geom: None,
                    material: solid_mat(title_col, title_col, 0.25, true),
                    transform: Transform3D::IDENTITY,
                    text: Some(ScreenTextSpec {
                        content: "VECTOR PULSE".to_string(),
                        style: FontStyle {
                            size_em: 2.8,
                            weight: 700,
                            extrude_depth: 0.4,
                            mode: preferred_high_res_font_mode(),
                            ..FontStyle::default()
                        },
                        color: title_col,
                        offset: Vec3::ZERO,
                    }),
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
            ],
            gradient_stops: Vec::new(),
            contour_segs: Vec::new(),
            snap_blocks: vec![
                SnapBlockBinding {
                    id: 1,
                    target_node_id: 1,
                    port: SnapBlockPortKind::GeometryFusion,
                    op: SnapBlockOp::MeltGlue(2.4),
                },
                SnapBlockBinding {
                    id: 2,
                    target_node_id: 3,
                    port: SnapBlockPortKind::FieldMotion,
                    op: SnapBlockOp::SwirlField(8.0),
                },
            ],
            state_machine: StateMachineSpec {
                initial_state: 0,
                states: vec![
                    ScreenStateDef {
                        id: 0,
                        name: "Intro".to_string(),
                        overrides: Vec::new(),
                    },
                    ScreenStateDef {
                        id: 1,
                        name: "Climax".to_string(),
                        overrides: Vec::new(),
                    },
                ],
                transitions: Vec::new(),
                vars: Vec::new(),
            },
            keyframes: vec![
                KeyframeTrack {
                    node_id: 1,
                    channel: KeyframeChannel::MorphAlpha,
                    samples: vec![
                        KeyframeSample {
                            time_s: 0.0,
                            value: 0.0,
                            easing: KeyframeEasing::CubicBezier2D {
                                c1x: 0.42,
                                c1y: 0.0,
                                c2x: 0.58,
                                c2y: 1.0,
                            },
                        },
                        KeyframeSample {
                            time_s: 2.0,
                            value: 1.0,
                            easing: KeyframeEasing::Linear,
                        },
                    ],
                },
                KeyframeTrack {
                    node_id: 1,
                    channel: KeyframeChannel::HueRad,
                    samples: vec![
                        KeyframeSample {
                            time_s: 0.0,
                            value: 0.0,
                            easing: KeyframeEasing::Linear,
                        },
                        KeyframeSample {
                            time_s: 2.0,
                            value: 1.2,
                            easing: KeyframeEasing::Linear,
                        },
                    ],
                },
                KeyframeTrack {
                    node_id: 4,
                    channel: KeyframeChannel::FontWeight,
                    samples: vec![
                        KeyframeSample {
                            time_s: 0.0,
                            value: 300.0,
                            easing: KeyframeEasing::Linear,
                        },
                        KeyframeSample {
                            time_s: 2.0,
                            value: 850.0,
                            easing: KeyframeEasing::Linear,
                        },
                    ],
                },
            ],
            conformance_tier: ConformanceTier::Certified,
            bsp_occlusion_bound: None,
        };
        g.assign_default_fractional_orders();
        let _ = g.compile_snap_blocks();
        g
    }

    /// Preset 4: Triple-Target Physical Instrument Gauge (`PhysicalOled` / `PhysicalBraille` / `PhysicalPlotter`).
    ///
    /// Pre-normalized inside `D_Q = [-60, 60]`, `Mode 1` strokes >= `5x7` px on `128x64` OLED,
    /// `<= 8,192 B` Braille, and opaque FTB Plotter occlusion with zero diagnostic warnings.
    pub fn preset_physical_gauge() -> VuxScreenGraph {
        let bg = OklchColor::new(0.0, 0.0, 0.0, 1.0);
        let white = OklchColor::new(1.0, 0.0, 0.0, 1.0);
        let hub_fill = OklchColor::new(0.90, 0.0, 0.0, 1.0);

        let mut g = VuxScreenGraph {
            schema_version: SCREEN_SOR_SCHEMA_VERSION,
            id: "preset_physical_gauge".to_string(),
            title: "Triple-Target Physical Gauge".to_string(),
            mode_hint: BuilderMode::Engineer,
            camera: canonical_camera(true),
            background: bg,
            design_viewport: Viewport::new(128, 64, 1.0, 1),
            nodes: vec![
                ScreenNode {
                    id: 1,
                    name: "gauge_bezel".to_string(),
                    role: "meter".to_string(),
                    aria_label: "Pressure Gauge Dial".to_string(),
                    focusable: true,
                    tab_index: Some(1),
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: -14.0,
                        y: 0.0,
                        w: 22.0,
                        h: 22.0,
                        depth_z: -0.5,
                    },
                    geom: Some(PrimitiveGeom::Torus {
                        center: Vec3::ZERO,
                        normal: Vec3::Z,
                        major_r: 10.5,
                        minor_r: 0.75,
                    }),
                    material: solid_mat(white, white, 1.0, true),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 2,
                    name: "gauge_arc".to_string(),
                    role: "presentation".to_string(),
                    aria_label: "Gauge Scale Arc".to_string(),
                    focusable: false,
                    tab_index: None,
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: -14.0,
                        y: 0.0,
                        w: 16.0,
                        h: 10.0,
                        depth_z: -0.2,
                    },
                    geom: Some(PrimitiveGeom::RationalArc(RationalConicArc3::new(
                        Vec3::new(-7.5, -2.0, 0.0),
                        Vec3::new(0.0, 9.0, 0.0),
                        Vec3::new(7.5, -2.0, 0.0),
                        1.0,
                        core::f64::consts::FRAC_1_SQRT_2,
                        1.0,
                    ))),
                    material: solid_mat(
                        OklchColor::new(0.0, 0.0, 0.0, 0.0),
                        white,
                        1.0,
                        false,
                    ),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 3,
                    name: "gauge_needle".to_string(),
                    role: "presentation".to_string(),
                    aria_label: "Gauge Indicator Needle".to_string(),
                    focusable: false,
                    tab_index: None,
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: -14.0,
                        y: 0.0,
                        w: 16.0,
                        h: 10.0,
                        depth_z: 0.0,
                    },
                    geom: Some(PrimitiveGeom::Line(Line3::new(
                        Vec3::new(-7.5, -3.5, 0.0),
                        Vec3::new(6.5, 5.5, 0.0),
                    ))),
                    material: solid_mat(
                        OklchColor::new(0.0, 0.0, 0.0, 0.0),
                        white,
                        1.2,
                        false,
                    ),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 4,
                    name: "gauge_hub_occluder".to_string(),
                    role: "img".to_string(),
                    aria_label: "Gauge Center Pivot Hub".to_string(),
                    focusable: false,
                    tab_index: None,
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: -14.0,
                        y: 0.0,
                        w: 6.0,
                        h: 6.0,
                        depth_z: 2.0,
                    },
                    geom: Some(PrimitiveGeom::QuadPanel {
                        corners: [
                            Vec3::new(-2.8, -2.8, 0.0),
                            Vec3::new(2.8, -2.8, 0.0),
                            Vec3::new(2.8, 2.8, 0.0),
                            Vec3::new(-2.8, 2.8, 0.0),
                        ],
                        corner_radius: 0.5,
                        thickness: 0.5,
                    }),
                    material: solid_mat(hub_fill, white, 1.0, true),
                    transform: Transform3D::IDENTITY,
                    text: None,
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 5,
                    name: "readout_value".to_string(),
                    role: "status".to_string(),
                    aria_label: "Numeric Pressure Value".to_string(),
                    focusable: true,
                    tab_index: Some(2),
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 4.0,
                        y: 2.5,
                        w: 18.0,
                        h: 7.0,
                        depth_z: 1.0,
                    },
                    geom: None,
                    material: solid_mat(white, white, 1.0, true),
                    transform: Transform3D::IDENTITY,
                    text: Some(ScreenTextSpec {
                        content: "84%".to_string(),
                        style: FontStyle {
                            size_em: 5.5,
                            weight: 700,
                            mode: FontMode::Mode1MinkowskiStroke,
                            ..FontStyle::default()
                        },
                        color: white,
                        offset: Vec3::ZERO,
                    }),
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
                ScreenNode {
                    id: 6,
                    name: "readout_unit".to_string(),
                    role: "text".to_string(),
                    aria_label: "Unit Label".to_string(),
                    focusable: false,
                    tab_index: None,
                    parent: None,
                    layout: LayoutRule::Fixed {
                        x: 4.0,
                        y: -6.5,
                        w: 16.0,
                        h: 6.0,
                        depth_z: 1.0,
                    },
                    geom: None,
                    material: solid_mat(white, white, 1.0, true),
                    transform: Transform3D::IDENTITY,
                    text: Some(ScreenTextSpec {
                        content: "PSI".to_string(),
                        style: FontStyle {
                            size_em: 5.0,
                            weight: 500,
                            mode: FontMode::Mode1MinkowskiStroke,
                            ..FontStyle::default()
                        },
                        color: white,
                        offset: Vec3::ZERO,
                    }),
                    spring: None,
                    field: None,
                    smin_k: None,
                    morph_target_center: None,
                    visible_in_states: None,
                    source_node_id: None,
                    fractional_order: String::new(),
                },
            ],
            gradient_stops: Vec::new(),
            contour_segs: Vec::new(),
            snap_blocks: Vec::new(),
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
                        name: "Alert".to_string(),
                        overrides: vec![NodeStateOverride {
                            node_id: 3,
                            visible: Some(true),
                            offset: Some(Vec3::new(0.0, 1.0, 0.0)),
                            fill_color: None,
                            text_color: None,
                            scale: Some(1.0),
                        }],
                    },
                ],
                transitions: vec![StateTransition {
                    from_state: 0,
                    trigger: "spike".to_string(),
                    to_state: 1,
                }],
                vars: vec![ViewModelVar {
                    name: "pressure".to_string(),
                    value: ViewModelValue::Number(84.0),
                }],
            },
            keyframes: Vec::new(),
            conformance_tier: ConformanceTier::Certified,
            bsp_occlusion_bound: None,
        };
        g.assign_default_fractional_orders();
        g
    }
}

#[cfg(all(feature = "f64", feature = "alloc"))]
pub use sor_host::*;
