//! Bootstrap-class 8-column responsive grid lowered exclusively via `vux_semantic::layout` (`REQ-SEM-01`).

use vux_runtime::builder::{Element, card, col};
use vux_semantic::{
    BreakpointSpec, BreakpointTier, ContainerMaxWidth, GridItemSpec, GridSpec, GridTrackRect,
    ResponsiveValue, SemError, lower_grid_to_element, solve_responsive_grid,
};

/// Bootstrap-class five-tier responsive viewport breakpoints for the 8-column grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WebBreakpoint {
    /// `< 576px`
    Xs,
    /// `576px .. 768px`
    Sm,
    /// `768px .. 992px`
    Md,
    /// `992px .. 1200px`
    Lg,
    /// `>= 1200px`
    Xl,
}

impl WebBreakpoint {
    #[inline]
    pub const fn to_tier(self) -> BreakpointTier {
        match self {
            Self::Xs => BreakpointTier::Tier0,
            Self::Sm => BreakpointTier::Tier1,
            Self::Md => BreakpointTier::Tier2,
            Self::Lg => BreakpointTier::Tier3,
            Self::Xl => BreakpointTier::Tier4,
        }
    }

    #[inline]
    pub const fn from_tier(tier: BreakpointTier) -> Self {
        match tier {
            BreakpointTier::Tier0 => Self::Xs,
            BreakpointTier::Tier1 => Self::Sm,
            BreakpointTier::Tier2 => Self::Md,
            BreakpointTier::Tier3 => Self::Lg,
            BreakpointTier::Tier4 => Self::Xl,
        }
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Xs => "xs (<576)",
            Self::Sm => "sm (576..768)",
            Self::Md => "md (768..992)",
            Self::Lg => "lg (992..1200)",
            Self::Xl => "xl (>=1200)",
        }
    }

    /// Resolves `viewport_w` using `vux_semantic::layout::BreakpointSpec::default()`.
    pub fn from_viewport_width(viewport_w: f64) -> Result<Self, SemError> {
        let tier = BreakpointSpec::default().resolve(viewport_w)?;
        Ok(Self::from_tier(tier))
    }
}

/// Container max-width behavior across responsive breakpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WebContainerKind {
    /// `100%` (`xs`), `540px` (`sm`), `720px` (`md`), `960px` (`lg`), `1140px` (`xl`).
    #[default]
    Standard,
    /// `100%` fluid width at all breakpoints.
    Fluid,
}

impl WebContainerKind {
    pub const fn max_widths(self) -> [ContainerMaxWidth; 5] {
        match self {
            Self::Standard => [
                ContainerMaxWidth::Percent100,
                ContainerMaxWidth::FixedPx(540.0),
                ContainerMaxWidth::FixedPx(720.0),
                ContainerMaxWidth::FixedPx(960.0),
                ContainerMaxWidth::FixedPx(1140.0),
            ],
            Self::Fluid => [ContainerMaxWidth::Fluid; 5],
        }
    }
}

/// Responsive 8-column grid item builder lowering directly to [`GridItemSpec`].
#[derive(Debug, Clone)]
pub struct WebColumn {
    pub key: String,
    pub span: ResponsiveValue<u16>,
    pub offset: ResponsiveValue<u16>,
    pub order: ResponsiveValue<i32>,
    pub min_height: f64,
    pub padding: f32,
    pub use_card: bool,
    pub children: Vec<Element>,
    pub nested: Option<WebRow>,
}

impl Default for WebColumn {
    fn default() -> Self {
        Self::new()
    }
}

impl WebColumn {
    pub fn new() -> Self {
        Self {
            key: String::new(),
            span: ResponsiveValue::new(8),
            offset: ResponsiveValue::new(0),
            order: ResponsiveValue::new(0),
            min_height: 44.0,
            padding: 0.0,
            use_card: false,
            children: Vec::new(),
            nested: None,
        }
    }

