//! Presentron Multi-Axis `SlideGraph`, `Deck`, `Slide`, `Layer` & Portable Test Contract
//! (`PTC`, OpenSpec Appendix G, reconciled with disjoint `PRES-*` codes per `CONTRA-03`).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` + `f64`, `#![forbid(unsafe_code)]`, zero third-party dependencies.
//! - Disjoint diagnostic namespace `PRES-1001..1106` (never colliding with `HCI-P-1001..1003`),
//!   with explicit legacy PTC manifest alias lookup (`P-1001..1106`).
//! - Delegates `Deck::effective_motion_profile` directly to `vux_math::resolve_motion_profile`
//!   (`K-P-4` 8-row lattice).
//! - Exact `REACH-1` (non-collinear multi-axis neighbor reachability) & `REACH-2` (BFS full
//!   graph connectivity from `cursor_start`), verified on `dense-3x3x2`, `rc7-orphan`, and
//!   `single-node`.

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vux_math::{MotionProfile, require_finite, resolve_motion_profile};

/// Disjoint Presentron PTC diagnostic codes (`VUX-SPEC-06` §4.1, `CONTRA-03`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PresentronDiagCode {
    /// `PRES-1001` (legacy `P-1001`): Deck has zero slides or duplicate slide id.
    DeckEmptyOrDuplicateSlide = 0,
    /// `PRES-1002` (legacy `P-1002`): Slide has zero layers.
    SlideEmptyLayers = 1,
    /// `PRES-1003` (legacy `P-1003`): Slide contains duplicate layer Z depth.
    SlideDuplicateLayerZ = 2,
    /// `PRES-1101` (legacy `P-1101`): SlideGraph has zero slides.
    GraphEmptySlides = 3,
    /// `PRES-1103` (legacy `P-1103`): SlideGraph coordinate collision across slides.
    GraphCoordCollision = 4,
    /// `PRES-1104` (legacy `P-1104`): Unknown constructor/config key rejected.
    UnknownKey = 5,
    /// `PRES-1105` (legacy `P-1105`): `REACH-1` failure (collinear collapse / missing declared axis neighbors).
    Reach1Failure = 6,
    /// `PRES-1106` (legacy `P-1106`): `REACH-2` failure (unreachable disconnected slide from `cursor_start`).
    Reach2Failure = 7,
}

impl PresentronDiagCode {
    /// Canonical disjoint `VUX-SPEC-06` diagnostic code (`PRES-*`).
    #[inline]
    pub const fn code(self) -> &'static str {
        match self {
            Self::DeckEmptyOrDuplicateSlide => "PRES-1001",
            Self::SlideEmptyLayers => "PRES-1002",
            Self::SlideDuplicateLayerZ => "PRES-1003",
            Self::GraphEmptySlides => "PRES-1101",
            Self::GraphCoordCollision => "PRES-1103",
            Self::UnknownKey => "PRES-1104",
            Self::Reach1Failure => "PRES-1105",
            Self::Reach2Failure => "PRES-1106",
        }
    }

    /// Legacy Appendix G PTC manifest code (`P-*`) retained for cross-reference mapping.
    #[inline]
    pub const fn legacy_ptc_code(self) -> &'static str {
        match self {
            Self::DeckEmptyOrDuplicateSlide => "P-1001",
            Self::SlideEmptyLayers => "P-1002",
            Self::SlideDuplicateLayerZ => "P-1003",
            Self::GraphEmptySlides => "P-1101",
            Self::GraphCoordCollision => "P-1103",
            Self::UnknownKey => "P-1104",
            Self::Reach1Failure => "P-1105",
            Self::Reach2Failure => "P-1106",
        }
    }
}

/// Structured Presentron diagnostic error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresentronError {
    pub code: PresentronDiagCode,
    pub message: String,
}

impl PresentronError {
    #[inline]
    pub fn new(code: PresentronDiagCode, message: &str) -> Self {
        Self {
            code,
            message: String::from(message),
        }
    }
}

/// Presentron depth layer (`vux:presentron/Layer`).
#[derive(Debug, Clone, PartialEq)]
pub struct PresentronLayer {
    pub id: Option<String>,
    pub z: f64,
    pub card_count: usize,
}

impl PresentronLayer {
    pub fn new(id: Option<&str>, z: f64, card_count: usize) -> Result<Self, PresentronError> {
        if require_finite(z).is_err() {
            return Err(PresentronError::new(
                PresentronDiagCode::UnknownKey,
                "Layer z must be finite",
            ));
        }
        Ok(Self {
            id: id.map(String::from),
            z,
            card_count,
        })
    }
}

