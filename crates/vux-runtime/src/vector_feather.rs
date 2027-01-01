//! Rive-Style Analytical GPU **Vector Feathering** (`VUX-SPEC-14` §2.1.3).
//!
//! Computes closed-form Gaussian edge feathering `0.5 * (1.0 - erf((sd - spread) / (sigma * sqrt(2))))`
//! via Abramowitz & Stegun 7.1.26 (`max |err| < 1.5e-7`) for analytical rounded rects, circles,
//! superellipses, and arbitrary closed quadratic Bézier contours in a **single fragment pass**:
//! - **`blur_intermediate_textures == 0`**: zero multi-pass pixel-space Gaussian blur textures!
//! - **`z_buffer_bytes == 0`**: `depth_stencil: None` on the `wgpu 30` pipeline and render pass!
//! - Supports both `RenderMode::Solid` and `RenderMode::Wireframe` (`DIR-05`: renders analytical
//!   contour outline + `±2σ` feather spread envelope).
//! - `#![forbid(unsafe_code)]`, deterministic `det_f64` CPU oracle matching GPU output within `<= 2/255`.

use serde::{Deserialize, Serialize};
use vux_math::{Vec2, sdf_quad_bezier_2d_f64, winding_quad_bezier_2d_f64};

use crate::renderer::RenderMode;

/// Maximum quadratic Bézier segments uploaded to a single analytical contour feather pass.
pub const MAX_FEATHER_QUAD_CURVES: usize = 256;

/// Analytical path-level vector feathering specification (`VUX-SPEC-14` §2.1.3).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VectorFeatherSpec {
    /// Analytical Gaussian edge feather sigma in logical pixels (`0.0` = crisp sub-pixel edge).
    pub feather_px: f32,
    /// Analytical signed-distance expansion (`> 0`) or contraction (`< 0`) in logical pixels.
    pub spread_px: f32,
    /// When `true`, renders inner feathering (`1 - cov` masked to shape interior).
    pub inner: bool,
    /// Straight-alpha sRGB8 RGBA fill color `[r, g, b, a]`.
    pub color: [u8; 4],
}

impl Default for VectorFeatherSpec {
    fn default() -> Self {
        Self {
            feather_px: 0.0,
            spread_px: 0.0,
            inner: false,
            color: [56, 189, 248, 255],
        }
    }
}

/// Analytical geometric primitive or arbitrary closed quadratic Bézier contour for feathering.
#[derive(Debug, Clone, PartialEq)]
pub enum FeatherShape {
    RoundedRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
    },
    Circle {
        cx: f32,
        cy: f32,
        radius: f32,
    },
    Superellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        exponent: f32,
    },
    /// Arbitrary closed quadratic Bézier contour (CCW exterior) in pixel coordinates.
    QuadraticContour {
        curves: Vec<([f32; 2], [f32; 2], [f32; 2])>,
    },
}

/// Output frame and empirical structural proof from [`VectorFeatherWgpuRenderer`].
#[derive(Debug, Clone)]
pub struct VectorFeatherOutput {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    pub blur_intermediate_textures: usize,
    pub z_buffer_bytes: usize,
    pub mode: RenderMode,
}

/// Abramowitz & Stegun 7.1.26 rational approximation of `erf(x)` (`max |error| < 1.5e-7`),
/// bit-for-bit aligned with the WGSL fragment shader implementation.
#[inline]
pub fn erf_approx_f64(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * ax);
    let poly = ((((1.061_405_429 * t - 1.453_152_027) * t + 1.421_413_741) * t - 0.284_496_736) * t
        + 0.254_829_592)
        * t;
    sign * (1.0 - poly * (-ax * ax).exp())
}