    pub fn with_key(key: impl Into<String>) -> Self {
        Self::new().key(key)
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }

    pub fn xs(mut self, span: u16) -> Self {
        self.span.base = span;
        self.span.overrides[BreakpointTier::Tier0.index()] = Some(span);
        self
    }

    pub fn sm(mut self, span: u16) -> Self {
        self.span = self.span.at(BreakpointTier::Tier1, span);
        self
    }

    pub fn md(mut self, span: u16) -> Self {
        self.span = self.span.at(BreakpointTier::Tier2, span);
        self
    }

    pub fn lg(mut self, span: u16) -> Self {
        self.span = self.span.at(BreakpointTier::Tier3, span);
        self
    }

    pub fn xl(mut self, span: u16) -> Self {
        self.span = self.span.at(BreakpointTier::Tier4, span);
        self
    }

    pub fn offset_xs(mut self, offset: u16) -> Self {
        self.offset.base = offset;
        self.offset.overrides[BreakpointTier::Tier0.index()] = Some(offset);
        self
    }

    pub fn offset_sm(mut self, offset: u16) -> Self {
        self.offset = self.offset.at(BreakpointTier::Tier1, offset);
        self
    }

    pub fn offset_md(mut self, offset: u16) -> Self {
        self.offset = self.offset.at(BreakpointTier::Tier2, offset);
        self
    }

    pub fn offset_lg(mut self, offset: u16) -> Self {
        self.offset = self.offset.at(BreakpointTier::Tier3, offset);
        self
    }

    pub fn offset_xl(mut self, offset: u16) -> Self {
        self.offset = self.offset.at(BreakpointTier::Tier4, offset);
        self
    }

    pub fn order_xs(mut self, order: i32) -> Self {
        self.order.base = order;
        self.order.overrides[BreakpointTier::Tier0.index()] = Some(order);
        self
    }

    pub fn order_sm(mut self, order: i32) -> Self {
        self.order = self.order.at(BreakpointTier::Tier1, order);
        self
    }

    pub fn order_md(mut self, order: i32) -> Self {
        self.order = self.order.at(BreakpointTier::Tier2, order);
        self
    }

    pub fn order_lg(mut self, order: i32) -> Self {
        self.order = self.order.at(BreakpointTier::Tier3, order);
        self
    }

    pub fn order_xl(mut self, order: i32) -> Self {
        self.order = self.order.at(BreakpointTier::Tier4, order);
        self
    }

    pub fn min_height(mut self, h: f64) -> Self {
        self.min_height = h;
        self
    }

    pub fn pad(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }

    pub fn card_surface(mut self, enabled: bool) -> Self {
        self.use_card = enabled;
        if enabled && self.padding == 0.0 {
            self.padding = 12.0;
        }
        self
    }

    pub fn child(mut self, el: Element) -> Self {
        self.children.push(el);
        self
    }

    pub fn children<I: IntoIterator<Item = Element>>(mut self, iter: I) -> Self {
        self.children.extend(iter);
        self
    }

    /// Attaches a nested 8-column subgrid inside this column.
    pub fn nest(mut self, sub_row: WebRow) -> Self {
        self.nested = Some(sub_row);
        self
    }

    pub fn to_grid_item_spec(&self, fallback_key: &str) -> GridItemSpec {
        let key = if self.key.is_empty() {
            fallback_key.to_string()
        } else {
            self.key.clone()
        };
        GridItemSpec {
            key,
            span: self.span.clone(),
            offset: self.offset.clone(),
            order: self.order.clone(),
            min_height: self.min_height,
        }
    }
}

/// Responsive 8-column row container delegating layout solving & lowering to `vux_semantic::layout`.
#[derive(Debug, Clone)]
pub struct WebRow {
    pub key: Option<String>,
    pub gutter_x: f64,
    pub gutter_y: f64,
    pub columns: Vec<WebColumn>,
}

