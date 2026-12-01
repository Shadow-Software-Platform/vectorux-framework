//! Pure-Vector Analytical Scene Graph Emitter for `vux-desktop`.
//!
//! Converts `DesktopState` into 100% analytical `RenderPrimitive` + `vux-font` `PositionedGlyph`
//! equations rendered with 0-byte hardware Z-buffer (`z_buffer_bytes == 0`), 0 OS bitmap fonts,
//! and 0 raster assets across `RgbRasterBackend` (Class 1B) and `BrailleTtyBackend` (Class 0).

use vux_font::{FontMode, FontStyle, GlyphRunSpan, PositionedGlyph, TextDirection, shape_text_run};
use vux_math::{
    Aabb3, Camera3D, Line3, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, RenderPrimitive,
    Transform3D, Vec3, Viewport, VuxError, sha256,
};
use vux_render::{
    BrailleTtyBackend, DisplayBackend, RenderInput, RgbRasterBackend, encode_rgba8_png,
};

use crate::wm::{AppKind, DesktopState, WorkspaceId};

/// Rendered desktop frame with deterministic SHA-256 verification digest.
#[derive(Debug, Clone)]
pub struct DesktopFrame {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    pub sha256: [u8; 32],
    pub primitives_drawn: u32,
    pub glyphs_drawn: u32,
    pub z_buffer_bytes: usize,
}

