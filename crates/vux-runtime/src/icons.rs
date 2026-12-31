//! Pure Analytical Vector Icon Library for `vux-runtime` (`VUX-SPEC-10`, `DIR-01`, `DIR-05`).
//!
//! Zero raster PNGs, zero icon bitmap fonts — every icon is defined as exact analytical
//! geometric commands in a normalized `[0, 24]^2` viewBox and compiles deterministically to BOTH:
//! - `vello_cpu::kurbo::BezPath` (Tier-1 Vello Solid & Wireframe rendering), and
//! - `vux_math::PathCmd` / polylines (Tier-0 `SceneGraph` lowering for SVG, HP-GL/2, 1-bit Flipper, Braille).

use serde::{Deserialize, Serialize};
use vello_cpu::kurbo::{
    Affine, BezPath, Circle, ParamCurve, ParamCurveArclen, PathSeg, Point, Shape,
};
use vux_math::MotionProfile;

/// Pure-vector icon micro-animation kind (`VUX-SPEC-13` §4.2.2, zero raster assets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum IconAnimKind {
    #[default]
    None,
    StrokeTrim,
    Pulse,
    Spin,
    MorphTo(VectorIconName),
}

/// Animated vector icon state (`progress` in `[0.0, 1.0]`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IconAnimation {
    pub kind: IconAnimKind,
    /// Normalized animation progress in `[0.0, 1.0]`.
    pub progress: f32,
    pub loop_mode: bool,
}

impl Default for IconAnimation {
    fn default() -> Self {
        Self {
            kind: IconAnimKind::None,
            progress: 1.0,
            loop_mode: false,
        }
    }
}

/// Built-in pure-vector icon catalog (`36` standard UI icons, 0 raster assets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VectorIconName {
    Check,
    Minus,
    Plus,
    Close,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    ChevronLeft,
    Search,
    Folder,
    FolderOpen,
    File,
    Home,
    ArrowUp,
    ArrowDown,
    Copy,
    Paste,
    Undo,
    Redo,
    Trash,
    Edit,
    Settings,
    Sun,
    Moon,
    Info,
    AlertTriangle,
    AlertCircle,
    CheckCircle,
    Menu,
    MoreVertical,
    Refresh,
    Sliders,
    Layers,
    Eye,
    EyeOff,
    Terminal,
}

impl VectorIconName {
    /// Complete ordered list of all built-in icons (used in exhaustive tests & showcase).
    pub const ALL: &'static [Self] = &[
        Self::Check,
        Self::Minus,
        Self::Plus,
        Self::Close,
        Self::ChevronRight,
        Self::ChevronDown,
        Self::ChevronUp,
        Self::ChevronLeft,
        Self::Search,
        Self::Folder,
        Self::FolderOpen,
        Self::File,
        Self::Home,
        Self::ArrowUp,
        Self::ArrowDown,
        Self::Copy,
        Self::Paste,
        Self::Undo,
        Self::Redo,
        Self::Trash,
        Self::Edit,
        Self::Settings,
        Self::Sun,
        Self::Moon,
        Self::Info,
        Self::AlertTriangle,
        Self::AlertCircle,
        Self::CheckCircle,
        Self::Menu,
        Self::MoreVertical,
        Self::Refresh,
        Self::Sliders,
        Self::Layers,
        Self::Eye,
        Self::EyeOff,
        Self::Terminal,
    ];

    pub fn parse_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "check" => Some(Self::Check),
            "minus" => Some(Self::Minus),
            "plus" => Some(Self::Plus),
            "close" | "x" => Some(Self::Close),
            "chevron_right" | "chevron-right" => Some(Self::ChevronRight),
            "chevron_down" | "chevron-down" => Some(Self::ChevronDown),
            "chevron_up" | "chevron-up" => Some(Self::ChevronUp),
            "chevron_left" | "chevron-left" => Some(Self::ChevronLeft),
            "search" => Some(Self::Search),
            "folder" => Some(Self::Folder),
            "folder_open" | "folder-open" => Some(Self::FolderOpen),
            "file" => Some(Self::File),
            "home" => Some(Self::Home),
            "arrow_up" | "arrow-up" => Some(Self::ArrowUp),
            "arrow_down" | "arrow-down" => Some(Self::ArrowDown),
            "copy" => Some(Self::Copy),
            "paste" => Some(Self::Paste),
            "undo" => Some(Self::Undo),
            "redo" => Some(Self::Redo),
            "trash" | "delete" => Some(Self::Trash),
            "edit" | "pencil" => Some(Self::Edit),
            "settings" | "gear" => Some(Self::Settings),
            "sun" => Some(Self::Sun),
            "moon" => Some(Self::Moon),
            "info" => Some(Self::Info),
            "alert_triangle" | "warning" => Some(Self::AlertTriangle),
            "alert_circle" | "error" => Some(Self::AlertCircle),
            "check_circle" | "success" => Some(Self::CheckCircle),
            "menu" => Some(Self::Menu),
            "more_vertical" | "more" => Some(Self::MoreVertical),
            "refresh" | "reload" => Some(Self::Refresh),
            "sliders" => Some(Self::Sliders),
            "layers" => Some(Self::Layers),
            "eye" => Some(Self::Eye),
            "eye_off" | "eye-off" => Some(Self::EyeOff),
            "terminal" => Some(Self::Terminal),
            _ => None,
        }
    }
}