impl Default for WebRow {
    fn default() -> Self {
        Self::new()
    }
}

impl WebRow {
    pub fn new() -> Self {
        Self {
            key: None,
            gutter_x: 16.0,
            gutter_y: 16.0,
            columns: Vec::new(),
        }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn gutter(mut self, gutter: f64) -> Self {
        self.gutter_x = gutter;
        self.gutter_y = gutter;
        self
    }

    pub fn gutter_xy(mut self, gutter_x: f64, gutter_y: f64) -> Self {
        self.gutter_x = gutter_x;
        self.gutter_y = gutter_y;
        self
    }

    pub fn col(mut self, column: WebColumn) -> Self {
        self.columns.push(column);
        self
    }

    pub fn columns<I: IntoIterator<Item = WebColumn>>(mut self, iter: I) -> Self {
        self.columns.extend(iter);
        self
    }

    /// Convenience helper nesting `sub_row` inside a full-width or configured [`WebColumn`].
    pub fn nest(mut self, column: WebColumn, sub_row: WebRow) -> Self {
        self.columns.push(column.nest(sub_row));
        self
    }

    pub fn item_specs(&self, row_prefix: &str) -> Vec<GridItemSpec> {
        self.columns
            .iter()
            .enumerate()
            .map(|(i, c)| c.to_grid_item_spec(&format!("{row_prefix}_col_{i}")))
            .collect()
    }

    /// Solves track geometry strictly via `vux_semantic::layout::solve_responsive_grid`.
    pub fn solve(&self, spec: &GridSpec, viewport_w: f64) -> Result<Vec<GridTrackRect>, SemError> {
        let mut row_spec = spec.clone();
        row_spec.gutter_x = self.gutter_x;
        row_spec.gutter_y = self.gutter_y;
        let items = self.item_specs(self.key.as_deref().unwrap_or("row"));
        solve_responsive_grid(&row_spec, &items, viewport_w)
    }

    /// Lowers this row (and any nested 8-col subgrids) exclusively through `vux_semantic::layout`.
    pub fn lower_with_spec(&self, spec: &GridSpec, viewport_w: f64) -> Result<Element, SemError> {
        let mut row_spec = spec.clone();
        row_spec.gutter_x = self.gutter_x;
        row_spec.gutter_y = self.gutter_y;
        let prefix = self.key.as_deref().unwrap_or("row");
        let items = self.item_specs(prefix);
        let solved = solve_responsive_grid(&row_spec, &items, viewport_w)?;

        // Map solved widths by original item index so nested subgrids stay strictly contained
        // inside their parent column's inner content width.
        let mut solved_widths = vec![0.0f64; self.columns.len()];
        for rect in &solved {
            if rect.item_index < solved_widths.len() {
                solved_widths[rect.item_index] = rect.w;
            }
        }

        let mut elements = Vec::with_capacity(self.columns.len());
        for (idx, c) in self.columns.iter().enumerate() {
            let item_key = items[idx].key.clone();
            let mut inner_card = if c.use_card {
                card().pad(c.padding).gap(8.0).width_pct(100.0)
            } else {
                col().pad(c.padding).gap(8.0).width_pct(100.0)
            };
            inner_card = inner_card.min_size(24.0, c.min_height as f32);
            let mobile_inset = if c.use_card && viewport_w < 576.0 {
                10.0
            } else {
                0.0
            };
            for ch in c.children.clone() {
                inner_card = inner_card.child(ch);
            }
            if let Some(ref sub_row) = c.nested {
                let border_reserve = if c.use_card { 2.0 } else { 0.0 };
                let inner_avail = (solved_widths[idx]
                    - (c.padding as f64) * 2.0
                    - (mobile_inset as f64) * 2.0
                    - border_reserve)
                    .max(1.0);
                let nested_spec = GridSpec {
                    columns: 8,
                    gutter_x: sub_row.gutter_x,
                    gutter_y: sub_row.gutter_y,
                    breakpoints: row_spec.breakpoints,
                    max_widths: [ContainerMaxWidth::FixedPx(inner_avail); 5],
                };
                let nested_el = sub_row.lower_with_spec(&nested_spec, viewport_w)?;
                inner_card = inner_card.child(nested_el);
            }
            let container = if mobile_inset > 0.0 {
                col()
                    .key(item_key)
                    .pad_xy(mobile_inset, 0.0)
                    .min_size(24.0, c.min_height as f32)
                    .child(inner_card)
            } else {
                inner_card.key(item_key)
            };
            elements.push(container);
        }

        let mut lowered = lower_grid_to_element(&row_spec, &items, elements, viewport_w)?;
        if let Some(ref k) = self.key {
            lowered = lowered.key(k.clone());
        }
        Ok(lowered)
    }
}

/// Top-level 8-column responsive Bootstrap-class container backed by [`GridSpec`].
#[derive(Debug, Clone)]
pub struct WebContainer {
    pub key: String,
    pub kind: WebContainerKind,
    pub gutter_x: f64,
    pub gutter_y: f64,
    pub rows: Vec<WebRow>,
}

impl Default for WebContainer {
    fn default() -> Self {
        Self::standard()
    }
}

impl WebContainer {
    pub fn new(kind: WebContainerKind) -> Self {
        Self {
            key: String::from("web_container"),
            kind,
            gutter_x: 16.0,
            gutter_y: 16.0,
            rows: Vec::new(),
        }
    }