impl DesktopFrame {
    /// Returns lowercase hex SHA-256 digest of the rendered RGBA8 frame.
    pub fn sha256_hex(&self) -> String {
        let mut s = String::with_capacity(64);
        for b in &self.sha256 {
            use std::fmt::Write;
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    }
}

/// Owned analytical desktop scene ready to borrow into `RenderInput`.
struct DesktopScene {
    primitives: Vec<RenderPrimitive>,
    glyphs: Vec<PositionedGlyph>,
    glyph_runs: Vec<GlyphRunSpan>,
    camera: Camera3D,
    viewport: Viewport,
    background: OklchColor,
    next_id: u32,
}

impl DesktopScene {
    #[allow(clippy::too_many_arguments)]
    fn push_rect(
        &mut self,
        x: f64,
        y: f64,
        rw: f64,
        rh: f64,
        z: f64,
        radius: f64,
        fill: OklchColor,
        stroke: OklchColor,
        stroke_w: f64,
    ) {
        let cx = x + rw * 0.5;
        let cy = -(y + rh * 0.5);
        let r = radius.min(rw * 0.48).min(rh * 0.48).max(0.0);
        let hx = rw * 0.5;
        let hy = rh * 0.5;
        self.primitives.push(RenderPrimitive {
            id: self.next_id,
            dom_node_id: self.next_id,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(cx, cy, z),
                half_extents_xy: [hx, hy],
                corner_radius: r,
                half_depth_z: 0.5,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3 {
                min: Vec3::new(cx - hx, cy - hy, z - 0.5),
                max: Vec3::new(cx + hx, cy + hy, z + 0.5),
            },
            material: MaterialStyle {
                fill: PaintStyle::Solid(fill),
                stroke: PaintStyle::Solid(stroke),
                stroke_width: stroke_w,
                bevel_radius: 0.0,
                sdf_feather: 0.75,
                clip_id: None,
                mask_id: None,
                opaque: fill.a >= 0.99,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
        self.next_id += 1;
    }

    #[allow(clippy::too_many_arguments)]
    fn push_line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, z: f64, col: OklchColor, sw: f64) {
        let p0 = Vec3::new(x0, -y0, z);
        let p1 = Vec3::new(x1, -y1, z);
        self.primitives.push(RenderPrimitive {
            id: self.next_id,
            dom_node_id: self.next_id,
            geom: PrimitiveGeom::Line(Line3 { p0, p1 }),
            transform: Transform3D::IDENTITY,
            aabb: Aabb3 {
                min: Vec3::new(p0.x.min(p1.x) - sw, p0.y.min(p1.y) - sw, z - 0.5),
                max: Vec3::new(p0.x.max(p1.x) + sw, p0.y.max(p1.y) + sw, z + 0.5),
            },
            material: MaterialStyle {
                fill: PaintStyle::Solid(col),
                stroke: PaintStyle::Solid(col),
                stroke_width: sw,
                bevel_radius: 0.0,
                sdf_feather: 0.5,
                clip_id: None,
                mask_id: None,
                opaque: true,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
        self.next_id += 1;
    }

    fn push_text(&mut self, text: &str, x: f64, y: f64, z: f64, size_px: f64, col: OklchColor) {
        if text.is_empty() {
            return;
        }
        let style = FontStyle {
            mode: FontMode::Mode1MinkowskiStroke,
            size_em: size_px,
            weight: 500,
            slant_rad: 0.0,
            extrude_depth: 0.0,
            tracking: 0.0,
            direction: TextDirection::Ltr,
        };
        let mut diags = Vec::new();
        if let Ok((start, len)) = shape_text_run(text, &style, &mut self.glyphs, &mut diags)
            && len > 0
        {
            self.glyph_runs.push(GlyphRunSpan {
                start,
                len,
                style,
                transform: Transform3D::translation(Vec3::new(x, -y, z))
                    .unwrap_or(Transform3D::IDENTITY),
                color: col,
                dom_node_id: self.next_id,
            });
            self.next_id += 1;
        }
    }

    fn build(state: &DesktopState) -> Self {
        let w = state.width as f64;
        let h = state.height as f64;
        let viewport = Viewport {
            width: state.width,
            height: state.height,
            dpi_scale: 1.0,
            bit_depth: 8,
        };

        let fov_y_rad: f64 = 0.50;
        let dist = (h * 0.5) / (fov_y_rad * 0.5).tan();
        let camera = Camera3D {
            eye: Vec3::new(w * 0.5, -h * 0.5, dist),
            target: Vec3::new(w * 0.5, -h * 0.5, 0.0),
            up: Vec3::new(0.0, 1.0, 0.0),
            fov_y_rad,
            z_near: 1.0,
            z_far: dist * 4.0,
            zoom: 1.0,
            orthographic: false,
        };

        let bg = if state.wireframe {
            OklchColor::new(0.09, 0.01, 4.4, 1.0)
        } else {
            OklchColor::new(0.14, 0.025, 4.45, 1.0)
        };
        let panel_fill = if state.wireframe {
            OklchColor::new(0.10, 0.01, 4.4, 0.15)
        } else {
            OklchColor::new(0.20, 0.022, 4.45, 0.94)
        };
        let title_fill = if state.wireframe {
            OklchColor::new(0.12, 0.02, 3.6, 0.20)
        } else {
            OklchColor::new(0.26, 0.04, 4.5, 0.98)
        };
        let accent = OklchColor::new(0.76, 0.14, 3.55, 1.0);
        let accent_warm = OklchColor::new(0.78, 0.15, 1.25, 1.0);
        let border_col = if state.wireframe {
            OklchColor::new(0.82, 0.16, 2.55, 1.0)
        } else {
            OklchColor::new(0.42, 0.05, 4.3, 0.95)
        };
        let text_col = if state.wireframe {
            OklchColor::new(0.88, 0.15, 2.55, 1.0)
        } else {
            OklchColor::new(0.94, 0.01, 4.4, 1.0)
        };
        let text_muted = OklchColor::new(0.76, 0.03, 4.1, 1.0);

        let mut scene = Self {
            primitives: Vec::with_capacity(128),
            glyphs: Vec::with_capacity(1024),
            glyph_runs: Vec::with_capacity(64),
            camera,
            viewport,
            background: bg,
            next_id: 1,
        };

        // 1. Analytical Vector Grid Wallpaper
        let grid_col = if state.wireframe {
            OklchColor::new(0.28, 0.08, 2.55, 0.55)
        } else {
            OklchColor::new(0.22, 0.03, 4.4, 0.45)
        };
        let step = 64.0;
        let mut gx = step;
        while gx < w {
            scene.push_line(gx, DesktopState::TOP_BAR_H, gx, h, 0.1, grid_col, 1.0);
            gx += step;
        }
        let mut gy = DesktopState::TOP_BAR_H + step;
        while gy < h {
            scene.push_line(0.0, gy, w, gy, 0.1, grid_col, 1.0);
            gy += step;
        }

        // 2. Top Status Bar
        scene.push_rect(
            0.0,
            0.0,
            w,
            DesktopState::TOP_BAR_H,
            10.0,
            0.0,
            OklchColor::new(0.18, 0.025, 4.45, 0.96),
            border_col,
            1.2,
        );
        scene.push_text("VECTORUX OS 1.0", 14.0, 22.0, 11.0, 14.0, accent);

        for ws in 0..WorkspaceId::COUNT {
            let active = state.active_workspace.0 == ws;
            let px = 220.0 + (ws as f64) * 104.0;
            scene.push_rect(
                px,
                5.0,
                96.0,
                24.0,
                10.5,
                6.0,
                if active {
                    OklchColor::new(0.32, 0.08, 3.6, 0.95)
                } else {
                    OklchColor::new(0.22, 0.02, 4.4, 0.85)
                },
                if active { accent } else { border_col },
                1.2,
            );
            scene.push_text(
                WorkspaceId(ws).label(),
                px + 8.0,
                21.0,
                11.0,
                10.5,
                if active { text_col } else { text_muted },
            );
        }

        let mem_str = format!("RAM {}M/{}M", state.mem_used_mb, state.mem_total_mb);
        scene.push_text(&mem_str, w - 270.0, 22.0, 11.0, 11.5, text_muted);

        let wf_label = if state.wireframe { "F2:WIRE ON" } else { "F2:SOLID" };
        scene.push_rect(
            w - 118.0,
            5.0,
            108.0,
            24.0,
            10.5,
            6.0,
            if state.wireframe {
                OklchColor::new(0.30, 0.10, 2.55, 0.9)
            } else {
                OklchColor::new(0.24, 0.03, 4.4, 0.9)
            },
            if state.wireframe { accent_warm } else { accent },
            1.2,
        );
        scene.push_text(wf_label, w - 108.0, 21.0, 11.0, 11.0, text_col);

        // 3. Pure-Vector Windows (Painter's back-to-front Z order, 0-byte Z-buffer)
        let mut z_base = 20.0;
        for win in &state.windows {
            if win.workspace != state.active_workspace || win.minimized {
                continue;
            }
            scene.push_rect(
                win.x,
                win.y,
                win.w,
                win.h,
                z_base,
                8.0,
                panel_fill,
                border_col,
                1.5,
            );
            scene.push_rect(
                win.x + 1.0,
                win.y + 1.0,
                win.w - 2.0,
                DesktopState::TITLE_BAR_H,
                z_base + 0.5,
                6.0,
                title_fill,
                border_col,
                1.0,
            );
            scene.push_rect(
                win.x + win.w - 20.0,
                win.y + 7.0,
                12.0,
                12.0,
                z_base + 1.0,
                6.0,
                OklchColor::new(0.65, 0.18, 0.45, 1.0),
                border_col,
                1.0,
            );
            scene.push_text(
                &win.title,
                win.x + 10.0,
                win.y + 18.0,
                z_base + 1.5,
                11.0,
                accent,
            );
            let mut ly = win.y + DesktopState::TITLE_BAR_H + 20.0;
            for line in &win.lines {
                if ly > win.y + win.h - 10.0 {
                    break;
                }
                scene.push_text(line, win.x + 12.0, ly, z_base + 1.5, 11.0, text_col);
                ly += 18.0;
            }
            z_base += 5.0;
        }

        // 4. Bottom Analytical Dock
        let dock_w = 340.0;
        let dock_x = (w - dock_w) * 0.5;
        let dock_y = h - DesktopState::DOCK_H - 22.0;
        scene.push_rect(
            dock_x,
            dock_y,
            dock_w,
            DesktopState::DOCK_H,
            80.0,
            14.0,
            OklchColor::new(0.18, 0.03, 4.45, 0.96),
            accent,
            1.5,
        );
        let dock_labels = [
            AppKind::Terminal.dock_label(),
            AppKind::FileManager.dock_label(),
            AppKind::VectorBrowser.dock_label(),
            AppKind::SystemMonitor.dock_label(),
            "WIRE",
        ];
        for (i, label) in dock_labels.iter().enumerate() {
            let bx = dock_x + 12.0 + (i as f64) * 64.0;
            scene.push_rect(
                bx,
                dock_y + 7.0,
                56.0,
                30.0,
                81.0,
                8.0,
                OklchColor::new(0.26, 0.04, 4.3, 0.95),
                border_col,
                1.1,
            );
            scene.push_text(label, bx + 12.0, dock_y + 26.0, 82.0, 11.5, text_col);
        }

        // 5. Analytical Vector Mouse Cursor
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        scene.push_line(cx, cy, cx + 12.0, cy + 8.0, 95.0, accent_warm, 2.0);
        scene.push_line(cx, cy, cx + 4.0, cy + 14.0, 95.0, accent_warm, 2.0);
        scene.push_line(cx + 12.0, cy + 8.0, cx + 4.0, cy + 14.0, 95.0, accent_warm, 1.5);

        scene
    }

    fn as_render_input(&self, time_sec: f64) -> RenderInput<'_> {
        let mut input = RenderInput::new(
            &self.primitives,
            &self.glyphs,
            &self.glyph_runs,
            self.camera,
            self.viewport,
        );
        input.background = self.background;
        input.time_sec = time_sec;
        input
    }
}

/// Renders the full VectorUX Desktop into a deterministic RGBA8 buffer with 0-byte Z-buffer.
pub fn render_desktop_rgba8(state: &DesktopState) -> Result<DesktopFrame, VuxError> {
    let scene = DesktopScene::build(state);
    let input = scene.as_render_input(state.time_sec);
    let backend = RgbRasterBackend::raw_rgba8();
    let (rgba8, primitives_drawn, glyphs_drawn, _max_depth) = backend.render_rgba8(&input)?;
    let digest = sha256(&rgba8);
    Ok(DesktopFrame {
        width: state.width,
        height: state.height,
        rgba8,
        sha256: digest,
        primitives_drawn,
        glyphs_drawn,
        z_buffer_bytes: 0,
    })
}

/// Renders the full VectorUX Desktop directly to a deterministic RFC 2083 PNG byte vector.
pub fn render_desktop_png(state: &DesktopState) -> Result<(Vec<u8>, DesktopFrame), VuxError> {
    let frame = render_desktop_rgba8(state)?;
    let png = encode_rgba8_png(&frame.rgba8, frame.width, frame.height)?;
    Ok((png, frame))
}

/// Renders the VectorUX Desktop to Class 0 Unicode Braille TTY output (for serial console `ttyS0`).
///
/// Maps the desktop layout into the Q16.16 analytical domain `[-128.0, +128.0]` so `BrailleTtyBackend`
/// renders with 0-byte Z-buffer and 0 floating-point inner-loop operations.
pub fn render_desktop_braille(state: &DesktopState, cols: u32, rows: u32) -> Result<String, VuxError> {
    let vw = 80.0;
    let vh = 48.0;
    let sx = vw / (state.width.max(1) as f64);
    let sy = vh / (state.height.max(1) as f64);
    let viewport = Viewport {
        width: cols.max(20),
        height: rows.max(10),
        dpi_scale: 1.0,
        bit_depth: 1,
    };
    let camera = Camera3D {
        eye: Vec3::new(40.0, -24.0, 80.0),
        target: Vec3::new(40.0, -24.0, 0.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        fov_y_rad: 0.65,
        z_near: 1.0,
        z_far: 120.0,
        zoom: 1.0,
        orthographic: false,
    };
    let mut scene = DesktopScene {
        primitives: Vec::with_capacity(32),
        glyphs: Vec::with_capacity(128),
        glyph_runs: Vec::with_capacity(8),
        camera,
        viewport,
        background: OklchColor::new(0.10, 0.01, 4.4, 1.0),
        next_id: 1,
    };
    let accent = OklchColor::new(0.85, 0.12, 3.55, 1.0);
    let panel = OklchColor::new(0.35, 0.02, 4.4, 1.0);
    // Top bar
    scene.push_rect(0.0, 0.0, vw, 4.0, 1.0, 0.5, panel, accent, 0.8);
    scene.push_text("VECTORUX OS", 2.0, 3.0, 1.5, 2.5, accent);
    // Active windows mapped to Q16 domain
    let mut z = 2.0;
    for win in &state.windows {
        if win.workspace != state.active_workspace || win.minimized {
            continue;
        }
        scene.push_rect(
            (win.x * sx).clamp(1.0, vw - 10.0),
            (win.y * sy).clamp(5.0, vh - 10.0),
            (win.w * sx).clamp(8.0, vw - 2.0),
            (win.h * sy).clamp(6.0, vh - 8.0),
            z,
            1.0,
            panel,
            accent,
            0.8,
        );
        z += 0.5;
    }
    // Dock
    scene.push_rect(16.0, vh - 5.0, 48.0, 4.0, 8.0, 1.0, panel, accent, 0.8);

    let input = scene.as_render_input(state.time_sec);
    let backend = BrailleTtyBackend::default();
    let out = backend.render(&input)?;
    out.as_str().map(|s| s.to_string())
}
