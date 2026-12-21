//! Retained UI Tree IR for `vux-runtime` (`VUX-SPEC-09` ADR-20).
//!
//! Bridges both native Rust builders, VUX-DSL compiled worlds (`from_dsl_world`), and
//! GenUI (A2UI v1.0 / AG-UI) component trees into a unified Flexbox/Grid + OKLCH + A11y IR.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use vux_math::splat::{GaussianSplat2D, GaussianSplat3D, SplatRenderMode};
use vux_math::{Camera3D, OklchColor, Vec2, Vec3, linear_srgb_to_srgb8, oklch_to_linear_srgb_clamped};

use crate::icons::VectorIconName;
use crate::keymap::{CursorHint, KeyCode, Modifiers};
use crate::text_edit::{TextBuffer, char_index_to_byte};
use crate::theme::ThemeKind;

/// Unique node identifier within a [`UiTree`].
pub type UiNodeId = u64;

/// Converts an `OklchColor` deterministically into sRGB8 `[r, g, b, a]` via `vux-math`.
pub fn oklch_to_srgb_u8(c: OklchColor) -> [u8; 4] {
    match oklch_to_linear_srgb_clamped(c) {
        Ok(lin) => {
            let s = linear_srgb_to_srgb8(lin);
            [s.r, s.g, s.b, s.a]
        }
        Err(_) => [128, 128, 128, 255],
    }
}

/// Dimension unit supporting `auto`, exact pixels, and true containing-block percentages.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum SizeLength {
    #[default]
    Auto,
    Px(f32),
    Percent(f32),
}

/// Flexbox/Grid container direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Direction {
    #[default]
    Column,
    Row,
    Grid { columns: u16 },
}

/// Cross-axis alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AlignMode {
    #[default]
    Stretch,
    Start,
    Center,
    End,
}

/// Main-axis justification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum JustifyMode {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
}

/// Text alignment inside a text run or button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextAlignMode {
    #[default]
    Start,
    Center,
    End,
}

/// Real CSS Flexbox & CSS Grid style properties lowered directly into `taffy::Style`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutStyle {
    pub direction: Direction,
    pub wrap: bool,
    pub width: SizeLength,
    pub height: SizeLength,
    pub min_width: SizeLength,
    pub min_height: SizeLength,
    pub max_width: SizeLength,
    pub max_height: SizeLength,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub gap: f32,
    pub padding: [f32; 4], // top, right, bottom, left
    pub margin: [f32; 4],  // top, right, bottom, left
    pub align_items: AlignMode,
    pub justify_content: JustifyMode,
    pub clip_overflow: bool,
    #[serde(default)]
    pub grid_col_span: Option<u16>,
    #[serde(default)]
    pub grid_col_start: Option<u16>,
    #[serde(default)]
    pub row_gap: Option<f32>,
    #[serde(default)]
    pub column_gap: Option<f32>,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            direction: Direction::Column,
            wrap: false,
            width: SizeLength::Auto,
            height: SizeLength::Auto,
            min_width: SizeLength::Auto,
            min_height: SizeLength::Auto,
            max_width: SizeLength::Auto,
            max_height: SizeLength::Auto,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            gap: 0.0,
            padding: [0.0; 4],
            margin: [0.0; 4],
            align_items: AlignMode::Stretch,
            justify_content: JustifyMode::Start,
            clip_overflow: false,
            grid_col_span: None,
            grid_col_start: None,
            row_gap: None,
            column_gap: None,
        }
    }
}

/// Two-stop linear gradient in sRGB8 (converted from OKLCH).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GradientPaint {
    pub start: [u8; 4],
    pub end: [u8; 4],
    pub angle_deg: f32,
}

/// Visual paint specification rendered by `vello_cpu` / GPU Vello.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaintSpec {
    pub background: Option<[u8; 4]>,
    pub gradient: Option<GradientPaint>,
    pub border_color: Option<[u8; 4]>,
    pub border_width: f32,
    pub corner_radius: f32,
    pub opacity: f32,
    pub shadow_blur: f32,
    pub shadow_offset_y: f32,
    pub shadow_color: Option<[u8; 4]>,
}

impl Default for PaintSpec {
    fn default() -> Self {
        Self {
            background: None,
            gradient: None,
            border_color: None,
            border_width: 0.0,
            corner_radius: 0.0,
            opacity: 1.0,
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
            shadow_color: None,
        }
    }
}

/// Typography style lowered directly into `parley` (`FontStack`, `FontWeight`, `FontSize`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub family: String,
    pub font_size: f32,
    pub weight: f32,
    pub color: [u8; 4],
    pub line_height: f32,
    pub align: TextAlignMode,
    pub wrap: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            family: String::from("sans-serif"),
            font_size: 15.0,
            weight: 400.0,
            color: [236, 240, 248, 255],
            line_height: 1.35,
            align: TextAlignMode::Start,
            wrap: true,
        }
    }
}

/// ARIA live-region politeness level mapped to `accesskit::Live` (`VUX-STRESS-02`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AriaLive {
    #[default]
    Off,
    Polite,
    Assertive,
}

/// Semantic Accessibility properties compiled into `accesskit::Node`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct A11yProps {
    pub label: Option<String>,
    pub description: Option<String>,
    pub disabled: bool,
    pub focused: bool,
    #[serde(default)]
    pub live: AriaLive,
}

/// Source backing a [`UiNodeKind::SplatViewport`] node.
#[derive(Debug, Clone, PartialEq)]
pub enum SplatSourceRef {
    Procedural(Vec<GaussianSplat3D>),
    Procedural2D(Vec<GaussianSplat2D>),
    AssetUri(String),
}

impl Default for SplatSourceRef {
    fn default() -> Self {
        Self::Procedural(Vec::new())
    }
}

#[derive(Serialize, Deserialize)]
struct Splat3DDto {
    center: [f64; 3],
    scale: [f64; 3],
    rot_quat: [f64; 4],
    opacity: f64,
    color: [f64; 4],
    sh_offset: u32,
    sh_degree: u8,
    cluster_id: u32,
}

#[derive(Serialize, Deserialize)]
struct Splat2DDto {
    center: [f64; 2],
    inv_cov_upper: [f64; 3],
    opacity: f64,
    color: [f64; 4],
}

#[derive(Serialize, Deserialize)]
enum SplatSourceRefDto {
    Procedural(Vec<Splat3DDto>),
    Procedural2D(Vec<Splat2DDto>),
    AssetUri(String),
}

impl Serialize for SplatSourceRef {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let dto = match self {
            Self::Procedural(items) => SplatSourceRefDto::Procedural(
                items
                    .iter()
                    .map(|s| Splat3DDto {
                        center: [s.center.x, s.center.y, s.center.z],
                        scale: [s.scale.x, s.scale.y, s.scale.z],
                        rot_quat: s.rot_quat,
                        opacity: s.opacity,
                        color: [s.color.l, s.color.c, s.color.h, s.color.a],
                        sh_offset: s.sh_offset,
                        sh_degree: s.sh_degree,
                        cluster_id: s.cluster_id,
                    })
                    .collect(),
            ),
            Self::Procedural2D(items) => SplatSourceRefDto::Procedural2D(
                items
                    .iter()
                    .map(|s| Splat2DDto {
                        center: [s.center.x, s.center.y],
                        inv_cov_upper: s.inv_cov_upper,
                        opacity: s.opacity,
                        color: [s.color.l, s.color.c, s.color.h, s.color.a],
                    })
                    .collect(),
            ),
            Self::AssetUri(uri) => SplatSourceRefDto::AssetUri(uri.clone()),
        };
        dto.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SplatSourceRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let dto = SplatSourceRefDto::deserialize(deserializer)?;
        match dto {
            SplatSourceRefDto::Procedural(items) => {
                let mut out = Vec::with_capacity(items.len());
                for s in items {
                    out.push(GaussianSplat3D {
                        center: Vec3::new(s.center[0], s.center[1], s.center[2]),
                        scale: Vec3::new(s.scale[0], s.scale[1], s.scale[2]),
                        rot_quat: s.rot_quat,
                        opacity: s.opacity,
                        color: OklchColor::new(s.color[0], s.color[1], s.color[2], s.color[3]),
                        sh_offset: s.sh_offset,
                        sh_degree: s.sh_degree,
                        cluster_id: s.cluster_id,
                    });
                }
                Ok(Self::Procedural(out))
            }
            SplatSourceRefDto::Procedural2D(items) => {
                let mut out = Vec::with_capacity(items.len());
                for s in items {
                    out.push(GaussianSplat2D {
                        center: Vec2::new(s.center[0], s.center[1]),
                        inv_cov_upper: s.inv_cov_upper,
                        opacity: s.opacity,
                        color: OklchColor::new(s.color[0], s.color[1], s.color[2], s.color[3]),
                    });
                }
                Ok(Self::Procedural2D(out))
            }
            SplatSourceRefDto::AssetUri(uri) => Ok(Self::AssetUri(uri)),
        }
    }
}

mod splat_mode_serde {
    use super::*;

    pub fn serialize<S: Serializer>(mode: &SplatRenderMode, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(mode.as_str())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<SplatRenderMode, D::Error> {
        let s = String::deserialize(deserializer)?;
        SplatRenderMode::parse_mode(&s)
            .map_err(|_| serde::de::Error::custom(format!("unknown SplatRenderMode '{s}'")))
    }
}

/// Camera configuration for a [`UiNodeKind::SplatViewport`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SplatCamera {
    pub eye: [f64; 3],
    pub target: [f64; 3],
    pub up: [f64; 3],
    pub fov_y_rad: f64,
    pub z_near: f64,
    pub z_far: f64,
    pub orthographic: bool,
}

impl Default for SplatCamera {
    fn default() -> Self {
        Self {
            eye: [0.0, 0.0, 5.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_rad: core::f64::consts::FRAC_PI_3,
            z_near: 0.1,
            z_far: 100.0,
            orthographic: false,
        }
    }
}

impl SplatCamera {
    /// Converts this camera specification into a Tier 0 [`vux_math::Camera3D`].
    pub fn to_camera3d(&self) -> Camera3D {
        Camera3D {
            eye: Vec3::new(self.eye[0], self.eye[1], self.eye[2]),
            target: Vec3::new(self.target[0], self.target[1], self.target[2]),
            up: Vec3::new(self.up[0], self.up[1], self.up[2]),
            fov_y_rad: self.fov_y_rad,
            z_near: self.z_near,
            z_far: self.z_far,
            zoom: 1.0,
            orthographic: self.orthographic,
        }
    }
}

/// Accessibility summary and peak luminance estimate for a [`UiNodeKind::SplatViewport`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SplatAccessibilitySummary {
    pub summary: String,
    pub peak_luma_upper_bound: f32,
}

/// Semantic cluster landmark exposed as `Role::GraphicsObject` under `Role::GraphicsDocument`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplatClusterLandmark {
    pub id: u32,
    pub label: String,
    pub centroid: [f64; 3],
    pub spread_1sigma: [f64; 3],
    pub sample_count: u32,
}

/// Typed column specification for a virtualized pure-vector [`UiNodeKind::Table`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableColumn {
    pub title: String,
    pub width: f32,
    pub sortable: bool,
    pub align: TextAlignMode,
}

impl TableColumn {
    pub fn new(title: impl Into<String>, width: f32) -> Self {
        Self {
            title: title.into(),
            width,
            sortable: true,
            align: TextAlignMode::Start,
        }
    }
}

/// Hierarchical item inside a pure-vector [`UiNodeKind::TreeView`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TreeItem {
    pub id: String,
    pub label: String,
    pub depth: u16,
    pub has_children: bool,
    pub expanded: bool,
    pub icon: Option<VectorIconName>,
}

/// Single action entry inside a [`UiNodeKind::MenuBar`] or [`UiNodeKind::ContextMenu`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MenuItemSpec {
    pub id: String,
    pub label: String,
    pub shortcut: Option<String>,
    pub icon: Option<VectorIconName>,
    pub disabled: bool,
    pub separator: bool,
}

impl MenuItemSpec {
    pub fn action(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shortcut: None,
            icon: None,
            disabled: false,
            separator: false,
        }
    }

    pub fn separator() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            shortcut: None,
            icon: None,
            disabled: true,
            separator: true,
        }
    }
}

/// Top-level dropdown menu inside a [`UiNodeKind::MenuBar`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MenuSpec {
    pub title: String,
    pub items: Vec<MenuItemSpec>,
}

/// Semantic severity of a pure-vector toast notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ToastLevel {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

/// Single notification entry in a [`UiNodeKind::ToastStack`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToastItem {
    pub id: String,
    pub title: String,
    pub message: String,
    pub level: ToastLevel,
    pub dismissible: bool,
}

/// Pure-vector analytical chart visualization variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VectorChartKind {
    #[default]
    Sparkline,
    Line,
    Bar,
    Gauge,
}

/// Pure analytical vector draw command for [`UiNodeKind::VectorCanvas`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VectorDrawCmd {
    Line {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: [u8; 4],
        width: f32,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: Option<[u8; 4]>,
        stroke: Option<[u8; 4]>,
        stroke_width: f32,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        fill: Option<[u8; 4]>,
        stroke: Option<[u8; 4]>,
        stroke_width: f32,
    },
    Polyline {
        points: Vec<[f32; 2]>,
        color: [u8; 4],
        width: f32,
        closed: bool,
    },
    CubicBezier {
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        p3: [f32; 2],
        color: [u8; 4],
        width: f32,
    },
    /// Filled and/or stroked analytical 2D polygon (`points.len() >= 3`).
    Polygon {
        points: Vec<[f32; 2]>,
        fill: Option<[u8; 4]>,
        stroke: Option<[u8; 4]>,
        stroke_width: f32,
    },
    /// Pure-vector analytical text label rendered inside a [`UiNodeKind::VectorCanvas`].
    Text {
        x: f32,
        y: f32,
        text: String,
        font_size: f32,
        color: [u8; 4],
        align_center: bool,
    },
}

/// Entry displayed inside a 100% pure-vector [`UiNodeKind::FileBrowser`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileBrowserEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