    pub fn standard() -> Self {
        Self::new(WebContainerKind::Standard)
    }

    pub fn fluid() -> Self {
        Self::new(WebContainerKind::Fluid)
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }

    pub fn gutter(mut self, gutter: f64) -> Self {
        self.gutter_x = gutter;
        self.gutter_y = gutter;
        self
    }

    pub fn gutter_xy(mut self, gutter_x: f64, gutter_y: f64) -> Self {
        self.gutter_x = gutter_x;
        self.gutter_y = gutter_y;
        self
    }

    pub fn row(mut self, row: WebRow) -> Self {
        self.rows.push(row);
        self
    }

    pub fn to_grid_spec(&self) -> GridSpec {
        GridSpec {
            columns: 8,
            gutter_x: self.gutter_x,
            gutter_y: self.gutter_y,
            breakpoints: BreakpointSpec::default(),
            max_widths: self.kind.max_widths(),
        }
    }

    pub fn container_width(&self, viewport_w: f64) -> Result<f64, SemError> {
        self.to_grid_spec().container_width(viewport_w)
    }

    pub fn solve_all(&self, viewport_w: f64) -> Result<Vec<Vec<GridTrackRect>>, SemError> {
        let spec = self.to_grid_spec();
        self.rows
            .iter()
            .map(|r| r.solve(&spec, viewport_w))
            .collect()
    }

    pub fn lower(&self, viewport_w: f64) -> Result<Element, SemError> {
        let spec = self.to_grid_spec();
        let container_w = spec.container_width(viewport_w)?;
        let mut root = col()
            .key(self.key.clone())
            .width_px(container_w as f32)
            .pad_xy(0.0, 8.0)
            .gap(self.gutter_y as f32);
        for r in &self.rows {
            root = root.child(r.lower_with_spec(&spec, viewport_w)?);
        }
        Ok(root)
    }

    /// Safe lowering guard for degenerate viewports (`0x0`, negative, or non-finite).
    pub fn lower_safe(&self, viewport_w: f64) -> Element {
        if !viewport_w.is_finite() || viewport_w <= 0.0 {
            return col()
                .key(format!("{}_degenerate", self.key))
                .min_size(24.0, 24.0);
        }
        self.lower(viewport_w).unwrap_or_else(|_| {
            col()
                .key(format!("{}_fallback", self.key))
                .min_size(24.0, 24.0)
        })
    }
}