/// Presentron slide (`vux:presentron/Slide`) with 3D integer lattice coordinate (`coord`).
#[derive(Debug, Clone, PartialEq)]
pub struct PresentronSlide {
    pub id: String,
    pub title: String,
    pub layers: Vec<PresentronLayer>,
    pub focus_z: f64,
    pub motion_override: Option<MotionProfile>,
    pub anchor: (f64, f64),
    pub coord: [i32; 3],
}

impl PresentronSlide {
    /// Validates non-empty layers (`PRES-1002`) and unique layer Z planes (`PRES-1003`).
    pub fn validate(&self) -> Result<(), PresentronError> {
        if self.layers.is_empty() {
            return Err(PresentronError::new(
                PresentronDiagCode::SlideEmptyLayers,
                "Slide must contain >= 1 layer (PRES-1002)",
            ));
        }
        if require_finite(self.focus_z).is_err()
            || require_finite(self.anchor.0).is_err()
            || require_finite(self.anchor.1).is_err()
        {
            return Err(PresentronError::new(
                PresentronDiagCode::UnknownKey,
                "Non-finite slide focus_z or anchor",
            ));
        }
        let mut seen_z: BTreeSet<u64> = BTreeSet::new();
        for layer in &self.layers {
            if require_finite(layer.z).is_err() {
                return Err(PresentronError::new(
                    PresentronDiagCode::UnknownKey,
                    "Non-finite layer z in Slide",
                ));
            }
            let norm_z = if layer.z == 0.0 { 0.0 } else { layer.z };
            if !seen_z.insert(norm_z.to_bits()) {
                return Err(PresentronError::new(
                    PresentronDiagCode::SlideDuplicateLayerZ,
                    "Slide contains duplicate layer Z depth (PRES-1003)",
                ));
            }
        }
        Ok(())
    }
}

/// Presentron linear deck (`vux:presentron/Deck`) supporting `K-P-4` motion resolution.
#[derive(Debug, Clone, PartialEq)]
pub struct PresentronDeck {
    pub slides: Vec<PresentronSlide>,
    pub motion_profile: MotionProfile,
    pub beta_base: f64,
    pub depth_extent: f64,
    pub z_convergence: f64,
}

impl PresentronDeck {
    /// Validates non-empty unique slide IDs (`PRES-1001`), finite positive optical parameters,
    /// and every contained slide.
    pub fn validate(&self) -> Result<(), PresentronError> {
        if self.slides.is_empty() {
            return Err(PresentronError::new(
                PresentronDiagCode::DeckEmptyOrDuplicateSlide,
                "Deck must contain >= 1 slide (PRES-1001)",
            ));
        }
        if require_finite(self.beta_base).is_err()
            || self.beta_base <= 0.0
            || require_finite(self.depth_extent).is_err()
            || self.depth_extent <= 0.0
            || require_finite(self.z_convergence).is_err()
            || self.z_convergence <= 0.0
        {
            return Err(PresentronError::new(
                PresentronDiagCode::UnknownKey,
                "Deck beta_base, depth_extent, and z_convergence must be finite and > 0",
            ));
        }
        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for s in &self.slides {
            if !ids.insert(s.id.as_str()) {
                return Err(PresentronError::new(
                    PresentronDiagCode::DeckEmptyOrDuplicateSlide,
                    "Deck contains duplicate slide id (PRES-1001)",
                ));
            }
            s.validate()?;
        }
        Ok(())
    }

    /// Resolves effective motion profile via canonical `K-P-4` lattice (`VUX-SPEC-06` §3.1).
    #[inline]
    pub const fn effective_motion_profile(
        &self,
        ua_prefers_reduced: bool,
        slide_override: Option<MotionProfile>,
    ) -> MotionProfile {
        resolve_motion_profile(ua_prefers_reduced, self.motion_profile, slide_override)
    }
}

/// Multi-axis Presentron `SlideGraph` (`vux:presentron/SlideGraph`, Appendix G).
#[derive(Debug, Clone, PartialEq)]
pub struct PresentronSlideGraph {
    pub slides: Vec<PresentronSlide>,
    /// Declared lattice dimensionality (`1`, `2`, or `3`).
    pub dimensions: u8,
    pub cursor_start: [i32; 3],
    pub motion_profile: MotionProfile,
    /// Edge-case flag matching Appendix G `single-node` fixture (`tolerateReach1EmptyNeighbours`).
    pub tolerate_reach1_empty_neighbours: bool,
}