/// Widget semantics with real interactive state (`VUX-SPEC-10` — 100% pure analytical vectors).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UiNodeKind {
    Container,
    Card,
    Text {
        content: String,
    },
    Button {
        label: String,
        action_id: String,
    },
    Input {
        value: String,
        placeholder: String,
        caret: usize,
        focused: bool,
    },
    Textarea {
        buffer: TextBuffer,
        placeholder: String,
        focused: bool,
        rows: u16,
    },
    NumberInput {
        label: String,
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        decimals: u8,
    },
    Checkbox {
        label: String,
        checked: bool,
    },
    Switch {
        label: String,
        checked: bool,
    },
    RadioGroup {
        label: String,
        options: Vec<String>,
        selected: usize,
        horizontal: bool,
    },
    Slider {
        label: String,
        value: f64,
        min: f64,
        max: f64,
    },
    Select {
        label: String,
        options: Vec<String>,
        selected: Option<usize>,
        placeholder: String,
        open: bool,
    },
    Combobox {
        label: String,
        options: Vec<String>,
        selected: Option<usize>,
        query: String,
        placeholder: String,
        open: bool,
    },
    ColorPicker {
        label: String,
        l: f64,
        c: f64,
        h_deg: f64,
        alpha: f64,
    },
    Tabs {
        tabs: Vec<String>,
        active: usize,
    },
    Table {
        columns: Vec<TableColumn>,
        rows: Vec<Vec<String>>,
        sort_col: Option<usize>,
        sort_asc: bool,
        selected_row: Option<usize>,
        scroll_y: f32,
        row_height: f32,
    },
    TreeView {
        items: Vec<TreeItem>,
        selected: Option<String>,
        scroll_y: f32,
    },
    Accordion {
        title: String,
        expanded: bool,
    },
    SplitPane {
        horizontal: bool,
        ratio: f32,
        min_ratio: f32,
        max_ratio: f32,
    },
    MenuBar {
        menus: Vec<MenuSpec>,
        open_menu: Option<usize>,
    },
    ContextMenu {
        items: Vec<MenuItemSpec>,
        open: bool,
        anchor_x: f32,
        anchor_y: f32,
    },
    Popover {
        title: String,
        open: bool,
        anchor_x: f32,
        anchor_y: f32,
    },
    Tooltip {
        text: String,
        visible: bool,
        anchor_x: f32,
        anchor_y: f32,
    },
    ToastStack {
        toasts: Vec<ToastItem>,
    },
    Progress {
        value: f64,
        max: f64,
    },
    Spinner {
        label: String,
        phase_rad: f32,
    },
    Badge {
        label: String,
    },
    Divider,
    VectorIcon {
        icon: VectorIconName,
        size: f32,
        stroke_width: f32,
        color: [u8; 4],
    },
    VectorChart {
        kind: VectorChartKind,
        title: String,
        series: Vec<f64>,
        labels: Vec<String>,
        accent: [u8; 4],
    },
    VectorCanvas {
        commands: Vec<VectorDrawCmd>,
    },
    FileBrowser {
        current_dir: String,
        entries: Vec<FileBrowserEntry>,
        selected: Option<usize>,
        filter: String,
        scroll_y: f32,
    },
    ScrollView {
        scroll_y: f32,
    },
    /// Top-layer modal overlay: ALWAYS rendered strictly AFTER normal layers with backdrop scrim,
    /// mathematically eliminating background text bleed-through.
    Modal {
        title: String,
        open: bool,
        scrim_color: [u8; 4],
    },
    /// First-class analytical & 3D/2D Gaussian splat viewport composited in `wgpu 30` with `0 B` Z-buffer.
    SplatViewport {
        source: SplatSourceRef,
        #[serde(with = "splat_mode_serde")]
        mode: SplatRenderMode,
        camera: SplatCamera,
        wireframe: bool,
        wireframe_budget: u32,
        max_splats: u32,
        slice_plane: Option<[f32; 4]>,
        iso_contours: Vec<f64>,
        semantics: SplatAccessibilitySummary,
        clusters: Vec<SplatClusterLandmark>,
    },
}

/// A retained UI node in [`UiTree`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiNode {
    pub id: UiNodeId,
    pub key: String,
    pub kind: UiNodeKind,
    pub visible: bool,
    pub z_index: i32,
    pub layout: LayoutStyle,
    pub paint: PaintSpec,
    pub text_style: TextStyle,
    pub a11y: A11yProps,
    pub children: Vec<UiNodeId>,
}