/// Analytical path primitive in normalized `[0, 24]^2` icon coordinate space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IconCmd {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    QuadTo(f64, f64, f64, f64),
    Circle(f64, f64, f64),
    Close,
}

/// Returns exact analytical stroke geometry for any [`VectorIconName`] in `[0, 24]^2`.
pub fn icon_commands(icon: VectorIconName) -> &'static [IconCmd] {
    use IconCmd::*;
    match icon {
        VectorIconName::Check => &[MoveTo(4.5, 12.5), LineTo(9.5, 17.5), LineTo(19.5, 6.5)],
        VectorIconName::Minus => &[MoveTo(5.0, 12.0), LineTo(19.0, 12.0)],
        VectorIconName::Plus => &[
            MoveTo(12.0, 5.0),
            LineTo(12.0, 19.0),
            MoveTo(5.0, 12.0),
            LineTo(19.0, 12.0),
        ],
        VectorIconName::Close => &[
            MoveTo(6.0, 6.0),
            LineTo(18.0, 18.0),
            MoveTo(18.0, 6.0),
            LineTo(6.0, 18.0),
        ],
        VectorIconName::ChevronRight => &[MoveTo(9.0, 6.0), LineTo(15.0, 12.0), LineTo(9.0, 18.0)],
        VectorIconName::ChevronDown => &[MoveTo(6.0, 9.0), LineTo(12.0, 15.0), LineTo(18.0, 9.0)],
        VectorIconName::ChevronUp => &[MoveTo(6.0, 15.0), LineTo(12.0, 9.0), LineTo(18.0, 15.0)],
        VectorIconName::ChevronLeft => &[MoveTo(15.0, 6.0), LineTo(9.0, 12.0), LineTo(15.0, 18.0)],
        VectorIconName::Search => &[
            Circle(10.5, 10.5, 6.0),
            MoveTo(15.0, 15.0),
            LineTo(20.0, 20.0),
        ],
        VectorIconName::Folder => &[
            MoveTo(3.0, 6.0),
            LineTo(9.5, 6.0),
            LineTo(11.5, 8.5),
            LineTo(21.0, 8.5),
            LineTo(21.0, 19.0),
            LineTo(3.0, 19.0),
            Close,
        ],
        VectorIconName::FolderOpen => &[
            MoveTo(3.0, 6.0),
            LineTo(9.0, 6.0),
            LineTo(11.0, 8.5),
            LineTo(19.5, 8.5),
            LineTo(19.5, 11.5),
            MoveTo(3.0, 6.0),
            LineTo(3.0, 19.0),
            LineTo(19.0, 19.0),
            LineTo(21.5, 11.5),
            LineTo(6.0, 11.5),
            LineTo(3.0, 19.0),
        ],
        VectorIconName::File => &[
            MoveTo(6.0, 3.0),
            LineTo(14.0, 3.0),
            LineTo(18.5, 7.5),
            LineTo(18.5, 21.0),
            LineTo(6.0, 21.0),
            Close,
            MoveTo(14.0, 3.0),
            LineTo(14.0, 7.5),
            LineTo(18.5, 7.5),
        ],
        VectorIconName::Home => &[
            MoveTo(3.5, 11.5),
            LineTo(12.0, 4.0),
            LineTo(20.5, 11.5),
            MoveTo(6.0, 10.0),
            LineTo(6.0, 20.0),
            LineTo(18.0, 20.0),
            LineTo(18.0, 10.0),
        ],
        VectorIconName::ArrowUp => &[
            MoveTo(12.0, 19.0),
            LineTo(12.0, 5.0),
            MoveTo(6.5, 10.5),
            LineTo(12.0, 5.0),
            LineTo(17.5, 10.5),
        ],
        VectorIconName::ArrowDown => &[
            MoveTo(12.0, 5.0),
            LineTo(12.0, 19.0),
            MoveTo(6.5, 13.5),
            LineTo(12.0, 19.0),
            LineTo(17.5, 13.5),
        ],
        VectorIconName::Copy => &[
            MoveTo(9.0, 9.0),
            LineTo(20.0, 9.0),
            LineTo(20.0, 20.0),
            LineTo(9.0, 20.0),
            Close,
            MoveTo(15.0, 9.0),
            LineTo(15.0, 4.0),
            LineTo(4.0, 4.0),
            LineTo(4.0, 15.0),
            LineTo(9.0, 15.0),
        ],
        VectorIconName::Paste => &[
            MoveTo(8.5, 4.5),
            LineTo(15.5, 4.5),
            LineTo(15.5, 7.5),
            LineTo(8.5, 7.5),
            Close,
            MoveTo(15.5, 6.0),
            LineTo(19.0, 6.0),
            LineTo(19.0, 20.5),
            LineTo(5.0, 20.5),
            LineTo(5.0, 6.0),
            LineTo(8.5, 6.0),
        ],
        VectorIconName::Undo => &[
            MoveTo(9.0, 7.0),
            LineTo(4.5, 11.0),
            LineTo(9.0, 15.0),
            MoveTo(5.0, 11.0),
            LineTo(15.5, 11.0),
            QuadTo(20.0, 11.0, 20.0, 15.5),
            QuadTo(20.0, 19.0, 15.5, 19.0),
            LineTo(12.0, 19.0),
        ],
        VectorIconName::Redo => &[
            MoveTo(15.0, 7.0),
            LineTo(19.5, 11.0),
            LineTo(15.0, 15.0),
            MoveTo(19.0, 11.0),
            LineTo(8.5, 11.0),
            QuadTo(4.0, 11.0, 4.0, 15.5),
            QuadTo(4.0, 19.0, 8.5, 19.0),
            LineTo(12.0, 19.0),
        ],
        VectorIconName::Trash => &[
            MoveTo(4.0, 6.5),
            LineTo(20.0, 6.5),
            MoveTo(9.0, 6.5),
            LineTo(9.0, 4.0),
            LineTo(15.0, 4.0),
            LineTo(15.0, 6.5),
            MoveTo(6.5, 6.5),
            LineTo(7.5, 20.0),
            LineTo(16.5, 20.0),
            LineTo(17.5, 6.5),
            MoveTo(10.0, 10.5),
            LineTo(10.0, 16.5),
            MoveTo(14.0, 10.5),
            LineTo(14.0, 16.5),
        ],
        VectorIconName::Edit => &[
            MoveTo(4.0, 20.0),
            LineTo(8.5, 19.0),
            LineTo(19.5, 8.0),
            LineTo(16.0, 4.5),
            LineTo(5.0, 15.5),
            Close,
            MoveTo(13.5, 7.0),
            LineTo(17.0, 10.5),
        ],
        VectorIconName::Settings => &[
            Circle(12.0, 12.0, 3.5),
            Circle(12.0, 12.0, 7.5),
            MoveTo(12.0, 2.5),
            LineTo(12.0, 4.5),
            MoveTo(12.0, 19.5),
            LineTo(12.0, 21.5),
            MoveTo(2.5, 12.0),
            LineTo(4.5, 12.0),
            MoveTo(19.5, 12.0),
            LineTo(21.5, 12.0),
        ],
        VectorIconName::Sun => &[
            Circle(12.0, 12.0, 4.2),
            MoveTo(12.0, 2.5),
            LineTo(12.0, 5.0),
            MoveTo(12.0, 19.0),
            LineTo(12.0, 21.5),
            MoveTo(2.5, 12.0),
            LineTo(5.0, 12.0),
            MoveTo(19.0, 12.0),
            LineTo(21.5, 12.0),
            MoveTo(5.2, 5.2),
            LineTo(7.0, 7.0),
            MoveTo(17.0, 17.0),
            LineTo(18.8, 18.8),
            MoveTo(18.8, 5.2),
            LineTo(17.0, 7.0),
            MoveTo(7.0, 17.0),
            LineTo(5.2, 18.8),
        ],
        VectorIconName::Moon => &[
            MoveTo(19.5, 14.5),
            QuadTo(13.5, 16.5, 9.8, 12.8),
            QuadTo(6.2, 9.0, 9.5, 4.0),
            QuadTo(4.0, 5.5, 4.0, 12.0),
            QuadTo(4.0, 19.5, 12.0, 19.5),
            QuadTo(17.0, 19.5, 19.5, 14.5),
            Close,
        ],
        VectorIconName::Info => &[
            Circle(12.0, 12.0, 8.8),
            MoveTo(12.0, 11.0),
            LineTo(12.0, 16.5),
            Circle(12.0, 7.8, 0.8),
        ],
        VectorIconName::AlertTriangle => &[
            MoveTo(12.0, 3.5),
            LineTo(21.0, 19.5),
            LineTo(3.0, 19.5),
            Close,
            MoveTo(12.0, 9.5),
            LineTo(12.0, 14.2),
            Circle(12.0, 16.8, 0.7),
        ],
        VectorIconName::AlertCircle => &[
            Circle(12.0, 12.0, 8.8),
            MoveTo(12.0, 7.5),
            LineTo(12.0, 13.0),
            Circle(12.0, 16.2, 0.8),
        ],
        VectorIconName::CheckCircle => &[
            Circle(12.0, 12.0, 8.8),
            MoveTo(8.0, 12.2),
            LineTo(10.8, 15.0),
            LineTo(16.2, 9.2),
        ],
        VectorIconName::Menu => &[
            MoveTo(4.0, 6.5),
            LineTo(20.0, 6.5),
            MoveTo(4.0, 12.0),
            LineTo(20.0, 12.0),
            MoveTo(4.0, 17.5),
            LineTo(20.0, 17.5),
        ],
        VectorIconName::MoreVertical => &[
            Circle(12.0, 5.5, 1.3),
            Circle(12.0, 12.0, 1.3),
            Circle(12.0, 18.5, 1.3),
        ],
        VectorIconName::Refresh => &[
            MoveTo(19.0, 8.5),
            QuadTo(16.5, 4.0, 11.5, 4.5),
            QuadTo(5.0, 5.2, 4.8, 12.0),
            QuadTo(5.0, 18.8, 12.0, 19.2),
            QuadTo(16.8, 19.5, 19.0, 15.5),
            MoveTo(19.2, 4.5),
            LineTo(19.2, 8.8),
            LineTo(15.0, 8.8),
        ],
        VectorIconName::Sliders => &[
            MoveTo(4.0, 7.0),
            LineTo(20.0, 7.0),
            Circle(9.0, 7.0, 2.0),
            MoveTo(4.0, 12.0),
            LineTo(20.0, 12.0),
            Circle(15.0, 12.0, 2.0),
            MoveTo(4.0, 17.0),
            LineTo(20.0, 17.0),
            Circle(10.5, 17.0, 2.0),
        ],
        VectorIconName::Layers => &[
            MoveTo(12.0, 3.5),
            LineTo(21.0, 8.5),
            LineTo(12.0, 13.5),
            LineTo(3.0, 8.5),
            Close,
            MoveTo(3.0, 13.0),
            LineTo(12.0, 18.0),
            LineTo(21.0, 13.0),
            MoveTo(3.0, 16.5),
            LineTo(12.0, 21.0),
            LineTo(21.0, 16.5),
        ],
        VectorIconName::Eye => &[
            MoveTo(2.5, 12.0),
            QuadTo(12.0, 4.0, 21.5, 12.0),
            QuadTo(12.0, 20.0, 2.5, 12.0),
            Circle(12.0, 12.0, 3.0),
        ],
        VectorIconName::EyeOff => &[
            MoveTo(2.5, 12.0),
            QuadTo(12.0, 4.0, 21.5, 12.0),
            QuadTo(12.0, 20.0, 2.5, 12.0),
            MoveTo(4.0, 4.0),
            LineTo(20.0, 20.0),
        ],
        VectorIconName::Terminal => &[
            MoveTo(4.5, 7.0),
            LineTo(10.0, 12.0),
            LineTo(4.5, 17.0),
            MoveTo(11.5, 17.0),
            LineTo(19.5, 17.0),
        ],
    }
}

