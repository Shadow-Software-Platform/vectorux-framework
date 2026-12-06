//! Scene Export Bridge for `vux-desktop` (RGBA8, RFC 2083 PNG, and Class 0 Braille TTY).

use vux_math::{
    Aabb3, Camera3D, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, RenderPrimitive,
    Transform3D, Vec3, Viewport, VuxError, sha256,
};
use vux_render::{BrailleTtyBackend, DisplayBackend, RenderInput, encode_rgba8_png};

use crate::compositor::VectorCanvas;
use crate::theme::{Rgba8, ThemePalette};
use crate::ui::render_desktop;
use crate::wm::DesktopState;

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
    pub fn sha256_hex(&self) -> String {
        let mut s = String::with_capacity(64);
        for b in &self.sha256 {
            use std::fmt::Write;
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    }
}

/// Renders the complete VectorUX OS 2.0 Desktop into a deterministic RGBA8 frame (`0 B` Z-buffer).
pub fn render_desktop_rgba8(state: &mut DesktopState) -> Result<DesktopFrame, VuxError> {
    let mut canvas = VectorCanvas::new(state.width, state.height);
    render_desktop(state, &mut canvas);
    let pal = ThemePalette::for_theme(state.theme, state.wireframe);
    VectorCanvas::draw_cursor_overlay(
        &mut canvas.bgra,
        canvas.width,
        canvas.height,
        state.cursor_x,
        state.cursor_y,
        Rgba8::new(255, 255, 255, 255),
        pal.accent,
    );
    let rgba8 = canvas.to_rgba8();
    let digest = sha256(&rgba8);
    Ok(DesktopFrame {
        width: canvas.width,
        height: canvas.height,
        rgba8,
        sha256: digest,
        primitives_drawn: canvas.primitives_drawn,
        glyphs_drawn: canvas.glyphs_drawn,
        z_buffer_bytes: 0,
    })
}

/// Renders the complete VectorUX OS 2.0 Desktop directly to RFC 2083 PNG bytes.
pub fn render_desktop_png(state: &mut DesktopState) -> Result<(Vec<u8>, DesktopFrame), VuxError> {
    let frame = render_desktop_rgba8(state)?;
    let png = encode_rgba8_png(&frame.rgba8, frame.width, frame.height)?;
    Ok((png, frame))
}

/// Renders the desktop layout to Class 0 Unicode Braille TTY (`ttyS0` serial console fallback).
pub fn render_desktop_braille(state: &DesktopState, cols: u32, rows: u32) -> Result<String, VuxError> {
    let vw = 80.0;
    let vh = 48.0;
    let sx = vw / (state.width.max(1) as f64);
    let sy = vh / (state.height.max(1) as f64);
    let mut primitives = Vec::with_capacity(16);
    let accent = OklchColor::new(0.85, 0.12, 3.55, 1.0);
    let panel = OklchColor::new(0.35, 0.02, 4.4, 1.0);
    let mut id = 1u32;

    let mut add_box = |x: f64, y: f64, w: f64, h: f64, z: f64| {
        let cx = x + w * 0.5;
        let cy = -(y + h * 0.5);
        primitives.push(RenderPrimitive {
            id,
            dom_node_id: id,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(cx, cy, z),
                half_extents_xy: [w * 0.5, h * 0.5],
                corner_radius: 0.5,
                half_depth_z: 0.25,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3 {
                min: Vec3::new(cx - w * 0.5, cy - h * 0.5, z - 0.25),
                max: Vec3::new(cx + w * 0.5, cy + h * 0.5, z + 0.25),
            },
            material: MaterialStyle {
                fill: PaintStyle::Solid(panel),
                stroke: PaintStyle::Solid(accent),
                stroke_width: 0.8,
                bevel_radius: 0.0,
                sdf_feather: 0.5,
                clip_id: None,
                mask_id: None,
                opaque: true,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
        id += 1;
    };

    // Active windows
    let mut z = 1.0;
    for win in &state.windows {
        if win.workspace != state.active_workspace || win.minimized {
            continue;
        }
        add_box(
            (win.x as f64 * sx).clamp(1.0, vw - 10.0),
            (win.y as f64 * sy).clamp(1.0, vh - 10.0),
            (win.w as f64 * sx).clamp(8.0, vw - 2.0),
            (win.h as f64 * sy).clamp(6.0, vh - 8.0),
            z,
        );
        z += 0.5;
    }
    // Bottom taskbar
    add_box(0.0, vh - 4.0, vw, 4.0, 8.0);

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
    let viewport = Viewport {
        width: cols.max(20),
        height: rows.max(10),
        dpi_scale: 1.0,
        bit_depth: 1,
    };
    let input = RenderInput::new(&primitives, &[], &[], camera, viewport);
    let backend = BrailleTtyBackend::default();
    let out = backend.render(&input)?;
    out.as_str().map(|s| s.to_string())
}