impl UiNode {
    pub fn new(id: UiNodeId, key: impl Into<String>, kind: UiNodeKind) -> Self {
        let mut layout = LayoutStyle::default();
        let mut paint = PaintSpec::default();
        let mut text_style = TextStyle::default();

        match &kind {
            UiNodeKind::Button { .. } => {
                // Enforce WCAG 2.2 AA >= 24x24px (default 36px touch-comfortable height)
                layout.min_height = SizeLength::Px(36.0);
                layout.min_width = SizeLength::Px(44.0);
                layout.padding = [8.0, 16.0, 8.0, 16.0];
                layout.align_items = AlignMode::Center;
                layout.justify_content = JustifyMode::Center;
                paint.background = Some([48, 110, 232, 255]);
                paint.corner_radius = 8.0;
                text_style.weight = 600.0;
                text_style.align = TextAlignMode::Center;
                text_style.color = [255, 255, 255, 255];
                text_style.wrap = false;
            }
            UiNodeKind::Input { .. } => {
                layout.min_height = SizeLength::Px(36.0);
                layout.min_width = SizeLength::Px(140.0);
                layout.padding = [8.0, 12.0, 8.0, 12.0];
                layout.clip_overflow = true;
                paint.background = Some([22, 27, 38, 255]);
                paint.border_color = Some([72, 86, 112, 255]);
                paint.border_width = 1.5;
                paint.corner_radius = 6.0;
                text_style.wrap = false;
            }
            UiNodeKind::Checkbox { .. } | UiNodeKind::Switch { .. } => {
                layout.min_height = SizeLength::Px(28.0);
                layout.min_width = SizeLength::Px(28.0);
                layout.padding = [4.0, 8.0, 4.0, 8.0];
            }
            UiNodeKind::Slider { .. } => {
                layout.min_height = SizeLength::Px(42.0);
                layout.min_width = SizeLength::Px(180.0);
                layout.padding = [4.0, 8.0, 6.0, 8.0];
            }
            UiNodeKind::Progress { .. } => {
                layout.height = SizeLength::Px(12.0);
                layout.min_width = SizeLength::Px(80.0);
                paint.background = Some([35, 42, 58, 255]);
                paint.corner_radius = 6.0;
            }
            UiNodeKind::Card => {
                layout.padding = [16.0, 16.0, 16.0, 16.0];
                layout.gap = 10.0;
                paint.background = Some([24, 30, 44, 255]);
                paint.border_color = Some([56, 68, 92, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 12.0;
                paint.shadow_blur = 10.0;
                paint.shadow_offset_y = 4.0;
                paint.shadow_color = Some([0, 0, 0, 110]);
            }
            UiNodeKind::Badge { .. } => {
                layout.padding = [4.0, 10.0, 4.0, 10.0];
                layout.min_height = SizeLength::Px(24.0);
                paint.background = Some([36, 84, 168, 255]);
                paint.corner_radius = 12.0;
                text_style.font_size = 12.0;
                text_style.weight = 600.0;
                text_style.wrap = false;
            }
            UiNodeKind::Divider => {
                layout.height = SizeLength::Px(1.0);
                layout.width = SizeLength::Percent(100.0);
                paint.background = Some([62, 74, 98, 255]);
            }
            UiNodeKind::ScrollView { .. } => {
                layout.clip_overflow = true;
                layout.gap = 8.0;
            }
            UiNodeKind::Modal { .. } => {
                layout.padding = [20.0, 24.0, 20.0, 24.0];
                layout.gap = 12.0;
                layout.min_width = SizeLength::Px(320.0);
                paint.background = Some([26, 33, 48, 255]);
                paint.border_color = Some([94, 134, 224, 255]);
                paint.border_width = 1.5;
                paint.corner_radius = 14.0;
                paint.shadow_blur = 20.0;
                paint.shadow_offset_y = 8.0;
                paint.shadow_color = Some([0, 0, 0, 180]);
            }
            UiNodeKind::SplatViewport { .. } => {
                layout.min_width = SizeLength::Px(120.0);
                layout.min_height = SizeLength::Px(80.0);
                layout.clip_overflow = true;
                paint.background = None;
                paint.corner_radius = 8.0;
            }
            UiNodeKind::Textarea { rows, .. } => {
                let h = ((*rows).max(2) as f32) * 20.0 + 18.0;
                layout.min_height = SizeLength::Px(h);
                layout.min_width = SizeLength::Px(220.0);
                layout.padding = [8.0, 12.0, 8.0, 12.0];
                layout.clip_overflow = true;
                paint.background = Some([22, 27, 38, 255]);
                paint.border_color = Some([72, 86, 112, 255]);
                paint.border_width = 1.5;
                paint.corner_radius = 6.0;
                text_style.wrap = true;
            }
            UiNodeKind::NumberInput { .. } => {
                layout.min_height = SizeLength::Px(36.0);
                layout.min_width = SizeLength::Px(150.0);
                layout.padding = [6.0, 36.0, 6.0, 36.0];
                paint.background = Some([22, 27, 38, 255]);
                paint.border_color = Some([72, 86, 112, 255]);
                paint.border_width = 1.5;
                paint.corner_radius = 6.0;
                text_style.align = TextAlignMode::Center;
                text_style.wrap = false;
            }
            UiNodeKind::RadioGroup { options, horizontal, .. } => {
                let n = options.len().max(1) as f32;
                if *horizontal {
                    layout.min_height = SizeLength::Px(36.0);
                    layout.min_width = SizeLength::Px((n * 96.0).max(120.0));
                } else {
                    layout.min_height = SizeLength::Px(24.0 + n * 28.0);
                    layout.min_width = SizeLength::Px(160.0);
                }
                layout.padding = [4.0, 8.0, 4.0, 8.0];
            }
            UiNodeKind::Select { .. } | UiNodeKind::Combobox { .. } => {
                layout.min_height = SizeLength::Px(36.0);
                layout.min_width = SizeLength::Px(170.0);
                layout.padding = [8.0, 30.0, 8.0, 12.0];
                paint.background = Some([22, 27, 38, 255]);
                paint.border_color = Some([72, 86, 112, 255]);
                paint.border_width = 1.5;
                paint.corner_radius = 6.0;
                text_style.wrap = false;
            }
            UiNodeKind::ColorPicker { .. } => {
                layout.min_height = SizeLength::Px(116.0);
                layout.min_width = SizeLength::Px(220.0);
                layout.padding = [10.0, 12.0, 10.0, 12.0];
                paint.background = Some([22, 27, 38, 255]);
                paint.border_color = Some([62, 76, 104, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 8.0;
            }
            UiNodeKind::Tabs { tabs, .. } => {
                layout.min_height = SizeLength::Px(38.0);
                layout.min_width = SizeLength::Px((tabs.len().max(1) as f32 * 88.0).max(160.0));
                layout.width = SizeLength::Percent(100.0);
                paint.border_color = Some([56, 68, 92, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 6.0;
                paint.background = Some([18, 23, 35, 255]);
            }
            UiNodeKind::Table { .. } => {
                layout.min_height = SizeLength::Px(180.0);
                layout.min_width = SizeLength::Px(280.0);
                layout.width = SizeLength::Percent(100.0);
                layout.clip_overflow = true;
                paint.background = Some([18, 23, 34, 255]);
                paint.border_color = Some([58, 70, 96, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 8.0;
            }
            UiNodeKind::TreeView { .. } => {
                layout.min_height = SizeLength::Px(140.0);
                layout.min_width = SizeLength::Px(180.0);
                layout.clip_overflow = true;
                paint.background = Some([18, 23, 34, 255]);
                paint.border_color = Some([56, 68, 92, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 8.0;
            }
            UiNodeKind::Accordion { .. } => {
                layout.min_height = SizeLength::Px(36.0);
                layout.width = SizeLength::Percent(100.0);
                layout.padding = [38.0, 12.0, 10.0, 12.0];
                layout.gap = 8.0;
                paint.background = Some([22, 28, 42, 255]);
                paint.border_color = Some([56, 68, 92, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 8.0;
            }
            UiNodeKind::SplitPane { horizontal, .. } => {
                layout.direction = if *horizontal {
                    Direction::Row
                } else {
                    Direction::Column
                };
                layout.min_height = SizeLength::Px(120.0);
                layout.min_width = SizeLength::Px(180.0);
                layout.width = SizeLength::Percent(100.0);
                layout.gap = 8.0;
            }
            UiNodeKind::MenuBar { .. } => {
                layout.min_height = SizeLength::Px(32.0);
                layout.width = SizeLength::Percent(100.0);
                paint.background = Some([18, 23, 35, 255]);
                paint.border_color = Some([56, 68, 92, 255]);
                paint.border_width = 1.0;
            }
            UiNodeKind::ContextMenu { .. } | UiNodeKind::Popover { .. } => {
                layout.min_width = SizeLength::Px(176.0);
                layout.padding = [6.0, 6.0, 6.0, 6.0];
                paint.background = Some([24, 31, 46, 255]);
                paint.border_color = Some([86, 114, 174, 255]);
                paint.border_width = 1.2;
                paint.corner_radius = 8.0;
                paint.shadow_blur = 14.0;
                paint.shadow_offset_y = 6.0;
                paint.shadow_color = Some([0, 0, 0, 160]);
            }
            UiNodeKind::Tooltip { .. } => {
                layout.padding = [5.0, 9.0, 5.0, 9.0];
                paint.background = Some([14, 19, 30, 245]);
                paint.border_color = Some([92, 134, 214, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 5.0;
                text_style.font_size = 12.0;
                text_style.wrap = false;
            }
            UiNodeKind::ToastStack { .. } => {
                layout.min_width = SizeLength::Px(260.0);
            }
            UiNodeKind::Spinner { .. } => {
                layout.min_height = SizeLength::Px(28.0);
                layout.min_width = SizeLength::Px(28.0);
                layout.padding = [4.0, 8.0, 4.0, 32.0];
                text_style.wrap = false;
            }
            UiNodeKind::VectorIcon { size, .. } => {
                let s = size.clamp(12.0, 128.0);
                layout.width = SizeLength::Px(s);
                layout.height = SizeLength::Px(s);
                layout.min_width = SizeLength::Px(s);
                layout.min_height = SizeLength::Px(s);
            }
            UiNodeKind::VectorChart { .. } => {
                layout.min_height = SizeLength::Px(110.0);
                layout.min_width = SizeLength::Px(180.0);
                layout.padding = [8.0, 10.0, 8.0, 10.0];
                paint.background = Some([18, 24, 36, 255]);
                paint.border_color = Some([56, 68, 92, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 8.0;
            }
            UiNodeKind::VectorCanvas { .. } => {
                layout.min_height = SizeLength::Px(96.0);
                layout.min_width = SizeLength::Px(140.0);
                layout.clip_overflow = true;
                paint.background = Some([14, 19, 30, 255]);
                paint.border_color = Some([56, 68, 92, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 6.0;
            }
            UiNodeKind::FileBrowser { .. } => {
                layout.min_height = SizeLength::Px(200.0);
                layout.min_width = SizeLength::Px(260.0);
                layout.width = SizeLength::Percent(100.0);
                layout.clip_overflow = true;
                paint.background = Some([18, 23, 34, 255]);
                paint.border_color = Some([62, 78, 108, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 8.0;
            }
            UiNodeKind::Container | UiNodeKind::Text { .. } => {}
        }

        Self {
            id,
            key: key.into(),
            kind,
            visible: true,
            z_index: 0,
            layout,
            paint,
            text_style,
            a11y: A11yProps::default(),
            children: Vec::new(),
        }
    }

    pub fn is_interactive(&self) -> bool {
        matches!(
            self.kind,
            UiNodeKind::Button { .. }
                | UiNodeKind::Input { .. }
                | UiNodeKind::Textarea { .. }
                | UiNodeKind::NumberInput { .. }
                | UiNodeKind::Checkbox { .. }
                | UiNodeKind::Switch { .. }
                | UiNodeKind::RadioGroup { .. }
                | UiNodeKind::Slider { .. }
                | UiNodeKind::Select { .. }
                | UiNodeKind::Combobox { .. }
                | UiNodeKind::ColorPicker { .. }
                | UiNodeKind::Tabs { .. }
                | UiNodeKind::Table { .. }
                | UiNodeKind::TreeView { .. }
                | UiNodeKind::Accordion { .. }
                | UiNodeKind::SplitPane { .. }
                | UiNodeKind::MenuBar { .. }
                | UiNodeKind::ContextMenu { .. }
                | UiNodeKind::ToastStack { .. }
                | UiNodeKind::FileBrowser { .. }
                | UiNodeKind::VectorCanvas { .. }
        )
    }

    pub fn is_text_editable(&self) -> bool {
        matches!(
            self.kind,
            UiNodeKind::Input { .. } | UiNodeKind::Textarea { .. } | UiNodeKind::Combobox { .. }
        )
    }

    pub fn is_floating_overlay(&self) -> bool {
        matches!(
            self.kind,
            UiNodeKind::ContextMenu { open: true, .. }
                | UiNodeKind::Popover { open: true, .. }
                | UiNodeKind::Tooltip { visible: true, .. }
                | UiNodeKind::ToastStack { .. }
        )
    }

    pub fn display_text(&self) -> Option<&str> {
        match &self.kind {
            UiNodeKind::Text { content } => Some(content.as_str()),
            UiNodeKind::Button { label, .. }
            | UiNodeKind::Checkbox { label, .. }
            | UiNodeKind::Switch { label, .. }
            | UiNodeKind::Slider { label, .. }
            | UiNodeKind::Badge { label }
            | UiNodeKind::Spinner { label, .. } => Some(label.as_str()),
            UiNodeKind::Input { value, placeholder, .. } => {
                if value.is_empty() {
                    Some(placeholder.as_str())
                } else {
                    Some(value.as_str())
                }
            }
            UiNodeKind::Textarea {
                buffer,
                placeholder,
                ..
            } => {
                if buffer.value.is_empty() {
                    Some(placeholder.as_str())
                } else {
                    Some(buffer.value.as_str())
                }
            }
            UiNodeKind::Select {
                options,
                selected,
                placeholder,
                ..
            } => selected
                .and_then(|i| options.get(i))
                .map(String::as_str)
                .or(Some(placeholder.as_str())),
            UiNodeKind::Combobox {
                query,
                options,
                selected,
                placeholder,
                ..
            } => {
                if !query.is_empty() {
                    Some(query.as_str())
                } else {
                    selected
                        .and_then(|i| options.get(i))
                        .map(String::as_str)
                        .or(Some(placeholder.as_str()))
                }
            }
            UiNodeKind::Accordion { title, .. }
            | UiNodeKind::Popover { title, .. }
            | UiNodeKind::Modal { title, .. } => Some(title.as_str()),
            UiNodeKind::Tooltip { text, .. } => Some(text.as_str()),
            _ => None,
        }
    }
}

/// Interactive UI events dispatched by [`UiTree`], native OS windows, or [`crate::harness::AppTestHarness`].
#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    Click { node_id: UiNodeId, action_id: String },
    DoubleClick { node_id: UiNodeId, action_id: String },
    SecondaryClick { node_id: UiNodeId, x: f32, y: f32 },
    HoverChanged { from: Option<UiNodeId>, to: Option<UiNodeId> },
    FocusChanged { from: Option<UiNodeId>, to: Option<UiNodeId> },
    Toggle { node_id: UiNodeId, checked: bool },
    SliderChanged { node_id: UiNodeId, value: f64 },
    NumberChanged { node_id: UiNodeId, value: f64 },
    RadioSelected { node_id: UiNodeId, index: usize, value: String },
    SelectChanged { node_id: UiNodeId, index: usize, value: String },
    ColorChanged {
        node_id: UiNodeId,
        l: f64,
        c: f64,
        h_deg: f64,
        alpha: f64,
        rgba: [u8; 4],
    },
    TabChanged { node_id: UiNodeId, index: usize, label: String },
    TableSort { node_id: UiNodeId, column: usize, ascending: bool },
    TableRowSelected { node_id: UiNodeId, row: usize },
    TreeNodeToggled { node_id: UiNodeId, item_id: String, expanded: bool },
    TreeNodeSelected { node_id: UiNodeId, item_id: String },
    AccordionToggled { node_id: UiNodeId, expanded: bool },
    SplitResized { node_id: UiNodeId, ratio: f32 },
    MenuAction { node_id: UiNodeId, action_id: String },
    ToastDismissed { node_id: UiNodeId, toast_id: String },
    FileSelected { node_id: UiNodeId, path: String, is_dir: bool },
    FileDirChanged { node_id: UiNodeId, path: String },
    TextChanged { node_id: UiNodeId, value: String },
    TextSubmitted { node_id: UiNodeId, value: String },
    ImePreedit {
        node_id: UiNodeId,
        text: String,
        cursor_range: Option<(usize, usize)>,
    },
    ImeCommit { node_id: UiNodeId, text: String },
    Scroll { node_id: UiNodeId, scroll_y: f32 },
    Scroll2D { node_id: UiNodeId, scroll_x: f32, scroll_y: f32 },
    ModalClosed { node_id: UiNodeId },
    KeyShortcut { command_id: String },
    FilesDropped { paths: Vec<String> },
    ThemeChanged { kind: ThemeKind },
    WindowResized { width: u32, height: u32 },
    CanvasPointerDown { node_id: UiNodeId, rel_x: f64, rel_y: f64 },
    CanvasPointerDrag { node_id: UiNodeId, rel_x: f64, rel_y: f64 },
    CanvasPointerUp { node_id: UiNodeId, rel_x: f64, rel_y: f64 },
    CanvasWheel { node_id: UiNodeId, rel_x: f64, rel_y: f64, delta_x: f32, delta_y: f32 },
}

/// Retained arena-backed UI tree with deterministic `BTreeMap` indexing and interactive mutations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiTree {
    pub root: UiNodeId,
    pub background: [u8; 4],
    pub focused_node: Option<UiNodeId>,
    #[serde(default)]
    pub hovered_node: Option<UiNodeId>,
    #[serde(default)]
    pub active_node: Option<UiNodeId>,
    pub nodes: BTreeMap<UiNodeId, UiNode>,
    /// Extended pure-vector editing buffers (`selection`, `undo`/`redo`, `IME preedit`, `password`,
    /// `scroll_x`) keyed by `UiNodeId` for `UiNodeKind::Input` nodes.
    #[serde(default)]
    pub input_buffers: BTreeMap<UiNodeId, TextBuffer>,
    /// Optional horizontal scroll offsets keyed by `UiNodeId` for `ScrollView` nodes.
    #[serde(default)]
    pub scroll_x_offsets: BTreeMap<UiNodeId, f32>,
    /// Tri-state indeterminate checkbox set.
    #[serde(default)]
    pub indeterminate_checkboxes: BTreeSet<UiNodeId>,
    /// Optional hover tooltip strings attached to any widget node.
    #[serde(default)]
    pub node_tooltips: BTreeMap<UiNodeId, String>,
    /// Optional explicit cursor hints attached to any widget node.
    #[serde(default)]
    pub node_cursors: BTreeMap<UiNodeId, CursorHint>,
    /// Monotonic structural/state version counter enabling O(1) layout/text cache validation.
    #[serde(default)]
    pub version: u64,
    next_id: UiNodeId,
}

impl UiTree {
    pub fn new(background: [u8; 4]) -> Self {
        let mut root_node = UiNode::new(1, "root", UiNodeKind::Container);
        root_node.layout.width = SizeLength::Percent(100.0);
        root_node.layout.height = SizeLength::Percent(100.0);
        root_node.layout.padding = [16.0, 16.0, 16.0, 16.0];
        root_node.layout.gap = 12.0;
        let mut nodes = BTreeMap::new();
        nodes.insert(1, root_node);
        Self {
            root: 1,
            background,
            focused_node: None,
            hovered_node: None,
            active_node: None,
            nodes,
            input_buffers: BTreeMap::new(),
            scroll_x_offsets: BTreeMap::new(),
            indeterminate_checkboxes: BTreeSet::new(),
            node_tooltips: BTreeMap::new(),
            node_cursors: BTreeMap::new(),
            version: 1,
            next_id: 2,
        }
    }

    #[inline]
    pub fn bump_version(&mut self) {
        self.version = self.version.wrapping_add(1);
    }

    pub fn add_node(&mut self, parent: UiNodeId, key: impl Into<String>, kind: UiNodeKind) -> UiNodeId {
        let id = self.next_id;
        self.next_id += 1;
        if let UiNodeKind::Input { ref value, caret, .. } = kind {
            let mut buf = TextBuffer::single_line(value.clone());
            let b = char_index_to_byte(&buf.value, caret);
            buf.anchor = b;
            buf.focus = b;
            self.input_buffers.insert(id, buf);
        }
        let node = UiNode::new(id, key, kind);
        self.nodes.insert(id, node);
        if let Some(p) = self.nodes.get_mut(&parent) {
            p.children.push(id);
        }
        self.bump_version();
        id
    }

    pub fn get(&self, id: UiNodeId) -> Option<&UiNode> {
        self.nodes.get(&id)
    }

    /// Returns the stable developer key of `id`, if the node exists in the tree.
    pub fn key_of(&self, id: UiNodeId) -> Option<&str> {
        self.nodes.get(&id).map(|n| n.key.as_str())
    }

    pub fn get_mut(&mut self, id: UiNodeId) -> Option<&mut UiNode> {
        self.bump_version();
        self.nodes.get_mut(&id)
    }

    /// Returns the synchronized [`TextBuffer`] for an `Input` or `Textarea` node.
    pub fn text_buffer(&self, id: UiNodeId) -> Option<&TextBuffer> {
        match self.nodes.get(&id).map(|n| &n.kind) {
            Some(UiNodeKind::Textarea { buffer, .. }) => Some(buffer),
            Some(UiNodeKind::Input { .. }) => self.input_buffers.get(&id),
            _ => None,
        }
    }

    /// Ensures an `Input` node has an up-to-date [`TextBuffer`] synchronized with its `value`/`caret`.
    pub fn ensure_input_buffer(&mut self, id: UiNodeId) -> Option<&mut TextBuffer> {
        let (val, caret) = match self.nodes.get(&id).map(|n| &n.kind) {
            Some(UiNodeKind::Input { value, caret, .. }) => (value.clone(), *caret),
            _ => return None,
        };
        let buf = self
            .input_buffers
            .entry(id)
            .or_insert_with(|| TextBuffer::single_line(val.clone()));
        buf.sync_from_value_and_char_caret(&val, caret);
        Some(buf)
    }

    /// Configures an `Input` node as bullet-masked (renders analytical vector dots `•`).
    pub fn set_input_masked(&mut self, id: UiNodeId, masked: bool) {
        if let Some(buf) = self.ensure_input_buffer(id) {
            buf.masked = masked;
            self.bump_version();
        }
    }

    /// Marks or clears tri-state indeterminate status on a `Checkbox` node.
    pub fn set_checkbox_indeterminate(&mut self, id: UiNodeId, indeterminate: bool) {
        if indeterminate {
            self.indeterminate_checkboxes.insert(id);
        } else {
            self.indeterminate_checkboxes.remove(&id);
        }
        self.bump_version();
    }

    /// Returns horizontal scroll offset for a `ScrollView` node.
    pub fn scroll_x(&self, id: UiNodeId) -> f32 {
        self.scroll_x_offsets
            .get(&id)
            .copied()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    }

    /// Resolves the dynamic OS cursor hint for a hovered/targeted node.
    pub fn cursor_hint_for(&self, id: Option<UiNodeId>) -> CursorHint {
        let Some(nid) = id else {
            return CursorHint::Default;
        };
        if let Some(&custom) = self.node_cursors.get(&nid) {
            return custom;
        }
        let Some(node) = self.nodes.get(&nid) else {
            return CursorHint::Default;
        };
        if node.a11y.disabled {
            return CursorHint::NotAllowed;
        }
        match node.kind {
            UiNodeKind::Input { .. }
            | UiNodeKind::Textarea { .. }
            | UiNodeKind::Combobox { .. } => CursorHint::Text,
            UiNodeKind::SplitPane { horizontal, .. } => {
                if horizontal {
                    CursorHint::ColResize
                } else {
                    CursorHint::RowResize
                }
            }
            UiNodeKind::Slider { .. } | UiNodeKind::ColorPicker { .. } => {
                if self.active_node == Some(nid) {
                    CursorHint::Grabbing
                } else {
                    CursorHint::Grab
                }
            }
            _ if node.is_interactive() => CursorHint::Pointer,
            _ => CursorHint::Default,
        }
    }

    /// True if the currently focused node accepts OS IME text composition.
    pub fn has_text_focus(&self) -> bool {
        self.focused_node
            .and_then(|fid| self.nodes.get(&fid))
            .is_some_and(|n| n.visible && !n.a11y.disabled && n.is_text_editable())
    }

    /// Updates hovered node and emits `UiEvent::HoverChanged` when hover transitions.
    pub fn set_hovered(&mut self, next: Option<UiNodeId>) -> Option<UiEvent> {
        if self.hovered_node == next {
            return None;
        }
        let prev = self.hovered_node;
        self.hovered_node = next;
        self.bump_version();
        Some(UiEvent::HoverChanged {
            from: prev,
            to: next,
        })
    }

    /// Synchronizes `Input` fields back from its `TextBuffer` after an edit.
    fn sync_input_from_buffer(&mut self, id: UiNodeId) -> Option<String> {
        let (val, char_caret) = {
            let buf = self.input_buffers.get(&id)?;
            (buf.value.clone(), buf.caret_char_index())
        };
        if let Some(node) = self.nodes.get_mut(&id)
            && let UiNodeKind::Input { value, caret, .. } = &mut node.kind
        {
            *value = val.clone();
            *caret = char_caret;
            self.bump_version();
            return Some(val);
        }
        None
    }

    /// Collects all visible open floating overlay nodes (`Select`/`Combobox` open popups,
    /// `MenuBar` open dropdown, `ContextMenu`, `Popover`, `Tooltip`, `ToastStack`) rendered in
    /// Pass 4 strictly above normal layers!
    pub fn active_overlay_nodes(&self) -> Vec<UiNodeId> {
        let mut out = Vec::new();
        for (&id, n) in &self.nodes {
            if !n.visible {
                continue;
            }
            let has_overlay = match &n.kind {
                UiNodeKind::Select { open: true, .. }
                | UiNodeKind::Combobox { open: true, .. }
                | UiNodeKind::ContextMenu { open: true, .. }
                | UiNodeKind::Popover { open: true, .. }
                | UiNodeKind::Tooltip { visible: true, .. } => true,
                UiNodeKind::MenuBar {
                    open_menu: Some(_), ..
                } => true,
                UiNodeKind::ToastStack { toasts } => !toasts.is_empty(),
                _ => false,
            };
            if has_overlay {
                out.push(id);
            }
        }
        out
    }

    /// Closes open floating popups (`Select`, `Combobox`, `MenuBar`, `ContextMenu`, `Popover`).
    pub fn close_floating_overlays(&mut self) -> bool {
        let mut closed = false;
        for n in self.nodes.values_mut() {
            match &mut n.kind {
                UiNodeKind::Select { open, .. }
                | UiNodeKind::Combobox { open, .. }
                | UiNodeKind::ContextMenu { open, .. }
                | UiNodeKind::Popover { open, .. }
                    if *open =>
                {
                    *open = false;
                    closed = true;
                }
                UiNodeKind::MenuBar { open_menu, .. } if open_menu.is_some() => {
                    *open_menu = None;
                    closed = true;
                }
                _ => {}
            }
        }
        if closed {
            self.bump_version();
        }
        closed
    }

    pub fn find_by_key(&self, key: &str) -> Option<UiNodeId> {
        self.nodes
            .values()
            .find(|n| n.key == key)
            .map(|n| n.id)
    }

    /// Canonical ordered list of all reachable open visible top-layer modal roots.
    /// Uses layer-FIFO ordering matching `TaffyLayoutEngine` and halts strictly on any
    /// invisible node OR closed modal (`open == false`) so hidden/closed modals never leak.
    pub fn open_modal_roots(&self) -> Vec<UiNodeId> {
        let mut out = Vec::new();
        let mut processed = BTreeSet::new();
        let mut queue = std::collections::VecDeque::new();
        let mut visited_normal = BTreeSet::new();
        self.collect_direct_open_modals(self.root, true, &mut visited_normal, &mut queue);

        while let Some(mid) = queue.pop_front() {
            if !processed.insert(mid) {
                continue;
            }
            out.push(mid);
            let mut m_visited = BTreeSet::new();
            self.collect_direct_open_modals(mid, true, &mut m_visited, &mut queue);
        }
        out
    }

    fn collect_direct_open_modals(
        &self,
        nid: UiNodeId,
        is_scope_root: bool,
        visited: &mut BTreeSet<UiNodeId>,
        queue: &mut std::collections::VecDeque<UiNodeId>,
    ) {
        if !visited.insert(nid) {
            return;
        }
        let Some(node) = self.nodes.get(&nid) else {
            return;
        };
        if !node.visible {
            return;
        }
        if let UiNodeKind::Modal { open, .. } = node.kind {
            if !open {
                return;
            }
            if !is_scope_root {
                queue.push_back(nid);
                return;
            }
        }
        for &cid in &node.children {
            self.collect_direct_open_modals(cid, false, visited, queue);
        }
    }

    /// Returns the topmost open visible modal root (canonical across layout, input, and a11y).
    pub fn active_modal_root(&self) -> Option<UiNodeId> {
        self.open_modal_roots().last().copied()
    }

    /// Returns `true` iff `target` is reachable inside the active interaction scope (either the
    /// topmost open modal's subtree when a modal is open, or the visible root tree otherwise).
    pub fn is_in_active_scope(&self, target: UiNodeId) -> bool {
        let scope_root = self.active_modal_root().unwrap_or(self.root);
        let mut visited = BTreeSet::new();
        self.subtree_contains_visible(scope_root, target, scope_root, &mut visited)
    }

    fn subtree_contains_visible(
        &self,
        cur: UiNodeId,
        target: UiNodeId,
        scope_root: UiNodeId,
        visited: &mut BTreeSet<UiNodeId>,
    ) -> bool {
        if !visited.insert(cur) {
            return false;
        }
        let Some(node) = self.nodes.get(&cur) else {
            return false;
        };
        if !node.visible {
            return false;
        }
        if cur != scope_root && matches!(node.kind, UiNodeKind::Modal { .. }) {
            return false;
        }
        if cur == target {
            return true;
        }
        for &cid in &node.children {
            if self.subtree_contains_visible(cid, target, scope_root, visited) {
                return true;
            }
        }
        false
    }

    /// Collects all focusable interactive nodes inside the active scope in document order.
    pub fn focusable_nodes_in_active_scope(&self) -> Vec<UiNodeId> {
        let scope_root = self.active_modal_root().unwrap_or(self.root);
        let mut visited = BTreeSet::new();
        let mut out = Vec::new();
        self.collect_focusables(scope_root, scope_root, &mut visited, &mut out);
        out
    }

    fn collect_focusables(
        &self,
        cur: UiNodeId,
        scope_root: UiNodeId,
        visited: &mut BTreeSet<UiNodeId>,
        out: &mut Vec<UiNodeId>,
    ) {
        if !visited.insert(cur) {
            return;
        }
        let Some(node) = self.nodes.get(&cur) else {
            return;
        };
        if !node.visible {
            return;
        }
        if cur != scope_root && matches!(node.kind, UiNodeKind::Modal { .. }) {
            return;
        }
        if !node.a11y.disabled && node.is_interactive() {
            out.push(cur);
        }
        for &cid in &node.children {
            self.collect_focusables(cid, scope_root, visited, out);
        }
    }

    /// Sets focus cleanly on `node_id` (enforcing interactive, visibility, enabled, and modal isolation).
    pub fn set_focus(&mut self, node_id: UiNodeId) -> bool {
        if !self.is_in_active_scope(node_id) {
            return false;
        }
        let Some(target) = self.nodes.get(&node_id) else {
            return false;
        };
        if !target.visible || target.a11y.disabled || !target.is_interactive() {
            return false;
        }
        if let Some(prev) = self.focused_node
            && prev != node_id
            && let Some(prev_node) = self.nodes.get_mut(&prev)
        {
            prev_node.a11y.focused = false;
            match &mut prev_node.kind {
                UiNodeKind::Input { focused, .. } => *focused = false,
                UiNodeKind::Textarea { focused, buffer, .. } => {
                    *focused = false;
                    buffer.clear_preedit();
                }
                _ => {}
            }
            if let Some(buf) = self.input_buffers.get_mut(&prev) {
                buf.clear_preedit();
            }
        }
        self.focused_node = Some(node_id);
        if let Some(node) = self.nodes.get_mut(&node_id) {
            node.a11y.focused = true;
            match &mut node.kind {
                UiNodeKind::Input { value, caret, focused, .. } => {
                    *focused = true;
                    *caret = (*caret).min(value.chars().count());
                }
                UiNodeKind::Textarea { focused, buffer, .. } => {
                    *focused = true;
                    buffer.clamp_indices();
                }
                _ => {}
            }
        }
        self.bump_version();
        true
    }

    /// Moves focus to the next (or previous if `reverse`) focusable control inside the active scope
    /// (`Tab` / `Shift+Tab`, strictly focus-trapped inside any open modal).
    pub fn focus_next(&mut self, reverse: bool) -> Option<UiNodeId> {
        let list = self.focusable_nodes_in_active_scope();
        if list.is_empty() {
            return None;
        }
        let next = match self.focused_node.and_then(|f| list.iter().position(|&id| id == f)) {
            Some(idx) => {
                if reverse {
                    list[(idx + list.len() - 1) % list.len()]
                } else {
                    list[(idx + 1) % list.len()]
                }
            }
            None => {
                if reverse {
                    *list.last().unwrap()
                } else {
                    list[0]
                }
            }
        };
        self.set_focus(next);
        Some(next)
    }

    /// Activates the currently focused interactive control via `Enter` / `Space`.
    pub fn activate_focused(&mut self) -> Option<UiEvent> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        match self.nodes.get(&fid).map(|n| &n.kind) {
            Some(
                UiNodeKind::Button { .. }
                | UiNodeKind::Checkbox { .. }
                | UiNodeKind::Switch { .. }
                | UiNodeKind::Accordion { .. }
                | UiNodeKind::Select { .. }
                | UiNodeKind::Combobox { .. },
            ) => self.handle_click_on(fid, 0.5),
            Some(UiNodeKind::Input { value, .. }) => Some(UiEvent::TextSubmitted {
                node_id: fid,
                value: value.clone(),
            }),
            Some(UiNodeKind::Textarea { .. }) => {
                if let Some(node) = self.nodes.get_mut(&fid)
                    && let UiNodeKind::Textarea { buffer, .. } = &mut node.kind
                    && buffer.insert_newline()
                {
                    let val = buffer.value.clone();
                    self.bump_version();
                    return Some(UiEvent::TextChanged {
                        node_id: fid,
                        value: val,
                    });
                }
                None
            }
            _ => None,
        }
    }

    /// Nudges a focused `Slider`, `NumberInput`, `RadioGroup`, `Tabs`, `Select`, or text caret.
    pub fn nudge_focused(&mut self, dir: i32) -> Option<UiEvent> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        let is_input = self
            .nodes
            .get(&fid)
            .is_some_and(|n| !n.a11y.disabled && n.visible && matches!(n.kind, UiNodeKind::Input { .. }));
        if is_input {
            if let Some(buf) = self.ensure_input_buffer(fid) {
                if dir < 0 {
                    buf.move_left(false);
                } else {
                    buf.move_right(false);
                }
            }
            let _ = self.sync_input_from_buffer(fid);
            return None;
        }

        let node = self.nodes.get_mut(&fid)?;
        if node.a11y.disabled || !node.visible {
            return None;
        }
        let ev = match &mut node.kind {
            UiNodeKind::Slider { value, min, max, .. } => {
                if !min.is_finite() || !max.is_finite() || *max <= *min {
                    return None;
                }
                let step = (*max - *min) * 0.05 * (dir as f64);
                let cur = if value.is_finite() { *value } else { *min };
                *value = (cur + step).clamp(*min, *max);
                Some(UiEvent::SliderChanged {
                    node_id: fid,
                    value: *value,
                })
            }
            UiNodeKind::NumberInput {
                value,
                min,
                max,
                step,
                ..
            } => {
                if !min.is_finite() || !max.is_finite() || !step.is_finite() || *max < *min {
                    return None;
                }
                let s = if *step > 0.0 { *step } else { 1.0 };
                let cur = if value.is_finite() { *value } else { *min };
                *value = (cur + s * (dir as f64)).clamp(*min, *max);
                Some(UiEvent::NumberChanged {
                    node_id: fid,
                    value: *value,
                })
            }
            UiNodeKind::RadioGroup {
                options, selected, ..
            } => {
                if options.is_empty() {
                    return None;
                }
                let n = options.len();
                *selected = if dir < 0 {
                    (*selected + n - 1) % n
                } else {
                    (*selected + 1) % n
                };
                Some(UiEvent::RadioSelected {
                    node_id: fid,
                    index: *selected,
                    value: options[*selected].clone(),
                })
            }
            UiNodeKind::Tabs { tabs, active } => {
                if tabs.is_empty() {
                    return None;
                }
                let n = tabs.len();
                *active = if dir < 0 {
                    (*active + n - 1) % n
                } else {
                    (*active + 1) % n
                };
                Some(UiEvent::TabChanged {
                    node_id: fid,
                    index: *active,
                    label: tabs[*active].clone(),
                })
            }
            UiNodeKind::Select {
                options, selected, ..
            } => {
                if options.is_empty() {
                    return None;
                }
                let n = options.len();
                let next = match *selected {
                    Some(i) => {
                        if dir < 0 {
                            (i + n - 1) % n
                        } else {
                            (i + 1) % n
                        }
                    }
                    None => 0,
                };
                *selected = Some(next);
                Some(UiEvent::SelectChanged {
                    node_id: fid,
                    index: next,
                    value: options[next].clone(),
                })
            }
            UiNodeKind::Textarea { buffer, .. } => {
                if dir < 0 {
                    buffer.move_left(false);
                } else {
                    buffer.move_right(false);
                }
                None
            }
            _ => None,
        };
        if ev.is_some() {
            self.bump_version();
        }
        ev
    }

    /// Closes open floating popups first; if none were open, closes ONLY the topmost open modal.
    pub fn close_topmost_modal(&mut self) -> Option<UiEvent> {
        if self.close_floating_overlays() {
            return None;
        }
        let mid = self.active_modal_root()?;
        if let Some(m) = self.nodes.get_mut(&mid)
            && let UiNodeKind::Modal { open, .. } = &mut m.kind
        {
            *open = false;
            if let Some(fid) = self.focused_node
                && !self.is_in_active_scope(fid)
            {
                self.focused_node = None;
                if let Some(fnod) = self.nodes.get_mut(&fid) {
                    fnod.a11y.focused = false;
                    match &mut fnod.kind {
                        UiNodeKind::Input { focused, .. } => *focused = false,
                        UiNodeKind::Textarea { focused, .. } => *focused = false,
                        _ => {}
                    }
                }
            }
            self.bump_version();
            return Some(UiEvent::ModalClosed { node_id: mid });
        }
        None
    }

    /// Handles a pointer click at normalized `(rel_x_norm, rel_y_norm)` on a hit node.
    pub fn handle_click_on(&mut self, node_id: UiNodeId, rel_x_norm: f64) -> Option<UiEvent> {
        self.handle_click_on_2d(node_id, rel_x_norm, 0.5, None)
    }

    /// Full 2D pointer click handler supporting Parley click-to-caret (`caret_byte`), `NumberInput`
    /// steppers, `RadioGroup`, `Select`/`Combobox`, `ColorPicker`, `Tabs`, `Table`, `TreeView`,
    /// `Accordion`, `SplitPane`, `MenuBar`, `ContextMenu`, `ToastStack`, and `FileBrowser`.
    pub fn handle_click_on_2d(
        &mut self,
        node_id: UiNodeId,
        rel_x_norm: f64,
        rel_y_norm: f64,
        caret_byte: Option<usize>,
    ) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        {
            let target = self.nodes.get(&node_id)?;
            if target.a11y.disabled || !target.visible || !target.is_interactive() {
                return None;
            }
        }
        // Clear previous focus cleanly now that target is validated
        if let Some(prev) = self.focused_node
            && prev != node_id
            && let Some(prev_node) = self.nodes.get_mut(&prev)
        {
            prev_node.a11y.focused = false;
            match &mut prev_node.kind {
                UiNodeKind::Input { focused, .. } => *focused = false,
                UiNodeKind::Textarea { focused, buffer, .. } => {
                    *focused = false;
                    buffer.clear_preedit();
                }
                _ => {}
            }
            if let Some(buf) = self.input_buffers.get_mut(&prev) {
                buf.clear_preedit();
            }
        }
        self.focused_node = Some(node_id);
        self.active_node = Some(node_id);

        // Handle Input buffer click-to-caret cleanly before matching mutable node
        if matches!(
            self.nodes.get(&node_id).map(|n| &n.kind),
            Some(UiNodeKind::Input { .. })
        ) {
            let target_byte = caret_byte.unwrap_or_else(|| {
                self.nodes
                    .get(&node_id)
                    .and_then(|n| match &n.kind {
                        UiNodeKind::Input { value, .. } => Some(value.len()),
                        _ => None,
                    })
                    .unwrap_or(0)
            });
            if let Some(buf) = self.ensure_input_buffer(node_id) {
                buf.set_caret_byte(target_byte, false);
            }
            if let Some(node) = self.nodes.get_mut(&node_id) {
                node.a11y.focused = true;
                if let UiNodeKind::Input { focused, .. } = &mut node.kind {
                    *focused = true;
                }
            }
            let _ = self.sync_input_from_buffer(node_id);
            return None;
        }

        // Clear indeterminate state when clicking a Checkbox
        if matches!(
            self.nodes.get(&node_id).map(|n| &n.kind),
            Some(UiNodeKind::Checkbox { .. })
        ) {
            self.indeterminate_checkboxes.remove(&node_id);
        }

        let rx = if rel_x_norm.is_finite() {
            rel_x_norm.clamp(0.0, 1.0)
        } else {
            0.5
        };
        let ry = if rel_y_norm.is_finite() {
            rel_y_norm.clamp(0.0, 1.0)
        } else {
            0.5
        };

        let node = self.nodes.get_mut(&node_id)?;
        node.a11y.focused = true;

        let ev = match &mut node.kind {
            UiNodeKind::Button { action_id, .. } => Some(UiEvent::Click {
                node_id,
                action_id: action_id.clone(),
            }),
            UiNodeKind::Checkbox { checked, .. } | UiNodeKind::Switch { checked, .. } => {
                *checked = !*checked;
                Some(UiEvent::Toggle {
                    node_id,
                    checked: *checked,
                })
            }
            UiNodeKind::Slider { value, min, max, .. } => {
                if !rel_x_norm.is_finite() || !min.is_finite() || !max.is_finite() || *max <= *min {
                    return None;
                }
                *value = *min + (*max - *min) * rx;
                Some(UiEvent::SliderChanged {
                    node_id,
                    value: *value,
                })
            }
            UiNodeKind::NumberInput {
                value,
                min,
                max,
                step,
                ..
            } => {
                let s = if step.is_finite() && *step > 0.0 {
                    *step
                } else {
                    1.0
                };
                let cur = if value.is_finite() { *value } else { *min };
                if rx < 0.28 {
                    *value = (cur - s).clamp(*min, *max);
                    Some(UiEvent::NumberChanged {
                        node_id,
                        value: *value,
                    })
                } else if rx > 0.72 {
                    *value = (cur + s).clamp(*min, *max);
                    Some(UiEvent::NumberChanged {
                        node_id,
                        value: *value,
                    })
                } else {
                    None
                }
            }
            UiNodeKind::RadioGroup {
                options,
                selected,
                horizontal,
                ..
            } => {
                if options.is_empty() {
                    return None;
                }
                let t = if *horizontal { rx } else { ry };
                let idx = ((t * (options.len() as f64)).floor() as usize).min(options.len() - 1);
                *selected = idx;
                Some(UiEvent::RadioSelected {
                    node_id,
                    index: idx,
                    value: options[idx].clone(),
                })
            }
            UiNodeKind::Select { open, .. } | UiNodeKind::Combobox { open, .. } => {
                *open = !*open;
                None
            }
            UiNodeKind::ColorPicker {
                l,
                c,
                h_deg,
                alpha,
                ..
            } => {
                // 3 horizontal analytical OKLCH bars: L (top third), C (middle), H (bottom)
                if ry < 0.34 {
                    *l = (0.15 + rx * 0.80).clamp(0.0, 1.0);
                } else if ry < 0.67 {
                    *c = (rx * 0.32).clamp(0.0, 0.37);
                } else {
                    *h_deg = (rx * 360.0).clamp(0.0, 360.0);
                }
                let rgba = oklch_to_srgb_u8(OklchColor::new(*l, *c, h_deg.to_radians(), *alpha));
                Some(UiEvent::ColorChanged {
                    node_id,
                    l: *l,
                    c: *c,
                    h_deg: *h_deg,
                    alpha: *alpha,
                    rgba,
                })
            }
            UiNodeKind::Tabs { tabs, active } => {
                if tabs.is_empty() {
                    return None;
                }
                let idx = ((rx * (tabs.len() as f64)).floor() as usize).min(tabs.len() - 1);
                *active = idx;
                Some(UiEvent::TabChanged {
                    node_id,
                    index: idx,
                    label: tabs[idx].clone(),
                })
            }
            UiNodeKind::Accordion { expanded, .. } => {
                *expanded = !*expanded;
                Some(UiEvent::AccordionToggled {
                    node_id,
                    expanded: *expanded,
                })
            }
            UiNodeKind::SplitPane {
                horizontal,
                ratio,
                min_ratio,
                max_ratio,
            } => {
                let raw = if *horizontal { rx as f32 } else { ry as f32 };
                let lo = min_ratio.clamp(0.1, 0.9);
                let hi = max_ratio.clamp(lo, 0.95);
                *ratio = raw.clamp(lo, hi);
                Some(UiEvent::SplitResized {
                    node_id,
                    ratio: *ratio,
                })
            }
            UiNodeKind::MenuBar { menus, open_menu } => {
                if menus.is_empty() {
                    return None;
                }
                let idx = ((rx * (menus.len() as f64)).floor() as usize).min(menus.len() - 1);
                *open_menu = if *open_menu == Some(idx) {
                    None
                } else {
                    Some(idx)
                };
                None
            }
            UiNodeKind::Textarea { buffer, focused, .. } => {
                *focused = true;
                if let Some(b) = caret_byte {
                    buffer.set_caret_byte(b, false);
                } else {
                    let end = buffer.value.len();
                    buffer.set_caret_byte(end, false);
                }
                None
            }
            UiNodeKind::VectorCanvas { .. } => Some(UiEvent::CanvasPointerDown {
                node_id,
                rel_x: rx,
                rel_y: ry,
            }),
            _ => None,
        };
        self.bump_version();
        ev
    }

    /// Handles continuous pointer drag capture (`Slider`, `ColorPicker`, `SplitPane`, `Input`/`Textarea` drag-select).
    pub fn handle_drag_on(
        &mut self,
        node_id: UiNodeId,
        rel_x_norm: f64,
        rel_y_norm: f64,
        caret_byte: Option<usize>,
    ) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        let rx = if rel_x_norm.is_finite() {
            rel_x_norm.clamp(0.0, 1.0)
        } else {
            return None;
        };
        let ry = if rel_y_norm.is_finite() {
            rel_y_norm.clamp(0.0, 1.0)
        } else {
            0.5
        };

        if matches!(
            self.nodes.get(&node_id).map(|n| &n.kind),
            Some(UiNodeKind::Input { .. })
        ) {
            if let Some(b) = caret_byte
                && let Some(buf) = self.ensure_input_buffer(node_id)
            {
                buf.set_caret_byte(b, true);
            }
            let _ = self.sync_input_from_buffer(node_id);
            return None;
        }

        let node = self.nodes.get_mut(&node_id)?;
        if node.a11y.disabled || !node.visible {
            return None;
        }
        let ev = match &mut node.kind {
            UiNodeKind::Slider { value, min, max, .. } => {
                if !min.is_finite() || !max.is_finite() || *max <= *min {
                    return None;
                }
                *value = *min + (*max - *min) * rx;
                Some(UiEvent::SliderChanged {
                    node_id,
                    value: *value,
                })
            }
            UiNodeKind::ColorPicker {
                l,
                c,
                h_deg,
                alpha,
                ..
            } => {
                if ry < 0.34 {
                    *l = (0.15 + rx * 0.80).clamp(0.0, 1.0);
                } else if ry < 0.67 {
                    *c = (rx * 0.32).clamp(0.0, 0.37);
                } else {
                    *h_deg = (rx * 360.0).clamp(0.0, 360.0);
                }
                let rgba = oklch_to_srgb_u8(OklchColor::new(*l, *c, h_deg.to_radians(), *alpha));
                Some(UiEvent::ColorChanged {
                    node_id,
                    l: *l,
                    c: *c,
                    h_deg: *h_deg,
                    alpha: *alpha,
                    rgba,
                })
            }
            UiNodeKind::SplitPane {
                horizontal,
                ratio,
                min_ratio,
                max_ratio,
            } => {
                let raw = if *horizontal { rx as f32 } else { ry as f32 };
                let lo = min_ratio.clamp(0.1, 0.9);
                let hi = max_ratio.clamp(lo, 0.95);
                *ratio = raw.clamp(lo, hi);
                Some(UiEvent::SplitResized {
                    node_id,
                    ratio: *ratio,
                })
            }
            UiNodeKind::Textarea { buffer, .. } => {
                if let Some(b) = caret_byte {
                    buffer.set_caret_byte(b, true);
                }
                None
            }
            UiNodeKind::VectorCanvas { .. } => Some(UiEvent::CanvasPointerDrag {
                node_id,
                rel_x: rx,
                rel_y: ry,
            }),
            _ => None,
        };
        self.bump_version();
        ev
    }

    /// Selects an option inside a `Select` or `Combobox` dropdown and closes the overlay.
    pub fn select_option(&mut self, node_id: UiNodeId, index: usize) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        let node = self.nodes.get_mut(&node_id)?;
        if node.a11y.disabled || !node.visible {
            return None;
        }
        let ev = match &mut node.kind {
            UiNodeKind::Select {
                options,
                selected,
                open,
                ..
            } => {
                if index >= options.len() {
                    return None;
                }
                *selected = Some(index);
                *open = false;
                Some(UiEvent::SelectChanged {
                    node_id,
                    index,
                    value: options[index].clone(),
                })
            }
            UiNodeKind::Combobox {
                options,
                selected,
                query,
                open,
                ..
            } => {
                if index >= options.len() {
                    return None;
                }
                *selected = Some(index);
                *query = options[index].clone();
                *open = false;
                Some(UiEvent::SelectChanged {
                    node_id,
                    index,
                    value: options[index].clone(),
                })
            }
            _ => None,
        };
        if ev.is_some() {
            self.bump_version();
        }
        ev
    }

    /// Sorts a [`UiNodeKind::Table`] deterministically by column `col` (toggles asc/desc).
    pub fn sort_table_by_column(&mut self, node_id: UiNodeId, col: usize) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        let node = self.nodes.get_mut(&node_id)?;
        let UiNodeKind::Table {
            columns,
            rows,
            sort_col,
            sort_asc,
            ..
        } = &mut node.kind
        else {
            return None;
        };
        if col >= columns.len() || !columns[col].sortable {
            return None;
        }
        let asc = if *sort_col == Some(col) {
            !*sort_asc
        } else {
            true
        };
        *sort_col = Some(col);
        *sort_asc = asc;
        rows.sort_by(|a, b| {
            let sa = a.get(col).map(String::as_str).unwrap_or("");
            let sb = b.get(col).map(String::as_str).unwrap_or("");
            let ord = match (sa.parse::<f64>(), sb.parse::<f64>()) {
                (Ok(na), Ok(nb)) if na.is_finite() && nb.is_finite() => na.total_cmp(&nb),
                _ => sa.cmp(sb),
            };
            if asc { ord } else { ord.reverse() }
        });
        self.bump_version();
        Some(UiEvent::TableSort {
            node_id,
            column: col,
            ascending: asc,
        })
    }

    /// Selects a row in [`UiNodeKind::Table`].
    pub fn select_table_row(&mut self, node_id: UiNodeId, row: usize) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        let node = self.nodes.get_mut(&node_id)?;
        let UiNodeKind::Table {
            rows, selected_row, ..
        } = &mut node.kind
        else {
            return None;
        };
        if row >= rows.len() {
            return None;
        }
        *selected_row = Some(row);
        self.bump_version();
        Some(UiEvent::TableRowSelected { node_id, row })
    }

    /// Toggles expand/collapse or selects an item in [`UiNodeKind::TreeView`].
    pub fn click_tree_item(&mut self, node_id: UiNodeId, index: usize, toggle_chevron: bool) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        let node = self.nodes.get_mut(&node_id)?;
        let UiNodeKind::TreeView {
            items, selected, ..
        } = &mut node.kind
        else {
            return None;
        };
        let item = items.get_mut(index)?;
        let item_id = item.id.clone();
        if toggle_chevron && item.has_children {
            item.expanded = !item.expanded;
            let expanded = item.expanded;
            self.bump_version();
            return Some(UiEvent::TreeNodeToggled {
                node_id,
                item_id,
                expanded,
            });
        }
        *selected = Some(item_id.clone());
        self.bump_version();
        Some(UiEvent::TreeNodeSelected { node_id, item_id })
    }

    /// Dismisses a toast by ID from [`UiNodeKind::ToastStack`].
    pub fn dismiss_toast(&mut self, node_id: UiNodeId, toast_id: &str) -> Option<UiEvent> {
        let node = self.nodes.get_mut(&node_id)?;
        let UiNodeKind::ToastStack { toasts } = &mut node.kind else {
            return None;
        };
        let before = toasts.len();
        toasts.retain(|t| t.id != toast_id);
        if toasts.len() < before {
            self.bump_version();
            return Some(UiEvent::ToastDismissed {
                node_id,
                toast_id: toast_id.to_string(),
            });
        }
        None
    }

    /// Selects or enters an entry inside a pure-vector [`UiNodeKind::FileBrowser`].
    pub fn click_file_entry(&mut self, node_id: UiNodeId, index: usize, open_dir: bool) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        let node = self.nodes.get_mut(&node_id)?;
        let UiNodeKind::FileBrowser {
            current_dir,
            entries,
            selected,
            ..
        } = &mut node.kind
        else {
            return None;
        };
        let entry = entries.get(index)?.clone();
        *selected = Some(index);
        if open_dir && entry.is_dir {
            *current_dir = entry.path.clone();
            *selected = None;
            self.bump_version();
            return Some(UiEvent::FileDirChanged {
                node_id,
                path: entry.path,
            });
        }
        self.bump_version();
        Some(UiEvent::FileSelected {
            node_id,
            path: entry.path,
            is_dir: entry.is_dir,
        })
    }

    /// Sets numeric or text value directly (used by AccessKit `Action::SetValue` / assistive tech),
    /// strictly enforcing modal scope, visibility, and enabled invariants.
    pub fn set_text_value(&mut self, node_id: UiNodeId, new_val: &str) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        if matches!(
            self.nodes.get(&node_id).map(|n| &n.kind),
            Some(UiNodeKind::Input { .. })
        ) {
            let disabled_or_hidden = self
                .nodes
                .get(&node_id)
                .is_none_or(|n| n.a11y.disabled || !n.visible);
            if disabled_or_hidden {
                return None;
            }
            if let Some(buf) = self.ensure_input_buffer(node_id) {
                buf.select_all();
                let _ = buf.delete_backward();
                let _ = buf.insert_text(new_val);
            }
            let val = self.sync_input_from_buffer(node_id)?;
            return Some(UiEvent::TextChanged {
                node_id,
                value: val,
            });
        }
        let node = self.nodes.get_mut(&node_id)?;
        if node.a11y.disabled || !node.visible {
            return None;
        }
        if let UiNodeKind::Textarea { buffer, .. } = &mut node.kind {
            buffer.select_all();
            let _ = buffer.delete_backward();
            let _ = buffer.insert_text(new_val);
            let val = buffer.value.clone();
            self.bump_version();
            return Some(UiEvent::TextChanged {
                node_id,
                value: val,
            });
        }
        None
    }

    pub fn set_numeric_value(&mut self, node_id: UiNodeId, new_val: f64) -> Option<UiEvent> {
        if !new_val.is_finite() || !self.is_in_active_scope(node_id) {
            return None;
        }
        let node = self.nodes.get_mut(&node_id)?;
        if node.a11y.disabled || !node.visible {
            return None;
        }
        match &mut node.kind {
            UiNodeKind::Slider { value, min, max, .. } => {
                if !min.is_finite() || !max.is_finite() || *max <= *min {
                    return None;
                }
                *value = new_val.clamp(*min, *max);
                let out = *value;
                self.bump_version();
                Some(UiEvent::SliderChanged {
                    node_id,
                    value: out,
                })
            }
            UiNodeKind::NumberInput { value, min, max, .. } => {
                if !min.is_finite() || !max.is_finite() || *max < *min {
                    return None;
                }
                *value = new_val.clamp(*min, *max);
                let out = *value;
                self.bump_version();
                Some(UiEvent::NumberChanged {
                    node_id,
                    value: out,
                })
            }
            _ => None,
        }
    }

    /// Routes typed text into the currently focused `Input`, `Textarea`, or `Combobox` node.
    pub fn handle_text_input(&mut self, text: &str) -> Option<UiEvent> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        let kind_tag = {
            let n = self.nodes.get(&fid)?;
            if n.a11y.disabled || !n.visible {
                return None;
            }
            match n.kind {
                UiNodeKind::Input { .. } => 1u8,
                UiNodeKind::Textarea { .. } => 2u8,
                UiNodeKind::Combobox { .. } => 3u8,
                _ => 0u8,
            }
        };
        match kind_tag {
            1 => {
                let changed = self
                    .ensure_input_buffer(fid)
                    .is_some_and(|b| b.insert_text(text));
                if changed {
                    let val = self.sync_input_from_buffer(fid)?;
                    return Some(UiEvent::TextChanged {
                        node_id: fid,
                        value: val,
                    });
                }
                None
            }
            2 => {
                let node = self.nodes.get_mut(&fid)?;
                if let UiNodeKind::Textarea { buffer, .. } = &mut node.kind
                    && buffer.insert_text(text)
                {
                    let val = buffer.value.clone();
                    self.bump_version();
                    return Some(UiEvent::TextChanged {
                        node_id: fid,
                        value: val,
                    });
                }
                None
            }
            3 => {
                let filtered: String = text.chars().filter(|c| !c.is_control()).collect();
                if filtered.is_empty() {
                    return None;
                }
                let node = self.nodes.get_mut(&fid)?;
                if let UiNodeKind::Combobox { query, open, .. } = &mut node.kind {
                    query.push_str(&filtered);
                    *open = true;
                    let val = query.clone();
                    self.bump_version();
                    return Some(UiEvent::TextChanged {
                        node_id: fid,
                        value: val,
                    });
                }
                None
            }
            _ => None,
        }
    }

    /// Routes Backspace into the currently focused editable node.
    pub fn handle_backspace(&mut self) -> Option<UiEvent> {
        self.handle_edit_key(KeyCode::Backspace, Modifiers::NONE, None)
    }

    /// Routes Delete into the currently focused editable node.
    pub fn handle_delete(&mut self) -> Option<UiEvent> {
        self.handle_edit_key(KeyCode::Delete, Modifiers::NONE, None)
    }

    /// Full text-editing key handler supporting `Shift` selection, `Ctrl/Super` word nav, `Home`/`End`,
    /// `Delete`, `Up`/`Down`, `Ctrl+A`, `Ctrl+Z`, `Ctrl+Shift+Z`/`Ctrl+Y`, and `Ctrl+C/X/V` via `clip`.
    pub fn handle_edit_key(
        &mut self,
        key: KeyCode,
        mods: Modifiers,
        clipboard_paste: Option<&str>,
    ) -> Option<UiEvent> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        let kind_tag = {
            let n = self.nodes.get(&fid)?;
            if n.a11y.disabled || !n.visible {
                return None;
            }
            match n.kind {
                UiNodeKind::Input { .. } => 1u8,
                UiNodeKind::Textarea { .. } => 2u8,
                UiNodeKind::Combobox { .. } => 3u8,
                _ => 0u8,
            }
        };
        if kind_tag == 3 {
            if key == KeyCode::Backspace
                && let Some(node) = self.nodes.get_mut(&fid)
                && let UiNodeKind::Combobox { query, .. } = &mut node.kind
                && query.pop().is_some()
            {
                let val = query.clone();
                self.bump_version();
                return Some(UiEvent::TextChanged {
                    node_id: fid,
                    value: val,
                });
            }
            return None;
        }
        if kind_tag == 0 {
            return None;
        }

        let cmd = mods.any_command();
        let shift = mods.shift;
        let apply = |buf: &mut TextBuffer| -> bool {
            match key {
                KeyCode::Backspace => {
                    if cmd {
                        buf.delete_word_backward()
                    } else {
                        buf.delete_backward()
                    }
                }
                KeyCode::Delete => {
                    if cmd {
                        buf.delete_word_forward()
                    } else {
                        buf.delete_forward()
                    }
                }
                KeyCode::ArrowLeft => {
                    if cmd {
                        buf.move_word_left(shift);
                    } else {
                        buf.move_left(shift);
                    }
                    false
                }
                KeyCode::ArrowRight => {
                    if cmd {
                        buf.move_word_right(shift);
                    } else {
                        buf.move_right(shift);
                    }
                    false
                }
                KeyCode::ArrowUp => {
                    buf.move_up(shift);
                    false
                }
                KeyCode::ArrowDown => {
                    buf.move_down(shift);
                    false
                }
                KeyCode::Home => {
                    if cmd {
                        buf.move_doc_start(shift);
                    } else {
                        buf.move_home(shift);
                    }
                    false
                }
                KeyCode::End => {
                    if cmd {
                        buf.move_doc_end(shift);
                    } else {
                        buf.move_end(shift);
                    }
                    false
                }
                KeyCode::Char('a') if cmd => {
                    buf.select_all();
                    false
                }
                KeyCode::Char('z') if cmd && !shift => buf.undo(),
                KeyCode::Char('z') if cmd && shift => buf.redo(),
                KeyCode::Char('y') if cmd => buf.redo(),
                KeyCode::Char('v') if cmd => clipboard_paste.is_some_and(|p| buf.paste(p)),
                _ => false,
            }
        };

        if kind_tag == 1 {
            let changed = self.ensure_input_buffer(fid).is_some_and(apply);
            let val = self.sync_input_from_buffer(fid)?;
            self.bump_version();
            if changed {
                return Some(UiEvent::TextChanged {
                    node_id: fid,
                    value: val,
                });
            }
            return None;
        }
        let node = self.nodes.get_mut(&fid)?;
        if let UiNodeKind::Textarea { buffer, .. } = &mut node.kind {
            let changed = apply(buffer);
            let val = buffer.value.clone();
            self.bump_version();
            if changed {
                return Some(UiEvent::TextChanged {
                    node_id: fid,
                    value: val,
                });
            }
        }
        None
    }

    /// Copies selected text from the currently focused `Input` / `Textarea`.
    pub fn copy_focused_selection(&mut self) -> Option<String> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        match self.nodes.get(&fid).map(|n| &n.kind) {
            Some(UiNodeKind::Input { .. }) => {
                self.ensure_input_buffer(fid).and_then(|b| b.copy_selection())
            }
            Some(UiNodeKind::Textarea { buffer, .. }) => buffer.copy_selection(),
            _ => None,
        }
    }

    /// Cuts selected text from the currently focused `Input` / `Textarea`.
    pub fn cut_focused_selection(&mut self) -> Option<(String, UiEvent)> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        match self.nodes.get(&fid).map(|n| &n.kind) {
            Some(UiNodeKind::Input { .. }) => {
                let cut = self.ensure_input_buffer(fid)?.cut_selection()?;
                let val = self.sync_input_from_buffer(fid)?;
                Some((
                    cut,
                    UiEvent::TextChanged {
                        node_id: fid,
                        value: val,
                    },
                ))
            }
            Some(UiNodeKind::Textarea { .. }) => {
                let node = self.nodes.get_mut(&fid)?;
                if let UiNodeKind::Textarea { buffer, .. } = &mut node.kind {
                    let cut = buffer.cut_selection()?;
                    let val = buffer.value.clone();
                    self.bump_version();
                    return Some((
                        cut,
                        UiEvent::TextChanged {
                            node_id: fid,
                            value: val,
                        },
                    ));
                }
                None
            }
            _ => None,
        }
    }

    /// Routes an OS IME preedit event into the focused pure-vector text buffer.
    pub fn handle_ime_preedit(
        &mut self,
        text: String,
        cursor_range: Option<(usize, usize)>,
    ) -> Option<UiEvent> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        match self.nodes.get(&fid).map(|n| &n.kind) {
            Some(UiNodeKind::Input { .. }) => {
                if let Some(buf) = self.ensure_input_buffer(fid) {
                    buf.set_preedit(text.clone(), cursor_range);
                }
                self.bump_version();
                Some(UiEvent::ImePreedit {
                    node_id: fid,
                    text,
                    cursor_range,
                })
            }
            Some(UiNodeKind::Textarea { .. }) => {
                if let Some(node) = self.nodes.get_mut(&fid)
                    && let UiNodeKind::Textarea { buffer, .. } = &mut node.kind
                {
                    buffer.set_preedit(text.clone(), cursor_range);
                    self.bump_version();
                    return Some(UiEvent::ImePreedit {
                        node_id: fid,
                        text,
                        cursor_range,
                    });
                }
                None
            }
            _ => None,
        }
    }

    /// Commits an OS IME string into the focused pure-vector text buffer.
    pub fn handle_ime_commit(&mut self, text: &str) -> Option<UiEvent> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        match self.nodes.get(&fid).map(|n| &n.kind) {
            Some(UiNodeKind::Input { .. }) => {
                let changed = self
                    .ensure_input_buffer(fid)
                    .is_some_and(|b| b.commit_preedit(text));
                let _ = self.sync_input_from_buffer(fid);
                if changed {
                    Some(UiEvent::ImeCommit {
                        node_id: fid,
                        text: text.to_string(),
                    })
                } else {
                    None
                }
            }
            Some(UiNodeKind::Textarea { .. }) => {
                let node = self.nodes.get_mut(&fid)?;
                if let UiNodeKind::Textarea { buffer, .. } = &mut node.kind
                    && buffer.commit_preedit(text)
                {
                    self.bump_version();
                    return Some(UiEvent::ImeCommit {
                        node_id: fid,
                        text: text.to_string(),
                    });
                }
                None
            }
            _ => None,
        }
    }

    /// Handles double-click word selection on a focused text widget or emits `UiEvent::DoubleClick`.
    pub fn handle_double_click_at(
        &mut self,
        node_id: UiNodeId,
        caret_byte: Option<usize>,
    ) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        match self.nodes.get(&node_id).map(|n| &n.kind) {
            Some(UiNodeKind::Input { .. }) => {
                if let Some(b) = caret_byte
                    && let Some(buf) = self.ensure_input_buffer(node_id)
                {
                    buf.select_word_at(b);
                }
                let _ = self.sync_input_from_buffer(node_id);
                None
            }
            Some(UiNodeKind::Textarea { .. }) => {
                if let Some(b) = caret_byte
                    && let Some(node) = self.nodes.get_mut(&node_id)
                    && let UiNodeKind::Textarea { buffer, .. } = &mut node.kind
                {
                    buffer.select_word_at(b);
                    self.bump_version();
                }
                None
            }
            Some(UiNodeKind::Button { action_id, .. }) => Some(UiEvent::DoubleClick {
                node_id,
                action_id: action_id.clone(),
            }),
            _ => None,
        }
    }

    /// Handles triple-click line selection on a focused text widget.
    pub fn handle_triple_click_at(&mut self, node_id: UiNodeId, caret_byte: Option<usize>) {
        if !self.is_in_active_scope(node_id) {
            return;
        }
        let Some(b) = caret_byte else {
            return;
        };
        match self.nodes.get(&node_id).map(|n| &n.kind) {
            Some(UiNodeKind::Input { .. }) => {
                if let Some(buf) = self.ensure_input_buffer(node_id) {
                    buf.select_line_at(b);
                }
                let _ = self.sync_input_from_buffer(node_id);
            }
            Some(UiNodeKind::Textarea { .. }) => {
                if let Some(node) = self.nodes.get_mut(&node_id)
                    && let UiNodeKind::Textarea { buffer, .. } = &mut node.kind
                {
                    buffer.select_line_at(b);
                    self.bump_version();
                }
            }
            _ => {}
        }
    }

    /// Scrolls a `ScrollView`, `Table`, `TreeView`, `FileBrowser`, or `Textarea` in 2D (`dx`, `dy`).
    pub fn apply_scroll_2d(
        &mut self,
        node_id: UiNodeId,
        dx: f32,
        dy: f32,
        max_x: f32,
        max_y: f32,
    ) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        let is_scroll_view = matches!(
            self.nodes.get(&node_id).map(|n| &n.kind),
            Some(UiNodeKind::ScrollView { .. })
        );
        if is_scroll_view {
            let cur_x = self.scroll_x(node_id);
            let next_x = if dx.is_finite() {
                (cur_x + dx).clamp(0.0, max_x.max(0.0))
            } else {
                cur_x
            };
            self.scroll_x_offsets.insert(node_id, next_x);
            let next_y = if let Some(node) = self.nodes.get_mut(&node_id)
                && let UiNodeKind::ScrollView { scroll_y } = &mut node.kind
            {
                let cur_y = if scroll_y.is_finite() { *scroll_y } else { 0.0 };
                *scroll_y = if dy.is_finite() {
                    (cur_y + dy).clamp(0.0, max_y.max(0.0))
                } else {
                    cur_y
                };
                *scroll_y
            } else {
                0.0
            };
            self.bump_version();
            return if dx.abs() > 1e-4 {
                Some(UiEvent::Scroll2D {
                    node_id,
                    scroll_x: next_x,
                    scroll_y: next_y,
                })
            } else {
                Some(UiEvent::Scroll {
                    node_id,
                    scroll_y: next_y,
                })
            };
        }
        let node = self.nodes.get_mut(&node_id)?;
        let new_y = match &mut node.kind {
            UiNodeKind::Table { scroll_y, .. }
            | UiNodeKind::TreeView { scroll_y, .. }
            | UiNodeKind::FileBrowser { scroll_y, .. } => {
                let cur = if scroll_y.is_finite() { *scroll_y } else { 0.0 };
                *scroll_y = (cur + dy).clamp(0.0, max_y.max(0.0));
                Some(*scroll_y)
            }
            UiNodeKind::Textarea { buffer, .. } => {
                let cur = if buffer.scroll_y.is_finite() {
                    buffer.scroll_y
                } else {
                    0.0
                };
                buffer.scroll_y = (cur + dy).clamp(0.0, max_y.max(0.0));
                Some(buffer.scroll_y)
            }
            _ => None,
        }?;
        self.bump_version();
        Some(UiEvent::Scroll {
            node_id,
            scroll_y: new_y,
        })
    }

}