/// Converts any [`VectorIconName`] into a `kurbo::BezPath` positioned at `(ox, oy)` scaled to `size`.
pub fn icon_to_bezpath(icon: VectorIconName, ox: f64, oy: f64, size: f64) -> BezPath {
    let s = if size.is_finite() && size > 0.0 {
        size / 24.0
    } else {
        1.0
    };
    let mut path = BezPath::new();
    for &cmd in icon_commands(icon) {
        match cmd {
            IconCmd::MoveTo(x, y) => path.move_to((ox + x * s, oy + y * s)),
            IconCmd::LineTo(x, y) => path.line_to((ox + x * s, oy + y * s)),
            IconCmd::QuadTo(cx, cy, x, y) => {
                path.quad_to((ox + cx * s, oy + cy * s), (ox + x * s, oy + y * s));
            }
            IconCmd::Circle(cx, cy, r) => {
                let cpath = Circle::new((ox + cx * s, oy + cy * s), (r * s).max(0.25)).to_path(0.1);
                for el in cpath.elements() {
                    path.push(*el);
                }
            }
            IconCmd::Close => path.close_path(),
        }
    }
    path
}

/// Analytical arclength sub-path trimmer on `kurbo::BezPath` (0 raster assets, Wireframe-compatible).
pub fn trim_bezpath(path: &BezPath, start: f64, end: f64) -> BezPath {
    let s = if start.is_finite() {
        start.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let e = if end.is_finite() {
        end.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if e <= s + 1.0e-9 {
        return BezPath::new();
    }
    if s <= 1.0e-9 && e >= 1.0 - 1.0e-9 {
        return path.clone();
    }

    let segs: Vec<(PathSeg, f64)> = path
        .segments()
        .map(|seg| (seg, seg.arclen(1.0e-3).max(0.0)))
        .collect();
    let total_len: f64 = segs.iter().map(|(_, l)| *l).sum();
    if !total_len.is_finite() || total_len <= 1.0e-9 {
        return BezPath::new();
    }

    let start_len = s * total_len;
    let end_len = e * total_len;
    let mut out = BezPath::new();
    let mut cursor = 0.0;
    let mut last_pt: Option<Point> = None;

    for (seg, len) in segs {
        let seg_start = cursor;
        let seg_end = cursor + len;
        cursor = seg_end;
        if len <= 1.0e-9 || seg_end <= start_len || seg_start >= end_len {
            continue;
        }
        let t0 = ((start_len - seg_start) / len).clamp(0.0, 1.0);
        let t1 = ((end_len - seg_start) / len).clamp(0.0, 1.0);
        if t1 <= t0 + 1.0e-9 {
            continue;
        }
        let sub = seg.subsegment(t0..t1);
        let sub_start = sub.start();
        let need_move = match last_pt {
            Some(prev) => (prev - sub_start).hypot() > 1.0e-3,
            None => true,
        };
        if need_move {
            out.move_to(sub_start);
        }
        match sub {
            PathSeg::Line(l) => out.line_to(l.p1),
            PathSeg::Quad(q) => out.quad_to(q.p1, q.p2),
            PathSeg::Cubic(c) => out.curve_to(c.p1, c.p2, c.p3),
        }
        last_pt = Some(sub.end());
    }
    out
}

fn sample_bezpath_uniform(path: &BezPath, n: usize) -> Vec<Point> {
    let segs: Vec<(PathSeg, f64)> = path
        .segments()
        .map(|seg| (seg, seg.arclen(1.0e-3).max(0.0)))
        .collect();
    let total_len: f64 = segs.iter().map(|(_, l)| *l).sum();
    if segs.is_empty() || total_len <= 1.0e-9 {
        return Vec::new();
    }
    let count = n.max(2);
    let mut pts = Vec::with_capacity(count);
    for i in 0..count {
        let target = (i as f64 / ((count - 1) as f64)) * total_len;
        let mut acc = 0.0;
        let mut chosen = segs[segs.len() - 1].0.end();
        for &(seg, len) in &segs {
            if len <= 1.0e-9 {
                continue;
            }
            if target <= acc + len || (acc + len - total_len).abs() <= 1.0e-9 {
                let t = ((target - acc) / len).clamp(0.0, 1.0);
                chosen = seg.eval(t);
                break;
            }
            acc += len;
        }
        pts.push(chosen);
    }
    pts
}

/// Deterministic animated icon path generator (`StrokeTrim`, `Pulse`, `Spin`, `MorphTo`).
///
/// Under [`MotionProfile::Still`], deterministically resolves to static endpoint (`progress = 1.0`).
pub fn animated_icon_to_bezpath(
    icon: VectorIconName,
    anim: IconAnimation,
    ox: f64,
    oy: f64,
    size: f64,
    profile: MotionProfile,
) -> BezPath {
    let s = if size.is_finite() && size > 0.0 {
        size
    } else {
        24.0
    };
    let p = if profile == MotionProfile::Still {
        1.0
    } else if anim.progress.is_finite() {
        (anim.progress as f64).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let cx = ox + s * 0.5;
    let cy = oy + s * 0.5;

    match anim.kind {
        IconAnimKind::None => icon_to_bezpath(icon, ox, oy, s),
        IconAnimKind::StrokeTrim => {
            let base = icon_to_bezpath(icon, ox, oy, s);
            trim_bezpath(&base, 0.0, p)
        }
        IconAnimKind::Pulse => {
            let mut base = icon_to_bezpath(icon, ox, oy, s);
            if profile == MotionProfile::Still {
                return base;
            }
            let amp = if profile == MotionProfile::Reduce {
                0.06
            } else {
                0.14
            };
            let scale = 1.0 + amp * (p * core::f64::consts::PI).sin();
            let xform = Affine::translate((cx, cy))
                * Affine::scale(scale)
                * Affine::translate((-cx, -cy));
            base.apply_affine(xform);
            base
        }
        IconAnimKind::Spin => {
            let mut base = icon_to_bezpath(icon, ox, oy, s);
            if profile == MotionProfile::Still {
                return base;
            }
            let angle = if profile == MotionProfile::Reduce {
                0.0
            } else {
                p * core::f64::consts::TAU
            };
            if angle.abs() > 1.0e-9 {
                let xform = Affine::translate((cx, cy))
                    * Affine::rotate(angle)
                    * Affine::translate((-cx, -cy));
                base.apply_affine(xform);
            }
            base
        }
        IconAnimKind::MorphTo(target) => {
            if p >= 0.999 {
                return icon_to_bezpath(target, ox, oy, s);
            }
            if p <= 0.001 {
                return icon_to_bezpath(icon, ox, oy, s);
            }
            let a = icon_to_bezpath(icon, ox, oy, s);
            let b = icon_to_bezpath(target, ox, oy, s);
            let pts_a = sample_bezpath_uniform(&a, 24);
            let pts_b = sample_bezpath_uniform(&b, 24);
            if pts_a.len() != pts_b.len() || pts_a.is_empty() {
                return b;
            }
            let mut morphed = BezPath::new();
            for (i, (pa, pb)) in pts_a.iter().zip(pts_b.iter()).enumerate() {
                let pt = Point::new(pa.x + (pb.x - pa.x) * p, pa.y + (pb.y - pa.y) * p);
                if i == 0 {
                    morphed.move_to(pt);
                } else {
                    morphed.line_to(pt);
                }
            }
            morphed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_36_vector_icons_compile_to_non_empty_finite_bezpaths() {
        assert_eq!(VectorIconName::ALL.len(), 36);
        for &icon in VectorIconName::ALL {
            let p = icon_to_bezpath(icon, 10.0, 20.0, 18.0);
            assert!(!p.elements().is_empty(), "icon {icon:?} produced empty path");
            let bb = p.bounding_box();
            assert!(
                bb.x0.is_finite() && bb.y0.is_finite() && bb.x1.is_finite() && bb.y1.is_finite(),
                "icon {icon:?} produced non-finite bounds"
            );
        }
    }

    #[test]
    fn animated_icon_stroke_trim_and_still_profile_are_deterministic() {
        let full = icon_to_bezpath(VectorIconName::Check, 0.0, 0.0, 24.0);
        let half = animated_icon_to_bezpath(
            VectorIconName::Check,
            IconAnimation {
                kind: IconAnimKind::StrokeTrim,
                progress: 0.5,
                loop_mode: false,
            },
            0.0,
            0.0,
            24.0,
            MotionProfile::Full,
        );
        let still = animated_icon_to_bezpath(
            VectorIconName::Check,
            IconAnimation {
                kind: IconAnimKind::StrokeTrim,
                progress: 0.25,
                loop_mode: false,
            },
            0.0,
            0.0,
            24.0,
            MotionProfile::Still,
        );
        let full_len: f64 = full.segments().map(|s| s.arclen(1e-3)).sum();
        let half_len: f64 = half.segments().map(|s| s.arclen(1e-3)).sum();
        let still_len: f64 = still.segments().map(|s| s.arclen(1e-3)).sum();
        assert!((half_len - full_len * 0.5).abs() < 0.5);
        assert!((still_len - full_len).abs() < 1e-4);

        let morphed = animated_icon_to_bezpath(
            VectorIconName::Plus,
            IconAnimation {
                kind: IconAnimKind::MorphTo(VectorIconName::Close),
                progress: 0.5,
                loop_mode: false,
            },
            4.0,
            4.0,
            24.0,
            MotionProfile::Full,
        );
        assert!(!morphed.elements().is_empty());
    }
}
