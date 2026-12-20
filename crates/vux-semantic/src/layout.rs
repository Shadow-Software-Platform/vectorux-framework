//! Domain-Agnostic Responsive Multi-Column Track Layout Solver & Taffy Lowering (`REQ-SEM-01`).

use vux_runtime::builder::{Element, col, grid};
use vux_runtime::scene::SizeLength;

use crate::error::{SemDiagCode, SemError, norm_zero_f64, require_finite_f64};

/// Five mobile-first responsive breakpoint tiers (`Tier0` narrowest -> `Tier4` widest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(u8)]
pub enum BreakpointTier {
    #[default]
    Tier0 = 0,
    Tier1 = 1,
    Tier2 = 2,
    Tier3 = 3,
    Tier4 = 4,
}

impl BreakpointTier {
    pub const ALL: [Self; 5] = [
        Self::Tier0,
        Self::Tier1,
        Self::Tier2,
        Self::Tier3,
        Self::Tier4,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// Ordered ascending viewport width thresholds separating `Tier0..Tier4`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BreakpointSpec {
    pub thresholds: [f64; 4],
}

impl Default for BreakpointSpec {
    fn default() -> Self {
        Self {
            thresholds: [576.0, 768.0, 992.0, 1200.0],
        }
    }
}

impl BreakpointSpec {
    pub fn validate(&self) -> Result<(), SemError> {
        let mut prev = 0.0;
        for (i, &t) in self.thresholds.iter().enumerate() {
            let v = require_finite_f64(t, "BreakpointSpec::threshold")?;
            if v <= prev {
                return Err(SemError::InvalidConstraint {
                    code: SemDiagCode::InvalidGridConstraint,
                    detail: format!(
                        "Breakpoint threshold[{i}] ({v}) must be strictly greater than previous ({prev})"
                    ),
                });
            }
            prev = v;
        }
        Ok(())
    }

    /// Resolves `viewport_w` into `BreakpointTier`, rejecting non-finite or `<= 0` widths.
    pub fn resolve(&self, viewport_w: f64) -> Result<BreakpointTier, SemError> {
        self.validate()?;
        let vw = require_finite_f64(viewport_w, "viewport_w")?;
        if vw <= 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("viewport_w must be > 0, got {vw}"),
            });
        }
        if vw < self.thresholds[0] {
            Ok(BreakpointTier::Tier0)
        } else if vw < self.thresholds[1] {
            Ok(BreakpointTier::Tier1)
        } else if vw < self.thresholds[2] {
            Ok(BreakpointTier::Tier2)
        } else if vw < self.thresholds[3] {
            Ok(BreakpointTier::Tier3)
        } else {
            Ok(BreakpointTier::Tier4)
        }
    }
}

/// Mobile-first responsive property cascading downward from `tier` to `Tier0` and `base`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponsiveValue<T> {
    pub base: T,
    pub overrides: [Option<T>; 5],
}

impl<T: Clone> ResponsiveValue<T> {
    pub fn new(base: T) -> Self {
        Self {
            base,
            overrides: [None, None, None, None, None],
        }
    }

    pub fn at(mut self, tier: BreakpointTier, value: T) -> Self {
        self.overrides[tier.index()] = Some(value);
        self
    }

    pub fn resolve(&self, tier: BreakpointTier) -> &T {
        let mut idx = tier.index() as isize;
        while idx >= 0 {
            if let Some(ref val) = self.overrides[idx as usize] {
                return val;
            }
            idx -= 1;
        }
        &self.base
    }
}

/// Container max-width behavior per breakpoint tier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ContainerMaxWidth {
    Percent100,
    FixedPx(f64),
    Fluid,
}

/// Responsive multi-column grid specification (`columns` tracks, gutters, and per-tier max widths).
#[derive(Debug, Clone, PartialEq)]
pub struct GridSpec {
    pub columns: u16,
    pub gutter_x: f64,
    pub gutter_y: f64,
    pub breakpoints: BreakpointSpec,
    pub max_widths: [ContainerMaxWidth; 5],
}

impl Default for GridSpec {
    fn default() -> Self {
        Self {
            columns: 8,
            gutter_x: 16.0,
            gutter_y: 16.0,
            breakpoints: BreakpointSpec::default(),
            max_widths: [
                ContainerMaxWidth::Percent100,
                ContainerMaxWidth::FixedPx(540.0),
                ContainerMaxWidth::FixedPx(720.0),
                ContainerMaxWidth::FixedPx(960.0),
                ContainerMaxWidth::FixedPx(1140.0),
            ],
        }
    }
}