/// Verified reachability summary returned by [`PresentronSlideGraph::verify_reachability`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReachabilityReport {
    pub total_slides: usize,
    pub reachable_from_start: usize,
    pub active_axes_mask: u8,
    pub reach1_pass: bool,
    pub reach2_pass: bool,
}

impl PresentronSlideGraph {
    /// Rejects unknown config keys cleanly with `PRES-1104` (per PTC `__typos__` contract).
    pub fn validate_known_keys(keys: &[&str]) -> Result<(), PresentronError> {
        const ALLOWED: &[&str] = &[
            "slides",
            "dimensions",
            "axisPolicy",
            "motionProfile",
            "betaBase",
            "depthExtent",
            "zConvergence",
        ];
        for &k in keys {
            if !ALLOWED.contains(&k) {
                return Err(PresentronError::new(
                    PresentronDiagCode::UnknownKey,
                    "Unknown SlideGraph key rejected (PRES-1104)",
                ));
            }
        }
        Ok(())
    }

    /// Validates non-empty slides (`PRES-1101`), unique coordinates (`PRES-1103`),
    /// `REACH-1` non-collinear multi-axis neighbor coverage (`PRES-1105`), and
    /// `REACH-2` BFS full-graph reachability from `cursor_start` (`PRES-1106`).
    pub fn verify_reachability(&self) -> Result<ReachabilityReport, PresentronError> {
        if self.slides.is_empty() {
            return Err(PresentronError::new(
                PresentronDiagCode::GraphEmptySlides,
                "SlideGraph must contain >= 1 slide (PRES-1101)",
            ));
        }

        let mut coord_map: BTreeMap<[i32; 3], usize> = BTreeMap::new();
        let mut seen_ids: BTreeSet<&str> = BTreeSet::new();
        for (idx, s) in self.slides.iter().enumerate() {
            s.validate()?;
            if !seen_ids.insert(s.id.as_str()) {
                return Err(PresentronError::new(
                    PresentronDiagCode::DeckEmptyOrDuplicateSlide,
                    "SlideGraph contains duplicate slide id (PRES-1001)",
                ));
            }
            if coord_map.insert(s.coord, idx).is_some() {
                return Err(PresentronError::new(
                    PresentronDiagCode::GraphCoordCollision,
                    "SlideGraph coordinate collision detected (PRES-1103)",
                ));
            }
        }

        if !(1..=3).contains(&self.dimensions) {
            return Err(PresentronError::new(
                PresentronDiagCode::UnknownKey,
                "SlideGraph dimensions must be in 1..=3 (PRES-1104)",
            ));
        }
        let dims = self.dimensions as usize;

        // Single-node edge case (Appendix G `single-node` fixture).
        if self.slides.len() == 1 {
            let start_ok = coord_map.contains_key(&self.cursor_start);
            if !start_ok {
                return Err(PresentronError::new(
                    PresentronDiagCode::Reach2Failure,
                    "cursor_start does not exist in SlideGraph (PRES-1106)",
                ));
            }
            if !self.tolerate_reach1_empty_neighbours {
                return Err(PresentronError::new(
                    PresentronDiagCode::Reach1Failure,
                    "Single-node graph failed REACH-1 without edge tolerance (PRES-1105)",
                ));
            }
            return Ok(ReachabilityReport {
                total_slides: 1,
                reachable_from_start: 1,
                active_axes_mask: 0,
                reach1_pass: true,
                reach2_pass: true,
            });
        }

        // Compute active axes that have at least one unit-step (+/-1) neighbor edge,
        // strictly restricted to the declared `dims` axes `0..dims` (BUG-ADV3-06).
        let mut active_axes_mask = 0u8;
        let all_deltas: [[i32; 3]; 6] = [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, 1],
            [0, 0, -1],
        ];
        let active_deltas = &all_deltas[..(dims * 2)];
        for &c in coord_map.keys() {
            for (di, d) in active_deltas.iter().enumerate() {
                let (Some(nx), Some(ny), Some(nz)) = (
                    c[0].checked_add(d[0]),
                    c[1].checked_add(d[1]),
                    c[2].checked_add(d[2]),
                ) else {
                    continue;
                };
                let nb = [nx, ny, nz];
                if coord_map.contains_key(&nb) {
                    let axis = (di / 2) as u8;
                    active_axes_mask |= 1u8 << axis;
                }
            }
        }