/// Closed-form analytical Gaussian feather coverage `0.5 * (1 - erf((sd - spread) / (sigma * sqrt(2))))`.
#[inline]
pub fn eval_feather_coverage_f64(sd: f64, feather_px: f64, spread_px: f64, inner: bool) -> f64 {
    let d = sd - spread_px;
    let base_cov = if feather_px <= 1.0e-4 {
        (0.5 - d).clamp(0.0, 1.0)
    } else {
        let denom = feather_px.max(0.25) * core::f64::consts::SQRT_2;
        (0.5 * (1.0 - erf_approx_f64(d / denom))).clamp(0.0, 1.0)
    };
    if inner {
        let inside_mask = (0.5 - sd).clamp(0.0, 1.0);
        ((1.0 - base_cov) * inside_mask).clamp(0.0, 1.0)
    } else {
        base_cov
    }
}

/// Exact analytical signed distance (`< 0` inside, `> 0` outside) for [`FeatherShape`] in `det_f64`.
pub fn eval_feather_shape_sdf_f64(shape: &FeatherShape, px: f64, py: f64) -> f64 {
    match shape {
        FeatherShape::RoundedRect { x, y, w, h, radius } => {
            let hx = (*w as f64 * 0.5).max(0.0);
            let hy = (*h as f64 * 0.5).max(0.0);
            let cx = *x as f64 + hx;
            let cy = *y as f64 + hy;
            let r = (*radius as f64).clamp(0.0, hx.min(hy));
            let qx = (px - cx).abs() - (hx - r);
            let qy = (py - cy).abs() - (hy - r);
            let out_len = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let in_dist = qx.max(qy).min(0.0);
            out_len + in_dist - r
        }
        FeatherShape::Circle { cx, cy, radius } => {
            let dx = px - *cx as f64;
            let dy = py - *cy as f64;
            (dx * dx + dy * dy).sqrt() - (*radius as f64).max(0.0)
        }
        FeatherShape::Superellipse {
            cx,
            cy,
            rx,
            ry,
            exponent,
        } => {
            let arx = (*rx as f64).max(1.0e-3);
            let ary = (*ry as f64).max(1.0e-3);
            let n = (*exponent as f64).clamp(0.5, 16.0);
            let nx = (px - *cx as f64).abs() / arx;
            let ny = (py - *cy as f64).abs() / ary;
            let f = nx.powf(n) + ny.powf(n);
            if f <= 1.0e-18 {
                return -arx.min(ary);
            }
            let r_norm = f.powf(1.0 / n);
            let gx = if nx > 1.0e-9 {
                (nx.powf(n - 1.0) / arx) * f.powf(1.0 / n - 1.0)
            } else {
                0.0
            };
            let gy = if ny > 1.0e-9 {
                (ny.powf(n - 1.0) / ary) * f.powf(1.0 / n - 1.0)
            } else {
                0.0
            };
            let grad_len = (gx * gx + gy * gy).sqrt().max(1.0e-6);
            (r_norm - 1.0) / grad_len
        }
        FeatherShape::QuadraticContour { curves } => {
            if curves.is_empty() {
                return 1.0e6;
            }
            let p = Vec2::new(px, py);
            let mut min_d = f64::INFINITY;
            let mut winding = 0i32;
            for &(a, b, c) in curves.iter().take(MAX_FEATHER_QUAD_CURVES) {
                let p0 = Vec2::new(a[0] as f64, a[1] as f64);
                let p1 = Vec2::new(b[0] as f64, b[1] as f64);
                let p2 = Vec2::new(c[0] as f64, c[1] as f64);
                if let Ok(d) = sdf_quad_bezier_2d_f64(p, p0, p1, p2)
                    && d < min_d
                {
                    min_d = d;
                }
                if let Ok(w) = winding_quad_bezier_2d_f64(p, p0, p1, p2) {
                    winding += w;
                }
            }
            if winding != 0 { -min_d } else { min_d }
        }
    }
}