impl GridSpec {
    pub fn validate(&self) -> Result<(), SemError> {
        if self.columns == 0 || self.columns > 64 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("Grid columns must be in 1..=64, got {}", self.columns),
            });
        }
        let gx = require_finite_f64(self.gutter_x, "GridSpec::gutter_x")?;
        let gy = require_finite_f64(self.gutter_y, "GridSpec::gutter_y")?;
        if gx < 0.0 || gy < 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("Grid gutters must be >= 0, got ({gx}, {gy})"),
            });
        }
        self.breakpoints.validate()?;
        for (i, mw) in self.max_widths.iter().enumerate() {
            if let ContainerMaxWidth::FixedPx(px) = mw {
                let p = require_finite_f64(*px, "GridSpec::max_widths")?;
                if p <= 0.0 {
                    return Err(SemError::InvalidDimension {
                        code: SemDiagCode::InvalidDimension,
                        detail: format!("Grid max_widths[{i}] FixedPx must be > 0, got {p}"),
                    });
                }
            }
        }
        Ok(())
    }

    /// Computes effective container width in pixels for `viewport_w`.
    pub fn container_width(&self, viewport_w: f64) -> Result<f64, SemError> {
        self.validate()?;
        let tier = self.breakpoints.resolve(viewport_w)?;
        let vw = require_finite_f64(viewport_w, "viewport_w")?;
        let w = match self.max_widths[tier.index()] {
            ContainerMaxWidth::Percent100 | ContainerMaxWidth::Fluid => vw,
            ContainerMaxWidth::FixedPx(px) => vw.min(px),
        };
        Ok(norm_zero_f64(w))
    }
}

/// Grid item placement constraints across responsive breakpoints.
#[derive(Debug, Clone, PartialEq)]
pub struct GridItemSpec {
    pub key: String,
    pub span: ResponsiveValue<u16>,
    pub offset: ResponsiveValue<u16>,
    pub order: ResponsiveValue<i32>,
    pub min_height: f64,
}

impl GridItemSpec {
    pub fn new(key: impl Into<String>, base_span: u16) -> Self {
        Self {
            key: key.into(),
            span: ResponsiveValue::new(base_span),
            offset: ResponsiveValue::new(0),
            order: ResponsiveValue::new(0),
            min_height: 40.0,
        }
    }
}

/// Deterministic solved geometry and Taffy track placement for one grid item.
#[derive(Debug, Clone, PartialEq)]
pub struct GridTrackRect {
    pub item_index: usize,
    pub key: String,
    pub row_index: usize,
    pub col_start: u16,
    pub col_span: u16,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub order: i32,
}