/// Explicit diagnostic emitted by [`UiTree::from_dsl_world_with_diagnostics`] whenever a
/// Tier-0 `vux-dsl` construct (e.g. volumetric 3D SDF primitive, `VectorFieldSpec`, or `SpringBinding`)
/// cannot be natively represented in a 2D Flexbox/Grid `UiTree` (`VUX-STRESS-04`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DslBridgeDiagnostic {
    pub entity_id: u32,
    pub dom_id: String,
    pub code: &'static str,
    pub detail: String,
}

impl UiTree {
    /// Bridges a compiled `vux_dsl::RuntimeWorld` directly into a Taffy/Parley/Vello/AccessKit [`UiTree`].
    pub fn from_dsl_world(world: &vux_dsl::RuntimeWorld) -> Self {
        Self::from_dsl_world_with_diagnostics(world).0
    }

    /// Bridges a compiled `vux_dsl::RuntimeWorld` into a [`UiTree`] while preserving explicit layout
    /// geometry, modal children, context menus, event action bindings, and returning structured
    /// [`DslBridgeDiagnostic`] entries for Tier-0 3D/physics constructs (`VUX-STRESS-04`).
    pub fn from_dsl_world_with_diagnostics(
        world: &vux_dsl::RuntimeWorld,
    ) -> (Self, Vec<DslBridgeDiagnostic>) {
        let mut diagnostics = Vec::new();
        let bg_oklch = world
            .active_compiled_screen()
            .map(|s| s.graph.background)
            .unwrap_or(OklchColor::new(0.14, 0.02, 4.4, 1.0));
        let bg = oklch_to_srgb_u8(bg_oklch);
        let mut tree = Self::new(bg);
        let mut id_map: BTreeMap<u32, UiNodeId> = BTreeMap::new();
        let mut dom_to_uid: BTreeMap<String, UiNodeId> = BTreeMap::new();
        let mut pending_focus: Option<UiNodeId> = None;

        for &eid in &world.entity_order {
            let Some(ent) = world.entities.get(&eid) else {
                continue;
            };
            let parent_id = ent
                .parent
                .and_then(|pid| id_map.get(&pid).copied())
                .unwrap_or(tree.root);
            let label = ent
                .node
                .text
                .as_ref()
                .map(|t| t.content.clone())
                .unwrap_or_default();
            let kind_lc = ent.kind.to_ascii_lowercase();
            let is_container_with_text =
                matches!(kind_lc.as_str(), "card" | "panel" | "rect" | "frame") && !label.is_empty();

            // Emit explicit structured diagnostics for Tier-0 3D/physics constructs instead of silently dropping!
            if let Some(geom) = ent.node.geom {
                let is_3d_tier0 = match geom {
                    vux_math::PrimitiveGeom::ExtrudedRoundedRect { half_depth_z, .. } => {
                        half_depth_z.abs() > 1.0e-4
                    }
                    vux_math::PrimitiveGeom::Sphere { .. }
                    | vux_math::PrimitiveGeom::RoundedBox { .. }
                    | vux_math::PrimitiveGeom::Capsule { .. }
                    | vux_math::PrimitiveGeom::Torus { .. }
                    | vux_math::PrimitiveGeom::Superquadric { .. } => true,
                    _ => false,
                };
                if is_3d_tier0 {
                    diagnostics.push(DslBridgeDiagnostic {
                        entity_id: ent.id,
                        dom_id: ent.dom_id.clone(),
                        code: "VUX-BRIDGE-3D-PRIM",
                        detail: format!(
                            "Entity '{}' carries Tier-0 3D primitive ({geom:?}); lowered as 2D bounding container in Tier-1 UiTree",
                            ent.dom_id
                        ),
                    });
                }
            }
            if ent.node.field.is_some() {
                diagnostics.push(DslBridgeDiagnostic {
                    entity_id: ent.id,
                    dom_id: ent.dom_id.clone(),
                    code: "VUX-BRIDGE-FIELD",
                    detail: format!(
                        "Entity '{}' carries Tier-0 VectorFieldSpec; use Tier-0 backend or VectorCanvas for field shading",
                        ent.dom_id
                    ),
                });
            }
            if ent.node.spring.is_some() || ent.spring_state.is_some() {
                diagnostics.push(DslBridgeDiagnostic {
                    entity_id: ent.id,
                    dom_id: ent.dom_id.clone(),
                    code: "VUX-BRIDGE-SPRING",
                    detail: format!(
                        "Entity '{}' carries live Tier-0 SpringBinding; step RuntimeWorld::tick() before re-bridging",
                        ent.dom_id
                    ),
                });
            }

            let kind = match kind_lc.as_str() {
                "button" => {
                    let action_id = ent
                        .attrs
                        .get("action")
                        .or_else(|| ent.attrs.get("on_click"))
                        .and_then(vux_dsl::DslValue::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(String::from)
                        .unwrap_or_else(|| ent.dom_id.clone());
                    UiNodeKind::Button {
                        label: if label.is_empty() {
                            ent.dom_id.clone()
                        } else {
                            label.clone()
                        },
                        action_id,
                    }
                }
                "input" | "textarea" | "search" => {
                    let placeholder = ent
                        .attrs
                        .get("placeholder")
                        .and_then(vux_dsl::DslValue::as_str)
                        .map(String::from)
                        .unwrap_or_else(|| ent.dom_id.clone());
                    let value = ent
                        .attrs
                        .get("value")
                        .or_else(|| ent.attrs.get("text"))
                        .and_then(vux_dsl::DslValue::as_str)
                        .map(String::from)
                        .unwrap_or_else(|| {
                            if ent.attrs.contains_key("placeholder") && label == placeholder {
                                String::new()
                            } else {
                                label.clone()
                            }
                        });
                    let caret_pos = value.chars().count();
                    UiNodeKind::Input {
                        value,
                        placeholder,
                        caret: caret_pos,
                        focused: false,
                    }
                }
                "checkbox" => UiNodeKind::Checkbox {
                    label: label.clone(),
                    checked: ent
                        .attrs
                        .get("checked")
                        .is_some_and(vux_dsl::DslValue::as_bool),
                },
                "switch" => UiNodeKind::Switch {
                    label: label.clone(),
                    checked: ent
                        .attrs
                        .get("checked")
                        .is_some_and(vux_dsl::DslValue::as_bool),
                },
                "slider" => UiNodeKind::Slider {
                    label: label.clone(),
                    value: ent
                        .attrs
                        .get("value")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .unwrap_or(0.5),
                    min: ent
                        .attrs
                        .get("min")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .unwrap_or(0.0),
                    max: ent
                        .attrs
                        .get("max")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .unwrap_or(1.0),
                },
                "progress" | "meter" => UiNodeKind::Progress {
                    value: ent
                        .attrs
                        .get("value")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .unwrap_or(0.5),
                    max: ent
                        .attrs
                        .get("max")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .unwrap_or(1.0),
                },
                "badge" => UiNodeKind::Badge { label: label.clone() },
                "text" | "heading" | "label" | "header" => UiNodeKind::Text {
                    content: label.clone(),
                },
                "divider" => UiNodeKind::Divider,
                "scroll" => UiNodeKind::ScrollView { scroll_y: 0.0 },
                "card" | "panel" => UiNodeKind::Card,
                "modal" | "dialog" => UiNodeKind::Modal {
                    title: label.clone(),
                    open: ent.visible,
                    scrim_color: [6, 10, 18, 185],
                },
                "splat_view" | "data_splat" | "splat_viewport" => {
                    let source = ent
                        .attrs
                        .get("source")
                        .and_then(vux_dsl::DslValue::as_str)
                        .map(|s| SplatSourceRef::AssetUri(String::from(s)))
                        .unwrap_or_default();
                    let default_mode = if kind_lc == "data_splat" {
                        SplatRenderMode::DataFieldAdditive
                    } else {
                        SplatRenderMode::Radiance3D
                    };
                    let mode = ent
                        .attrs
                        .get("mode")
                        .or_else(|| ent.attrs.get("render_mode"))
                        .and_then(vux_dsl::DslValue::as_str)
                        .and_then(|s| SplatRenderMode::parse_mode(s).ok())
                        .unwrap_or(default_mode);
                    let wireframe = ent
                        .attrs
                        .get("wireframe")
                        .is_some_and(vux_dsl::DslValue::as_bool);
                    let wireframe_budget = ent
                        .attrs
                        .get("wireframe_budget")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .filter(|v| v.is_finite() && *v >= 0.0)
                        .map(|v| v.round() as u32)
                        .unwrap_or(2_048);
                    let max_splats = ent
                        .attrs
                        .get("max_splats")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .filter(|v| v.is_finite() && *v >= 1.0)
                        .map(|v| v.round() as u32)
                        .unwrap_or(250_000);
                    let slice_plane = ent.attrs.get("slice_plane").and_then(dsl_value_to_vec4_f32);
                    let iso_contours = ent
                        .attrs
                        .get("contours")
                        .or_else(|| ent.attrs.get("iso_contours"))
                        .map(dsl_value_to_f64_vec)
                        .unwrap_or_default();
                    let summary = ent
                        .attrs
                        .get("a11y_summary")
                        .or_else(|| ent.attrs.get("summary"))
                        .and_then(vux_dsl::DslValue::as_str)
                        .map(String::from)
                        .unwrap_or_else(|| {
                            if !label.is_empty() {
                                label.clone()
                            } else {
                                format!("Gaussian splat viewport {}", ent.dom_id)
                            }
                        });
                    let peak_luma_upper_bound = ent
                        .attrs
                        .get("peak_luma_upper_bound")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .filter(|v| v.is_finite())
                        .map(|v| v.clamp(0.0, 1.0) as f32)
                        .unwrap_or(0.9);
                    let mut camera = SplatCamera::default();
                    if let Some(eye) = ent.attrs.get("camera_eye").and_then(dsl_value_to_vec3_f64) {
                        camera.eye = eye;
                    }
                    if let Some(target) = ent
                        .attrs
                        .get("camera_target")
                        .and_then(dsl_value_to_vec3_f64)
                    {
                        camera.target = target;
                    }
                    if let Some(up) = ent.attrs.get("camera_up").and_then(dsl_value_to_vec3_f64) {
                        camera.up = up;
                    }
                    if let Some(fov) = ent
                        .attrs
                        .get("camera_fov_y_rad")
                        .or_else(|| ent.attrs.get("camera_fov"))
                        .and_then(vux_dsl::DslValue::as_f64)
                        .filter(|v| v.is_finite() && *v > 0.0)
                    {
                        camera.fov_y_rad = if fov > core::f64::consts::PI {
                            fov.to_radians()
                        } else {
                            fov
                        };
                    }
                    if let Some(zn) = ent
                        .attrs
                        .get("camera_z_near")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .filter(|v| v.is_finite() && *v > 0.0)
                    {
                        camera.z_near = zn;
                    }
                    if let Some(zf) = ent
                        .attrs
                        .get("camera_z_far")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .filter(|v| v.is_finite() && *v > camera.z_near)
                    {
                        camera.z_far = zf;
                    }
                    if ent
                        .attrs
                        .get("camera_orthographic")
                        .is_some_and(vux_dsl::DslValue::as_bool)
                        || ent
                            .attrs
                            .get("projection")
                            .and_then(vux_dsl::DslValue::as_str)
                            .is_some_and(|p| p.eq_ignore_ascii_case("ortho") || p.eq_ignore_ascii_case("orthographic"))
                    {
                        camera.orthographic = true;
                    }
                    UiNodeKind::SplatViewport {
                        source,
                        mode,
                        camera,
                        wireframe,
                        wireframe_budget,
                        max_splats,
                        slice_plane,
                        iso_contours,
                        semantics: SplatAccessibilitySummary {
                            summary,
                            peak_luma_upper_bound,
                        },
                        clusters: Vec::new(),
                    }
                }
                _ => UiNodeKind::Container,
            };

            let uid = tree.add_node(parent_id, ent.dom_id.clone(), kind);
            if ent.focused {
                pending_focus = Some(uid);
            }
            if let Some(n) = tree.get_mut(uid) {
                n.visible = ent.visible;
                n.a11y.disabled = !ent.enabled;
                n.a11y.focused = false;
                n.a11y.label = if matches!(n.kind, UiNodeKind::Input { .. }) {
                    ent.attrs
                        .get("aria_label")
                        .or_else(|| ent.attrs.get("label"))
                        .and_then(vux_dsl::DslValue::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(String::from)
                } else {
                    Some(if !label.is_empty() {
                        label.clone()
                    } else {
                        ent.dom_id.clone()
                    })
                };
                let explicit_gap = ent
                    .attrs
                    .get("gap")
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|g| g.is_finite() && *g >= 0.0)
                    .map(|g| g as f32);
                if matches!(kind_lc.as_str(), "row" | "hpanels" | "nav" | "tabs" | "breadcrumb") {
                    n.layout.direction = Direction::Row;
                    n.layout.gap = explicit_gap.unwrap_or(10.0);
                } else if kind_lc == "grid" {
                    let cols = ent
                        .attrs
                        .get("columns")
                        .or_else(|| ent.attrs.get("cols"))
                        .and_then(vux_dsl::DslValue::as_f64)
                        .map(|c| (c.round() as u16).clamp(1, 24))
                        .unwrap_or(2);
                    n.layout.direction = Direction::Grid { columns: cols };
                    n.layout.gap = explicit_gap.unwrap_or(12.0);
                } else if matches!(kind_lc.as_str(), "col" | "column" | "stack" | "panel" | "card" | "scroll") {
                    n.layout.direction = Direction::Column;
                    n.layout.gap = explicit_gap.unwrap_or(10.0);
                }
                if let Some(pad) = ent
                    .attrs
                    .get("pad")
                    .or_else(|| ent.attrs.get("padding"))
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v >= 0.0)
                {
                    n.layout.padding = [pad as f32; 4];
                }
                if let Some(m) = ent
                    .attrs
                    .get("margin")
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite())
                {
                    n.layout.margin = [m as f32; 4];
                }
                if let Some(w) = ent
                    .attrs
                    .get("w")
                    .or_else(|| ent.attrs.get("width"))
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v > 0.0)
                {
                    n.layout.width = SizeLength::Px(w as f32);
                }
                if let Some(h) = ent
                    .attrs
                    .get("h")
                    .or_else(|| ent.attrs.get("height"))
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v > 0.0)
                {
                    n.layout.height = SizeLength::Px(h as f32);
                }
                if let Some(mw) = ent
                    .attrs
                    .get("min_w")
                    .or_else(|| ent.attrs.get("min_width"))
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v > 0.0)
                {
                    n.layout.min_width = SizeLength::Px(mw as f32);
                }
                if let Some(mh) = ent
                    .attrs
                    .get("min_h")
                    .or_else(|| ent.attrs.get("min_height"))
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v > 0.0)
                {
                    n.layout.min_height = SizeLength::Px(mh as f32);
                }
                if let Some(xw) = ent
                    .attrs
                    .get("max_w")
                    .or_else(|| ent.attrs.get("max_width"))
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v > 0.0)
                {
                    n.layout.max_width = SizeLength::Px(xw as f32);
                }
                if let Some(xh) = ent
                    .attrs
                    .get("max_h")
                    .or_else(|| ent.attrs.get("max_height"))
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v > 0.0)
                {
                    n.layout.max_height = SizeLength::Px(xh as f32);
                }
                if let Some(fg) = ent
                    .attrs
                    .get("flex_grow")
                    .or_else(|| ent.attrs.get("grow"))
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v >= 0.0)
                {
                    n.layout.flex_grow = fg as f32;
                }
                if ent.attrs.get("wrap").is_some_and(vux_dsl::DslValue::as_bool) {
                    n.layout.wrap = true;
                }
                if let Some(al) = ent.attrs.get("align").and_then(vux_dsl::DslValue::as_str) {
                    n.layout.align_items = match al {
                        "start" => AlignMode::Start,
                        "center" => AlignMode::Center,
                        "end" => AlignMode::End,
                        _ => AlignMode::Stretch,
                    };
                }
                if let Some(js) = ent.attrs.get("justify").and_then(vux_dsl::DslValue::as_str) {
                    n.layout.justify_content = match js {
                        "center" => JustifyMode::Center,
                        "end" => JustifyMode::End,
                        "space-between" | "spaceBetween" => JustifyMode::SpaceBetween,
                        "space-around" | "spaceAround" => JustifyMode::SpaceAround,
                        _ => JustifyMode::Start,
                    };
                }
                if let Some(r) = ent
                    .attrs
                    .get("radius")
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v >= 0.0)
                {
                    n.paint.corner_radius = r as f32;
                }
                if let vux_math::PaintStyle::Solid(stroke) = ent.node.material.stroke
                    && ent.node.material.stroke_width > 0.0
                    && !matches!(kind_lc.as_str(), "text" | "heading" | "label" | "header")
                {
                    n.paint.border_color = Some(oklch_to_srgb_u8(stroke));
                    n.paint.border_width = ent.node.material.stroke_width as f32;
                }
                // CRITICAL FIX: Never copy `fill.a` into `n.paint.opacity` (which hides transparent-bg
                // `text` nodes & fades `row`/`col` subtrees to 0.35^depth!). Encode fill alpha solely in
                // `paint.background` RGBA and preserve `paint.opacity = 1.0` unless explicitly overridden.
                if let vux_math::PaintStyle::Solid(fill) = ent.node.material.fill
                    && !matches!(
                        kind_lc.as_str(),
                        "text" | "heading" | "label" | "header" | "checkbox" | "switch" | "splat_view" | "data_splat" | "splat_viewport"
                    )
                {
                    if fill.a > 0.01 {
                        n.paint.background = Some(oklch_to_srgb_u8(fill));
                    } else if matches!(kind_lc.as_str(), "card" | "panel") {
                        n.paint.background = None;
                        n.paint.shadow_blur = 0.0;
                        n.paint.shadow_color = None;
                    }
                }
                if let Some(op) = ent
                    .attrs
                    .get("opacity")
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite())
                {
                    n.paint.opacity = op.clamp(0.0, 1.0) as f32;
                } else {
                    n.paint.opacity = 1.0;
                }
                if matches!(kind_lc.as_str(), "splat_view" | "data_splat" | "splat_viewport") {
                    if let Some(w) = ent
                        .attrs
                        .get("w")
                        .or_else(|| ent.attrs.get("width"))
                        .and_then(vux_dsl::DslValue::as_f64)
                        .filter(|v| v.is_finite() && *v > 0.0)
                    {
                        n.layout.width = SizeLength::Px(w as f32);
                    }
                    if let Some(h) = ent
                        .attrs
                        .get("h")
                        .or_else(|| ent.attrs.get("height"))
                        .and_then(vux_dsl::DslValue::as_f64)
                        .filter(|v| v.is_finite() && *v > 0.0)
                    {
                        n.layout.height = SizeLength::Px(h as f32);
                    }
                    if let UiNodeKind::SplatViewport { ref semantics, .. } = n.kind
                        && !semantics.summary.is_empty()
                    {
                        n.a11y.description = Some(semantics.summary.clone());
                    }
                }
                if let Some(ref txt) = ent.node.text {
                    n.text_style.color = oklch_to_srgb_u8(txt.color);
                    if txt.style.size_em > 0.0 {
                        n.text_style.font_size = (txt.style.size_em as f32).clamp(10.0, 72.0);
                    }
                    n.text_style.weight = if kind_lc == "header" {
                        700.0
                    } else {
                        txt.style.weight as f32
                    };
                }
            }
            if is_container_with_text {
                let txt_id = tree.add_node(
                    uid,
                    format!("{}_label", ent.dom_id),
                    UiNodeKind::Text { content: label },
                );
                if let (Some(tn), Some(txt)) = (tree.get_mut(txt_id), &ent.node.text) {
                    tn.text_style.color = oklch_to_srgb_u8(txt.color);
                    if txt.style.size_em > 0.0 {
                        tn.text_style.font_size = (txt.style.size_em as f32).clamp(10.0, 72.0);
                    }
                    tn.text_style.weight = txt.style.weight as f32;
                }
            }
            id_map.insert(ent.id, uid);
            dom_to_uid.insert(ent.dom_id.clone(), uid);
        }

        // Surface open navigation modals preserving any declared DSL modal entity & its real children!
        // Only synthesize a fallback dismiss button if the modal has zero interactive descendants.
        for modal_name in &world.nav.pointer.modal_stack {
            let mid = if let Some(&existing_uid) = dom_to_uid.get(modal_name)
                && tree
                    .get(existing_uid)
                    .is_some_and(|n| matches!(n.kind, UiNodeKind::Modal { .. }))
            {
                if let Some(m) = tree.get_mut(existing_uid) {
                    m.visible = true;
                    m.z_index = 1000;
                    if let UiNodeKind::Modal { open, .. } = &mut m.kind {
                        *open = true;
                    }
                }
                existing_uid
            } else {
                let synth = tree.add_node(
                    tree.root,
                    format!("modal_{modal_name}"),
                    UiNodeKind::Modal {
                        title: modal_name.clone(),
                        open: true,
                        scrim_color: [6, 10, 18, 185],
                    },
                );
                if let Some(m) = tree.get_mut(synth) {
                    m.z_index = 1000;
                }
                synth
            };
            let mut has_interactive = false;
            let mut stack = tree
                .get(mid)
                .map(|n| n.children.clone())
                .unwrap_or_default();
            let mut seen = BTreeSet::new();
            while let Some(cid) = stack.pop() {
                if !seen.insert(cid) {
                    continue;
                }
                if let Some(child) = tree.get(cid) {
                    if child.visible && child.is_interactive() && !child.a11y.disabled {
                        has_interactive = true;
                        break;
                    }
                    stack.extend(child.children.iter().copied());
                }
            }
            if !has_interactive {
                let _ = tree.add_node(
                    mid,
                    format!("modal_{modal_name}_dismiss"),
                    UiNodeKind::Button {
                        label: String::from("Close"),
                        action_id: format!("modal.close.{modal_name}"),
                    },
                );
            }
        }

        // Bridge active resolved 5-tier context menu into Tier-1 `UiNodeKind::ContextMenu`!
        if !world.last_context_menu.is_empty()
            && let Some((ax, ay)) = world.active_context_menu_pos
            && ax.is_finite()
            && ay.is_finite()
        {
            let items: Vec<MenuItemSpec> = world
                .last_context_menu
                .iter()
                .map(|cm| MenuItemSpec {
                    id: cm.id.clone(),
                    label: cm.label.clone(),
                    shortcut: cm.shortcut.clone(),
                    icon: None,
                    disabled: false,
                    separator: false,
                })
                .collect();
            let cm_id = tree.add_node(
                tree.root,
                "dsl_context_menu",
                UiNodeKind::ContextMenu {
                    items,
                    open: true,
                    anchor_x: ax as f32,
                    anchor_y: ay as f32,
                },
            );
            if let Some(cm_node) = tree.get_mut(cm_id) {
                cm_node.z_index = 900;
            }
        }

        if let Some(fid) = pending_focus {
            let _ = tree.set_focus(fid);
        }

        (tree, diagnostics)
    }
}