        // REACH-1: every declared dimension 0..dims must have >= 1 active axis edge
        // (catches the historical RC7 collinear collapse where 18 collinear slides claim 3D!).
        let required_mask: u8 = (1u8 << dims) - 1;
        if (active_axes_mask & required_mask) != required_mask {
            return Err(PresentronError::new(
                PresentronDiagCode::Reach1Failure,
                "REACH-1 failed: graph collapsed below declared dimensions (PRES-1105)",
            ));
        }

        // REACH-2: BFS from cursor_start along declared-axis unit edges must reach 100% of slides.
        if !coord_map.contains_key(&self.cursor_start) {
            return Err(PresentronError::new(
                PresentronDiagCode::Reach2Failure,
                "REACH-2 failed: cursor_start missing from graph (PRES-1106)",
            ));
        }
        let mut visited: BTreeSet<[i32; 3]> = BTreeSet::new();
        let mut queue: VecDeque<[i32; 3]> = VecDeque::new();
        visited.insert(self.cursor_start);
        queue.push_back(self.cursor_start);

        while let Some(c) = queue.pop_front() {
            for d in active_deltas {
                let (Some(nx), Some(ny), Some(nz)) = (
                    c[0].checked_add(d[0]),
                    c[1].checked_add(d[1]),
                    c[2].checked_add(d[2]),
                ) else {
                    continue;
                };
                let nb = [nx, ny, nz];
                if coord_map.contains_key(&nb) && visited.insert(nb) {
                    queue.push_back(nb);
                }
            }
        }

        if visited.len() != self.slides.len() {
            return Err(PresentronError::new(
                PresentronDiagCode::Reach2Failure,
                "REACH-2 failed: disconnected slide unreachable from cursor_start (PRES-1106)",
            ));
        }

        Ok(ReachabilityReport {
            total_slides: self.slides.len(),
            reachable_from_start: visited.len(),
            active_axes_mask,
            reach1_pass: true,
            reach2_pass: true,
        })
    }
}

fn make_ptc_slide(idx: usize, coord: [i32; 3]) -> PresentronSlide {
    let mut id = String::from("s");
    push_usize(&mut id, idx);
    PresentronSlide {
        id: id.clone(),
        title: id,
        layers: vec![PresentronLayer {
            id: Some(String::from("L1")),
            z: 0.0,
            card_count: 1,
        }],
        focus_z: 0.0,
        motion_override: None,
        anchor: (0.5, 0.5),
        coord,
    }
}

fn push_usize(out: &mut String, mut n: usize) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut len = 0;
    while n > 0 {
        buf[len] = b'0' + (n % 10) as u8;
        len += 1;
        n /= 10;
    }
    while len > 0 {
        len -= 1;
        out.push(buf[len] as char);
    }
}

/// Canonical Appendix G fixture `dense-3x3x2`: 18-slide 3x3x2 lattice (`REACH-1` & `REACH-2` PASS).
pub fn fixture_dense_3x3x2() -> PresentronSlideGraph {
    let mut slides = Vec::with_capacity(18);
    let mut idx = 0;
    for z in 0..2 {
        for y in 0..3 {
            for x in 0..3 {
                slides.push(make_ptc_slide(idx, [x, y, z]));
                idx += 1;
            }
        }
    }
    PresentronSlideGraph {
        slides,
        dimensions: 3,
        cursor_start: [0, 0, 0],
        motion_profile: MotionProfile::Full,
        tolerate_reach1_empty_neighbours: false,
    }
}

/// Canonical Appendix G negative fixture `rc7-orphan`: 18 collinear slides falsely declared 3D
/// (MUST fail `REACH-1` with `PRES-1105`).
pub fn fixture_rc7_orphan() -> PresentronSlideGraph {
    let mut slides = Vec::with_capacity(18);
    for x in 0..18 {
        slides.push(make_ptc_slide(x as usize, [x, 0, 0]));
    }
    PresentronSlideGraph {
        slides,
        dimensions: 3,
        cursor_start: [0, 0, 0],
        motion_profile: MotionProfile::Full,
        tolerate_reach1_empty_neighbours: false,
    }
}

/// Canonical Appendix G edge fixture `single-node`: trivial 1-slide graph tolerated via flag.
pub fn fixture_single_node() -> PresentronSlideGraph {
    PresentronSlideGraph {
        slides: vec![make_ptc_slide(0, [0, 0, 0])],
        dimensions: 3,
        cursor_start: [0, 0, 0],
        motion_profile: MotionProfile::Full,
        tolerate_reach1_empty_neighbours: true,
    }
}