/// Solves exact responsive multi-column row wrapping, column tracks, offsets, and visual order.
pub fn solve_responsive_grid(
    spec: &GridSpec,
    items: &[GridItemSpec],
    viewport_w: f64,
) -> Result<Vec<GridTrackRect>, SemError> {
    spec.validate()?;
    let tier = spec.breakpoints.resolve(viewport_w)?;
    let container_w = spec.container_width(viewport_w)?;
    let total_gutter = (spec.columns.saturating_sub(1) as f64) * spec.gutter_x;
    let avail_w = container_w - total_gutter;
    if !avail_w.is_finite() || avail_w <= 0.0 {
        return Err(SemError::InvalidDimension {
            code: SemDiagCode::InvalidDimension,
            detail: format!(
                "Available track width <= 0 ({avail_w}) for container_w={container_w}, gutter_x={}",
                spec.gutter_x
            ),
        });
    }
    let col_unit = avail_w / (spec.columns as f64);

    if items.is_empty() {
        return Ok(Vec::new());
    }

    struct ResolvedItem<'a> {
        orig_idx: usize,
        key: &'a str,
        span: u16,
        offset: u16,
        order: i32,
        min_height: f64,
    }

    let mut resolved = Vec::with_capacity(items.len());
    for (orig_idx, item) in items.iter().enumerate() {
        let span = *item.span.resolve(tier);
        let offset = *item.offset.resolve(tier);
        let order = *item.order.resolve(tier);
        let mh = require_finite_f64(item.min_height, "GridItemSpec::min_height")?;
        if mh < 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("Item '{}' min_height must be >= 0, got {mh}", item.key),
            });
        }
        if span == 0 || span > spec.columns {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidGridConstraint,
                detail: format!(
                    "Item '{}' span ({span}) must be in 1..={}",
                    item.key, spec.columns
                ),
            });
        }
        if offset.saturating_add(span) > spec.columns {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidGridConstraint,
                detail: format!(
                    "Item '{}' offset ({offset}) + span ({span}) exceeds {} columns",
                    item.key, spec.columns
                ),
            });
        }
        resolved.push(ResolvedItem {
            orig_idx,
            key: &item.key,
            span,
            offset,
            order,
            min_height: mh,
        });
    }

    // Deterministic visual order sort: (resolved_order, original_index).
    resolved.sort_by_key(|r| (r.order, r.orig_idx));

    let mut out = Vec::with_capacity(resolved.len());
    let mut row_index = 0usize;
    let mut cursor_col = 0u16;
    let mut y_cursor = 0.0f64;
    let mut row_max_h = 0.0f64;

    for r in resolved {
        if cursor_col.saturating_add(r.offset).saturating_add(r.span) > spec.columns {
            row_index += 1;
            cursor_col = 0;
            y_cursor += row_max_h + spec.gutter_y;
            row_max_h = 0.0;
        }
        let col_start_0 = cursor_col + r.offset;
        let col_start = col_start_0 + 1;
        let x = norm_zero_f64((col_start_0 as f64) * (col_unit + spec.gutter_x));
        let y = norm_zero_f64(y_cursor);
        let w = norm_zero_f64(
            (r.span as f64) * col_unit + ((r.span.saturating_sub(1)) as f64) * spec.gutter_x,
        );
        let h = norm_zero_f64(r.min_height);
        cursor_col = col_start_0 + r.span;
        row_max_h = row_max_h.max(h);

        out.push(GridTrackRect {
            item_index: r.orig_idx,
            key: r.key.to_string(),
            row_index,
            col_start,
            col_span: r.span,
            x,
            y,
            w,
            h,
            order: r.order,
        });
    }

    Ok(out)
}

/// Lowers solved responsive grid items into per-row `vux_runtime::builder::grid(columns)` containers
/// sorted by `(resolved_order, original_index)` with clamped `1 <= col_start` and
/// `col_start + col_span - 1 <= columns`.
pub fn lower_grid_to_element(
    spec: &GridSpec,
    items: &[GridItemSpec],
    children: Vec<Element>,
    viewport_w: f64,
) -> Result<Element, SemError> {
    if items.len() != children.len() {
        return Err(SemError::InvalidConstraint {
            code: SemDiagCode::InvalidGridConstraint,
            detail: format!(
                "lower_grid_to_element length mismatch: {} items vs {} elements",
                items.len(),
                children.len()
            ),
        });
    }

    let solved = solve_responsive_grid(spec, items, viewport_w)?;
    let container_w = spec.container_width(viewport_w)?;
    let mut child_slots: Vec<Option<Element>> = children.into_iter().map(Some).collect();

    let mut root = col()
        .width_px(container_w as f32)
        .gap(spec.gutter_y as f32);

    if solved.is_empty() {
        return Ok(root);
    }

    let mut row_idx = solved[0].row_index;
    let mut row_el = grid(spec.columns)
        .width(SizeLength::Percent(100.0))
        .gaps(spec.gutter_x as f32, spec.gutter_y as f32);

    for rect in solved {
        if rect.row_index != row_idx {
            root = root.child(row_el);
            row_idx = rect.row_index;
            row_el = grid(spec.columns)
                .width(SizeLength::Percent(100.0))
                .gaps(spec.gutter_x as f32, spec.gutter_y as f32);
        }
        let Some(child) = child_slots[rect.item_index].take() else {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidGridConstraint,
                detail: format!("Duplicate grid item index {}", rect.item_index),
            });
        };
        let clamped_start = rect.col_start.clamp(1, spec.columns);
        let max_span = spec.columns - clamped_start + 1;
        let clamped_span = rect.col_span.clamp(1, max_span);
        let placed = child.col_start(clamped_start).col_span(clamped_span);
        row_el = row_el.child(placed);
    }
    root = root.child(row_el);

    Ok(root)
}