fn dsl_value_to_vec3_f64(val: &vux_dsl::DslValue) -> Option<[f64; 3]> {
    match val {
        vux_dsl::DslValue::Vec3(v) if v.iter().all(|x| x.is_finite()) => Some(*v),
        vux_dsl::DslValue::List(items) if items.len() >= 3 => {
            let x = items[0].as_f64()?;
            let y = items[1].as_f64()?;
            let z = items[2].as_f64()?;
            Some([x, y, z])
        }
        _ => None,
    }
}

fn dsl_value_to_vec4_f32(val: &vux_dsl::DslValue) -> Option<[f32; 4]> {
    if let vux_dsl::DslValue::List(items) = val
        && items.len() >= 4
    {
        let a = items[0].as_f64()? as f32;
        let b = items[1].as_f64()? as f32;
        let c = items[2].as_f64()? as f32;
        let d = items[3].as_f64()? as f32;
        if a.is_finite() && b.is_finite() && c.is_finite() && d.is_finite() {
            return Some([a, b, c, d]);
        }
    }
    None
}

fn dsl_value_to_f64_vec(val: &vux_dsl::DslValue) -> Vec<f64> {
    match val {
        vux_dsl::DslValue::List(items) => items.iter().filter_map(vux_dsl::DslValue::as_f64).collect(),
        vux_dsl::DslValue::Number(v) if v.is_finite() => vec![*v],
        _ => Vec::new(),
    }
}