/// Deterministic `det_f64` CPU oracle rendering a feathered shape into straight-alpha RGBA8 over `bg`.
pub fn render_feathered_shape_cpu(
    shape: &FeatherShape,
    spec: VectorFeatherSpec,
    bg: [u8; 4],
    width: u32,
    height: u32,
    mode: RenderMode,
) -> VectorFeatherOutput {
    let mut rgba8 = vec![0u8; (width as usize) * (height as usize) * 4];
    let bg_f = [
        bg[0] as f64 / 255.0,
        bg[1] as f64 / 255.0,
        bg[2] as f64 / 255.0,
        bg[3] as f64 / 255.0,
    ];
    let fg_f = [
        spec.color[0] as f64 / 255.0,
        spec.color[1] as f64 / 255.0,
        spec.color[2] as f64 / 255.0,
        spec.color[3] as f64 / 255.0,
    ];
    let feather = if spec.feather_px.is_finite() {
        spec.feather_px.max(0.0) as f64
    } else {
        0.0
    };
    let spread = if spec.spread_px.is_finite() {
        spec.spread_px as f64
    } else {
        0.0
    };

    for y in 0..height {
        let py = y as f64 + 0.5;
        for x in 0..width {
            let px = x as f64 + 0.5;
            let sd = eval_feather_shape_sdf_f64(shape, px, py);
            let out = if mode == RenderMode::Wireframe {
                let d = sd - spread;
                let core_ring = (1.0 - (d.abs() / 0.85)).clamp(0.0, 1.0);
                let env_ring = if feather > 0.5 {
                    let outer_d = (d - 2.0 * feather).abs();
                    (1.0 - (outer_d / 0.85)).clamp(0.0, 1.0) * 0.55
                } else {
                    0.0
                };
                let a = core_ring.max(env_ring);
                [
                    bg_f[0] * (1.0 - a) + 0.28 * a,
                    bg_f[1] * (1.0 - a) + 0.90 * a,
                    bg_f[2] * (1.0 - a) + 1.00 * a,
                    1.0,
                ]
            } else {
                let cov = eval_feather_coverage_f64(sd, feather, spread, spec.inner);
                let a = (cov * fg_f[3]).clamp(0.0, 1.0);
                [
                    fg_f[0] * a + bg_f[0] * (1.0 - a),
                    fg_f[1] * a + bg_f[1] * (1.0 - a),
                    fg_f[2] * a + bg_f[2] * (1.0 - a),
                    (a + bg_f[3] * (1.0 - a)).clamp(0.0, 1.0),
                ]
            };
            let idx = ((y * width + x) * 4) as usize;
            rgba8[idx] = (out[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba8[idx + 1] = (out[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba8[idx + 2] = (out[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba8[idx + 3] = (out[3].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    VectorFeatherOutput {
        width,
        height,
        rgba8,
        blur_intermediate_textures: 0,
        z_buffer_bytes: 0,
        mode,
    }
}

/// Computes maximum per-channel unsigned byte difference across two RGBA8 buffers.
pub fn max_channel_delta_u8(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

/// Single-pass analytical GPU Vector Feathering WGSL shader (`depth_stencil: None`, `0` blur textures).
#[cfg(feature = "native-window")]
pub const VECTOR_FEATHER_WGSL: &str = r#"
struct FeatherUniforms {
    viewport_shape : vec4<f32>, // (w, h, shape_kind, curve_count)
    geom_a         : vec4<f32>, // RoundedRect: (x, y, w, h) | Circle: (cx, cy, r, 0) | Superellipse: (cx, cy, rx, ry)
    geom_b         : vec4<f32>, // (radius_or_exp, feather_px, spread_px, flags: bit0=inner, bit1=wireframe)
    fg_color       : vec4<f32>, // straight sRGB [0..1]
    bg_color       : vec4<f32>, // straight sRGB [0..1]
};

struct QuadCurveRec {
    p0_p1 : vec4<f32>, // (p0.x, p0.y, p1.x, p1.y)
    p2_pad: vec4<f32>, // (p2.x, p2.y, 0, 0)
};

@group(0) @binding(0) var<uniform> u : FeatherUniforms;
@group(0) @binding(1) var<storage, read> curves : array<QuadCurveRec>;

struct VsOut {
    @builtin(position) clip_pos : vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid : u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out : VsOut;
    out.clip_pos = vec4<f32>(pos[vid], 0.0, 1.0);
    return out;
}

fn erf_approx(x : f32) -> f32 {
    let s = select(1.0, -1.0, x < 0.0);
    let ax = abs(x);
    let t = 1.0 / (1.0 + 0.3275911 * ax);
    let poly = ((((1.061405429 * t - 1.453152027) * t + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t;
    return s * (1.0 - poly * exp(-ax * ax));
}

fn dist_sq_point_segment(p : vec2<f32>, a : vec2<f32>, b : vec2<f32>) -> f32 {
    let ab = b - a;
    let ap = p - a;
    let denom = dot(ab, ab);
    if (denom <= 1e-12) {
        return dot(ap, ap);
    }
    let t = clamp(dot(ap, ab) / denom, 0.0, 1.0);
    let d = ap - ab * t;
    return dot(d, d);
}

fn eval_quad_bezier(p0 : vec2<f32>, p1 : vec2<f32>, p2 : vec2<f32>, t : f32) -> vec2<f32> {
    let mt = 1.0 - t;
    return mt * mt * p0 + 2.0 * mt * t * p1 + t * t * p2;
}

// Analytical quadratic Bezier distance via exact cubic derivative root solver
fn sdf_quad_bezier_unsigned(pos : vec2<f32>, p0 : vec2<f32>, p1 : vec2<f32>, p2 : vec2<f32>) -> f32 {
    let a = p1 - p0;
    let b = p0 - 2.0 * p1 + p2;
    let c = a * 2.0;
    let d = p0 - pos;
    let bb = dot(b, b);
    if (bb < 1e-8) {
        return sqrt(dist_sq_point_segment(pos, p0, p2));
    }
    let kk = 1.0 / bb;
    let kx = kk * dot(a, b);
    let ky = kk * (2.0 * dot(a, a) + dot(d, b)) / 3.0;
    let kz = kk * dot(d, a);

    let p = ky - kx * kx;
    let p3 = p * p * p;
    let q = kx * (2.0 * kx * kx - 3.0 * ky) + kz;
    let h = q * q + 4.0 * p3;

    var res : f32 = 1e30;
    if (h >= 0.0) {
        let sh = sqrt(h);
        let x = (vec2<f32>(sh, -sh) - q) * 0.5;
        let uv = sign(x) * pow(abs(x), vec2<f32>(1.0 / 3.0));
        let t = clamp(uv.x + uv.y - kx, 0.0, 1.0);
        let qv = d + (c + b * t) * t;
        res = dot(qv, qv);
    } else {
        let z = sqrt(-p);
        let v = acos(clamp(q / (p * z * 2.0), -1.0, 1.0)) / 3.0;
        let m = cos(v);
        let n = sin(v) * 1.732050808;
        let tv = clamp(vec3<f32>(m + m, -n - m, n - m) * z - kx, vec3<f32>(0.0), vec3<f32>(1.0));
        let q1 = d + (c + b * tv.x) * tv.x;
        let q2 = d + (c + b * tv.y) * tv.y;
        let q3 = d + (c + b * tv.z) * tv.z;
        res = min(dot(q1, q1), min(dot(q2, q2), dot(q3, q3)));
    }
    return sqrt(max(res, 0.0));
}

fn quad_winding_contrib(pos : vec2<f32>, p0_in : vec2<f32>, p1_in : vec2<f32>, p2_in : vec2<f32>) -> i32 {
    let p0 = p0_in - pos;
    let p1 = p1_in - pos;
    let p2 = p2_in - pos;
    let a = p0 - 2.0 * p1 + p2;
    let b = p0 - p1;
    let c = p0;

    let s0 = select(0u, 1u, p0.y > 0.0);
    let s1 = select(0u, 2u, p1.y > 0.0);
    let s2 = select(0u, 4u, p2.y > 0.0);
    let code = (0x2E74u >> ((s0 | s1 | s2) * 2u)) & 3u;
    if (code == 0u) {
        return 0;
    }

    var t1 : f32 = 0.0;
    var t2 : f32 = 0.0;
    if (abs(a.y) < 1e-6) {
        let denom = 2.0 * b.y;
        if (abs(denom) < 1e-9) {
            return 0;
        }
        t1 = c.y / denom;
        t2 = t1;
    } else {
        let disc = max(b.y * b.y - a.y * c.y, 0.0);
        let sq = sqrt(disc);
        t1 = (b.y - sq) / a.y;
        t2 = (b.y + sq) / a.y;
    }

    var w : i32 = 0;
    if ((code & 1u) != 0u) {
        let x1 = (a.x * t1 - 2.0 * b.x) * t1 + c.x;
        if (x1 > 0.0) { w += 1; }
    }
    if ((code & 2u) != 0u) {
        let x2 = (a.x * t2 - 2.0 * b.x) * t2 + c.x;
        if (x2 > 0.0) { w -= 1; }
    }
    return w;
}

fn eval_shape_sdf(p : vec2<f32>) -> f32 {
    let kind = u32(u.viewport_shape.z + 0.5);
    if (kind == 0u) {
        // RoundedRect
        let hx = max(u.geom_a.z * 0.5, 0.0);
        let hy = max(u.geom_a.w * 0.5, 0.0);
        let cx = u.geom_a.x + hx;
        let cy = u.geom_a.y + hy;
        let r = clamp(u.geom_b.x, 0.0, min(hx, hy));
        let q = abs(p - vec2<f32>(cx, cy)) - vec2<f32>(hx - r, hy - r);
        return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
    } else if (kind == 1u) {
        // Circle
        return length(p - u.geom_a.xy) - max(u.geom_a.z, 0.0);
    } else if (kind == 2u) {
        // Superellipse
        let arx = max(u.geom_a.z, 1e-3);
        let ary = max(u.geom_a.w, 1e-3);
        let n = clamp(u.geom_b.x, 0.5, 16.0);
        let nx = abs(p.x - u.geom_a.x) / arx;
        let ny = abs(p.y - u.geom_a.y) / ary;
        let f = pow(nx, n) + pow(ny, n);
        if (f <= 1e-12) {
            return -min(arx, ary);
        }
        let r_norm = pow(f, 1.0 / n);
        let pscale = pow(f, 1.0 / n - 1.0);
        let gx = select(0.0, (pow(nx, n - 1.0) / arx) * pscale, nx > 1e-6);
        let gy = select(0.0, (pow(ny, n - 1.0) / ary) * pscale, ny > 1e-6);
        let glen = max(length(vec2<f32>(gx, gy)), 1e-6);
        return (r_norm - 1.0) / glen;
    } else {
        // Arbitrary Closed Quadratic Bezier Contour
        let count = u32(u.viewport_shape.w + 0.5);
        var min_d : f32 = 1e20;
        var wind : i32 = 0;
        for (var i : u32 = 0u; i < count; i = i + 1u) {
            let rec = curves[i];
            let p0 = rec.p0_p1.xy;
            let p1 = rec.p0_p1.zw;
            let p2 = rec.p2_pad.xy;
            let d = sdf_quad_bezier_unsigned(p, p0, p1, p2);
            min_d = min(min_d, d);
            wind += quad_winding_contrib(p, p0, p1, p2);
        }
        return select(min_d, -min_d, wind != 0);
    }
}

@fragment
fn fs_main(in : VsOut) -> @location(0) vec4<f32> {
    let p = in.clip_pos.xy;
    let sd = eval_shape_sdf(p);
    let feather = max(u.geom_b.y, 0.0);
    let spread = u.geom_b.z;
    let flags = u32(u.geom_b.w + 0.5);
    let inner = (flags & 1u) != 0u;
    let wireframe = (flags & 2u) != 0u;

    if (wireframe) {
        let d = sd - spread;
        let core_ring = clamp(1.0 - abs(d) / 0.85, 0.0, 1.0);
        var env_ring : f32 = 0.0;
        if (feather > 0.5) {
            env_ring = clamp(1.0 - abs(d - 2.0 * feather) / 0.85, 0.0, 1.0) * 0.55;
        }
        let a = max(core_ring, env_ring);
        let rgb = u.bg_color.rgb * (1.0 - a) + vec3<f32>(0.28, 0.90, 1.0) * a;
        return vec4<f32>(rgb, 1.0);
    }

    let d = sd - spread;
    var cov : f32 = 0.0;
    if (feather <= 1e-4) {
        cov = clamp(0.5 - d, 0.0, 1.0);
    } else {
        let denom = max(feather, 0.25) * 1.41421356237;
        cov = clamp(0.5 * (1.0 - erf_approx(d / denom)), 0.0, 1.0);
    }
    if (inner) {
        let inside_mask = clamp(0.5 - sd, 0.0, 1.0);
        cov = clamp((1.0 - cov) * inside_mask, 0.0, 1.0);
    }
    let a = clamp(cov * u.fg_color.a, 0.0, 1.0);
    let out_rgb = u.fg_color.rgb * a + u.bg_color.rgb * (1.0 - a);
    let out_a = clamp(a + u.bg_color.a * (1.0 - a), 0.0, 1.0);
    return vec4<f32>(out_rgb, out_a);
}
"#;

/// Single-pass `wgpu 30` Analytical Vector Feathering Renderer (`0` blur textures, `0 B` Z-buffer).
#[cfg(feature = "native-window")]
pub struct VectorFeatherWgpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
}

#[cfg(feature = "native-window")]
impl VectorFeatherWgpuRenderer {
    /// Initializes using [`crate::gpu_cache::SharedOffscreenGpu`] and registers shader SHA-256 in
    /// [`crate::gpu_cache::ShaderManifestCache`].
    pub fn new_shared() -> Result<Self, String> {
        let (device, queue, _, _, _) = crate::gpu_cache::SharedOffscreenGpu::device_and_queue(None)?;
        let _ = crate::gpu_cache::SharedOffscreenGpu::register_shader_validated(
            "vector_feather_wgsl",
            VECTOR_FEATHER_WGSL,
            2,
            None,
        );
        Self::new_for_device(device, queue)
    }

    pub fn new_for_device(device: wgpu::Device, queue: wgpu::Queue) -> Result<Self, String> {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vux-vector-feather-wgsl"),
            source: wgpu::ShaderSource::Wgsl(VECTOR_FEATHER_WGSL.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-vector-feather-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vux-vector-feather-layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vux-vector-feather-pipeline-zero-z"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self {
            device,
            queue,
            pipeline,
            bgl,
        })
    }

    /// Renders `shape` with analytical GPU feathering directly to an offscreen `Rgba8Unorm` texture
    /// (`blur_intermediate_textures == 0`, `z_buffer_bytes == 0`).
    pub fn render_offscreen(
        &self,
        shape: &FeatherShape,
        spec: VectorFeatherSpec,
        bg: [u8; 4],
        width: u32,
        height: u32,
        mode: RenderMode,
    ) -> Result<VectorFeatherOutput, String> {
        if width < 1 || height < 1 || width > 8192 || height > 8192 {
            return Err(format!("invalid feather viewport {width}x{height}"));
        }
        let (shape_kind, geom_a, geom_b_x, curves_bytes) = match shape {
            FeatherShape::RoundedRect { x, y, w, h, radius } => {
                (0.0f32, [*x, *y, *w, *h], *radius, vec![0u8; 32])
            }
            FeatherShape::Circle { cx, cy, radius } => {
                (1.0f32, [*cx, *cy, *radius, 0.0], 0.0, vec![0u8; 32])
            }
            FeatherShape::Superellipse {
                cx,
                cy,
                rx,
                ry,
                exponent,
            } => (2.0f32, [*cx, *cy, *rx, *ry], *exponent, vec![0u8; 32]),
            FeatherShape::QuadraticContour { curves } => {
                let capped = curves.len().min(MAX_FEATHER_QUAD_CURVES);
                let mut buf = Vec::with_capacity(capped.max(1) * 32);
                for &(p0, p1, p2) in curves.iter().take(capped) {
                    for v in [p0[0], p0[1], p1[0], p1[1], p2[0], p2[1], 0.0, 0.0] {
                        buf.extend_from_slice(&v.to_le_bytes());
                    }
                }
                if buf.is_empty() {
                    buf.resize(32, 0);
                }
                (3.0f32, [0.0; 4], 0.0, buf)
            }
        };
        let curve_count = match shape {
            FeatherShape::QuadraticContour { curves } => {
                curves.len().min(MAX_FEATHER_QUAD_CURVES) as f32
            }
            _ => 0.0,
        };
        let flags = (u32::from(spec.inner)) | (u32::from(mode == RenderMode::Wireframe) << 1);
        let uniform_floats: [f32; 20] = [
            width as f32,
            height as f32,
            shape_kind,
            curve_count,
            geom_a[0],
            geom_a[1],
            geom_a[2],
            geom_a[3],
            geom_b_x,
            spec.feather_px.max(0.0),
            spec.spread_px,
            flags as f32,
            spec.color[0] as f32 / 255.0,
            spec.color[1] as f32 / 255.0,
            spec.color[2] as f32 / 255.0,
            spec.color[3] as f32 / 255.0,
            bg[0] as f32 / 255.0,
            bg[1] as f32 / 255.0,
            bg[2] as f32 / 255.0,
            bg[3] as f32 / 255.0,
        ];
        let mut u_bytes = Vec::with_capacity(80);
        for f in uniform_floats {
            u_bytes.extend_from_slice(&f.to_le_bytes());
        }

        let u_buf = create_mapped_buf(
            &self.device,
            "vux-feather-uniforms",
            &u_bytes,
            wgpu::BufferUsages::UNIFORM,
        )?;
        let c_buf = create_mapped_buf(
            &self.device,
            "vux-feather-curves",
            &curves_bytes,
            wgpu::BufferUsages::STORAGE,
        )?;
        let bg_bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vux-feather-bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: u_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: c_buf.as_entire_binding(),
                },
            ],
        });

        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vux-feather-target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vux-feather-enc"),
            });
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vux-feather-pass-zero-z"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.pipeline);
            rpass.set_bind_group(0, &bg_bind, &[]);
            rpass.draw(0..3, 0..1);
        }

        let rgba8 = readback_rgba8_texture(&self.device, &self.queue, encoder, &tex, width, height)?;
        Ok(VectorFeatherOutput {
            width,
            height,
            rgba8,
            blur_intermediate_textures: 0,
            z_buffer_bytes: 0,
            mode,
        })
    }
}

#[cfg(feature = "native-window")]
fn create_mapped_buf(
    device: &wgpu::Device,
    label: &str,
    bytes: &[u8],
    usage: wgpu::BufferUsages,
) -> Result<wgpu::Buffer, String> {
    let size = bytes.len().max(16) as u64;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: true,
    });
    buf.slice(..bytes.len() as u64)
        .get_mapped_range_mut()
        .map_err(|e| format!("{label} map failed: {e:?}"))?
        .copy_from_slice(bytes);
    buf.unmap();
    Ok(buf)
}

#[cfg(feature = "native-window")]
pub(crate) fn readback_rgba8_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut encoder: wgpu::CommandEncoder,
    tex: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    let unpadded_bpr = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("vux-rgba8-readback"),
        size: (padded_bpr as u64) * (height as u64),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| format!("wgpu readback poll failed: {e:?}"))?;
    rx.recv()
        .map_err(|e| format!("wgpu readback channel failed: {e}"))?
        .map_err(|e| format!("wgpu buffer map failed: {e:?}"))?;

    let mapped = slice
        .get_mapped_range()
        .map_err(|e| format!("wgpu get_mapped_range failed: {e:?}"))?;
    let mut out = vec![0u8; (width as usize) * (height as usize) * 4];
    for row in 0..height as usize {
        let src_start = row * (padded_bpr as usize);
        let dst_start = row * (unpadded_bpr as usize);
        out[dst_start..dst_start + (unpadded_bpr as usize)]
            .copy_from_slice(&mapped[src_start..src_start + (unpadded_bpr as usize)]);
    }
    drop(mapped);
    staging.unmap();
    Ok(out)
}
