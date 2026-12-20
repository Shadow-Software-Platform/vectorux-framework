//! Domain 2 Real-Time 3D Application Telemetry (`VUX-SPEC-11` §4.2, Rubric D4).
//!
//! Consumes `vux_semantic::dataviz::{StreamingRingBuffer, IntervalHierarchySpan}` driven by
//! `VirtualClock` / `Subscription::Every`:
//! - 3D service/node-health topology (superquadrics + cubic Bézier edges colored on OKLCH ramps)
//! - 3D flame/waterfall bars (`IntervalHierarchySpan` + `Bar3D`)
//! - Live HUD sparkline/gauge series & threshold alert counters (`Optimal`/`Suboptimal`/`Critical`)

use vux_bsp::RenderBsp3D;
use vux_math::det_f64::{cos_f64, sin_f64};
use vux_math::{
    Aabb3D, Camera3D, CubicBezier3, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom,
    RenderPrimitive, Transform3D, Vec3, oklch_data_cylinder,
};
use vux_runtime::Signal;
use vux_semantic::dataviz::{
    Analytical3DScene, DataSeriesSpec, IntervalHierarchySpan, StreamingRingBuffer,
};
use vux_semantic::error::{SemDiagCode, SemError, norm_zero_f64, require_finite_f64};

/// Perceptual threshold severity mapped onto OKLCH ramps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlertSeverity {
    #[default]
    Optimal,
    Suboptimal,
    Critical,
}

impl AlertSeverity {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Optimal => "Optimal",
            Self::Suboptimal => "Suboptimal",
            Self::Critical => "Critical",
        }
    }

    pub fn oklch_color(self) -> OklchColor {
        match self {
            Self::Optimal => oklch_data_cylinder(0.6, 1.4, -1.2)
                .unwrap_or(OklchColor::new(0.74, 0.08, 2.5, 1.0)),
            Self::Suboptimal => oklch_data_cylinder(0.8, 1.5, 0.4)
                .unwrap_or(OklchColor::new(0.76, 0.08, 1.4, 1.0)),
            Self::Critical => oklch_data_cylinder(0.2, 1.6, 1.5)
                .unwrap_or(OklchColor::new(0.66, 0.08, 0.45, 1.0)),
        }
    }
}

/// Single bounded telemetry sample stored in [`StreamingRingBuffer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TelemetrySample {
    pub tick: u64,
    pub timestamp_ms: u64,
    pub cpu_pct: f64,
    pub p99_latency_ms: f64,
    pub throughput_rps: f64,
    pub err_rate_pct: f64,
}

/// 3D service node inside the live health topology.
#[derive(Debug, Clone, PartialEq)]
pub struct TelemetryServiceNode {
    pub id: String,
    pub label: String,
    pub pos: Vec3,
    pub load_norm: f64,
    pub latency_ms: f64,
    pub severity: AlertSeverity,
}

/// Live streaming telemetry engine backed by [`StreamingRingBuffer`], [`IntervalHierarchySpan`],
/// and a reactive `vux_runtime::Signal<u64>` ingestion version counter.
#[derive(Debug, Clone)]
pub struct TelemetryStreamModel {
    pub samples: StreamingRingBuffer<TelemetrySample>,
    pub spans: Vec<IntervalHierarchySpan>,
    pub nodes: Vec<TelemetryServiceNode>,
    pub edges: Vec<(usize, usize)>,
    pub latency_alert_threshold_ms: f64,
    pub tick_counter: u64,
    pub stream_signal: Signal<u64>,
}

impl TelemetryStreamModel {
    pub fn new(ring_capacity: usize, latency_alert_threshold_ms: f64) -> Result<Self, SemError> {
        let thresh = require_finite_f64(latency_alert_threshold_ms, "latency_alert_threshold_ms")?
            .max(10.0);
        let samples = StreamingRingBuffer::new(ring_capacity)?;
        let mut model = Self {
            samples,
            spans: Vec::new(),
            nodes: Self::initial_nodes(),
            edges: vec![(0, 1), (0, 2), (1, 3), (2, 3), (2, 4), (3, 5), (4, 5)],
            latency_alert_threshold_ms: thresh,
            tick_counter: 0,
            stream_signal: Signal::new(0),
        };
        // Seed deterministic baseline window of 16 samples.
        for i in 0..16 {
            model.push_tick(i, i * 100)?;
        }
        Ok(model)
    }

    fn classify_severity(latency_ms: f64, thresh: f64) -> AlertSeverity {
        if latency_ms >= thresh {
            AlertSeverity::Critical
        } else if latency_ms >= thresh * 0.70 {
            AlertSeverity::Suboptimal
        } else {
            AlertSeverity::Optimal
        }
    }

    /// Ingests an external real-world [`TelemetrySample`] into the bounded ring buffer,
    /// validating finite metrics and bumping the reactive `stream_signal`.
    pub fn push_sample(&mut self, sample: TelemetrySample) -> Result<(), SemError> {
        let cpu_pct = require_finite_f64(sample.cpu_pct, "TelemetrySample::cpu_pct")?.clamp(0.0, 100.0);
        let p99_latency_ms =
            require_finite_f64(sample.p99_latency_ms, "TelemetrySample::p99_latency_ms")?.max(0.0);
        let throughput_rps =
            require_finite_f64(sample.throughput_rps, "TelemetrySample::throughput_rps")?.max(0.0);
        let err_rate_pct =
            require_finite_f64(sample.err_rate_pct, "TelemetrySample::err_rate_pct")?.clamp(0.0, 100.0);
        let clean = TelemetrySample {
            tick: sample.tick,
            timestamp_ms: sample.timestamp_ms,
            cpu_pct: norm_zero_f64(cpu_pct),
            p99_latency_ms: norm_zero_f64(p99_latency_ms),
            throughput_rps: norm_zero_f64(throughput_rps),
            err_rate_pct: norm_zero_f64(err_rate_pct),
        };
        self.tick_counter = self.tick_counter.max(clean.tick);
        self.samples.push(clean);
        self.stream_signal.update(|v| *v = v.wrapping_add(1));
        Ok(())
    }

    /// Replaces the active distributed trace flame/waterfall spans with validated real spans.
    pub fn ingest_spans(&mut self, spans: Vec<IntervalHierarchySpan>) -> Result<(), SemError> {
        for sp in &spans {
            sp.validate()?;
        }
        self.spans = spans;
        self.stream_signal.update(|v| *v = v.wrapping_add(1));
        Ok(())
    }

    /// Inserts or updates a 3D service topology node by `node.id` with finite validation.
    pub fn upsert_service_node(&mut self, mut node: TelemetryServiceNode) -> Result<(), SemError> {
        if node.id.trim().is_empty() {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidSeriesData,
                detail: String::from("TelemetryServiceNode id must not be empty"),
            });
        }
        node.pos.require_finite()?;
        node.latency_ms = norm_zero_f64(
            require_finite_f64(node.latency_ms, "TelemetryServiceNode::latency_ms")?.max(0.0),
        );
        node.load_norm = norm_zero_f64(
            require_finite_f64(node.load_norm, "TelemetryServiceNode::load_norm")?.clamp(0.0, 1.0),
        );
        node.severity = Self::classify_severity(node.latency_ms, self.latency_alert_threshold_ms);
        if let Some(existing) = self.nodes.iter_mut().find(|n| n.id == node.id) {
            *existing = node;
        } else {
            self.nodes.push(node);
        }
        self.stream_signal.update(|v| *v = v.wrapping_add(1));
        Ok(())
    }

    /// Replaces the service topology directed mesh edges after bounds validation.
    pub fn set_topology_edges(&mut self, edges: Vec<(usize, usize)>) -> Result<(), SemError> {
        for &(a, b) in &edges {
            if a >= self.nodes.len() || b >= self.nodes.len() {
                return Err(SemError::UnknownId {
                    code: SemDiagCode::UnknownNode,
                    detail: format!(
                        "Telemetry topology edge ({a}, {b}) out of bounds for {} nodes",
                        self.nodes.len()
                    ),
                });
            }
        }
        self.edges = edges;
        self.stream_signal.update(|v| *v = v.wrapping_add(1));
        Ok(())
    }

    fn initial_nodes() -> Vec<TelemetryServiceNode> {
        let coords = [
            ("edge_gw", "Edge Gateway", Vec3::new(-2.4, 0.7, 0.0)),
            ("auth_svc", "Auth Mesh", Vec3::new(-0.9, 1.1, -1.2)),
            ("ingest_api", "Ingest API", Vec3::new(-0.8, -0.4, 1.3)),
            ("vuxb_core", "VUXB Engine", Vec3::new(0.8, 0.5, -0.5)),
            ("stream_bus", "Stream Bus", Vec3::new(1.0, -0.9, 1.1)),
            ("storage_wal", "WAL Store", Vec3::new(2.5, 0.2, 0.0)),
        ];
        coords
            .into_iter()
            .map(|(id, label, pos)| TelemetryServiceNode {
                id: String::from(id),
                label: String::from(label),
                pos,
                load_norm: 0.3,
                latency_ms: 18.0,
                severity: AlertSeverity::Optimal,
            })
            .collect()
    }

    /// Appends a deterministic live sample tick and updates service topology & flame spans.
    pub fn push_tick(&mut self, tick: u64, now_ms: u64) -> Result<(), SemError> {
        self.tick_counter = tick.saturating_add(1);
        let t = (self.tick_counter as f64) * 0.35;
        let s = sin_f64(t);
        let c = cos_f64(t * 0.65);

        let cpu_pct = norm_zero_f64((42.0 + 24.0 * s + 12.0 * c).clamp(5.0, 99.0));
        let p99_latency_ms =
            norm_zero_f64((34.0 + 28.0 * (s * s) + 18.0 * (c + 1.0) * 0.5).clamp(4.0, 220.0));
        let throughput_rps = norm_zero_f64((1450.0 + 380.0 * c - 140.0 * s).clamp(200.0, 4000.0));
        let err_rate_pct =
            norm_zero_f64((0.35 + 1.4 * ((s - 0.5).max(0.0))).clamp(0.01, 15.0));

        self.push_sample(TelemetrySample {
            tick: self.tick_counter,
            timestamp_ms: now_ms,
            cpu_pct,
            p99_latency_ms,
            throughput_rps,
            err_rate_pct,
        })?;

        // Update each service node load & OKLCH threshold severity.
        let thresh = self.latency_alert_threshold_ms;
        for (i, node) in self.nodes.iter_mut().enumerate() {
            let phase = t + (i as f64) * 0.95;
            let wave = 0.5 + 0.5 * sin_f64(phase);
            let local_lat = p99_latency_ms * (0.45 + 0.75 * wave);
            node.latency_ms = norm_zero_f64(local_lat);
            node.load_norm = norm_zero_f64((local_lat / (thresh * 1.35)).clamp(0.05, 1.0));
            node.severity = Self::classify_severity(local_lat, thresh);
        }

        // Rebuild hierarchical distributed trace flame/waterfall spans via real ingestion path.
        let spans = vec![
            IntervalHierarchySpan {
                id: String::from("span_root"),
                label: String::from("request.dispatch"),
                depth: 0,
                start: 0.0,
                duration: p99_latency_ms,
                value: throughput_rps,
                status_norm: self.nodes[0].load_norm,
            },
            IntervalHierarchySpan {
                id: String::from("span_auth"),
                label: String::from("auth.verify"),
                depth: 1,
                start: 2.0,
                duration: (p99_latency_ms * 0.24).max(1.5),
                value: self.nodes[1].latency_ms,
                status_norm: self.nodes[1].load_norm,
            },
            IntervalHierarchySpan {
                id: String::from("span_ingest"),
                label: String::from("ingest.parse"),
                depth: 1,
                start: (p99_latency_ms * 0.26).max(3.5),
                duration: (p99_latency_ms * 0.62).max(2.0),
                value: self.nodes[2].latency_ms,
                status_norm: self.nodes[2].load_norm,
            },
            IntervalHierarchySpan {
                id: String::from("span_bsp"),
                label: String::from("vuxb.query_range"),
                depth: 2,
                start: (p99_latency_ms * 0.30).max(4.0),
                duration: (p99_latency_ms * 0.36).max(1.5),
                value: self.nodes[3].latency_ms,
                status_norm: self.nodes[3].load_norm,
            },
            IntervalHierarchySpan {
                id: String::from("span_wal"),
                label: String::from("wal.commit"),
                depth: 2,
                start: (p99_latency_ms * 0.67).max(6.0),
                duration: (p99_latency_ms * 0.22).max(1.0),
                value: self.nodes[5].latency_ms,
                status_norm: self.nodes[5].load_norm,
            },
        ];
        self.ingest_spans(spans)?;

        Ok(())
    }

    pub fn set_alert_threshold(&mut self, threshold_ms: f64) -> Result<(), SemError> {
        let t = require_finite_f64(threshold_ms, "latency_alert_threshold_ms")?.max(10.0);
        self.latency_alert_threshold_ms = t;
        for node in &mut self.nodes {
            node.load_norm = norm_zero_f64((node.latency_ms / (t * 1.35)).clamp(0.05, 1.0));
            node.severity = if node.latency_ms >= t {
                AlertSeverity::Critical
            } else if node.latency_ms >= t * 0.70 {
                AlertSeverity::Suboptimal
            } else {
                AlertSeverity::Optimal
            };
        }
        Ok(())
    }

    pub fn alert_counts(&self) -> (usize, usize, usize) {
        let mut opt = 0usize;
        let mut sub = 0usize;
        let mut crit = 0usize;
        for n in &self.nodes {
            match n.severity {
                AlertSeverity::Optimal => opt += 1,
                AlertSeverity::Suboptimal => sub += 1,
                AlertSeverity::Critical => crit += 1,
            }
        }
        (opt, sub, crit)
    }

    pub fn latest_sample(&self) -> Option<TelemetrySample> {
        self.samples.iter().last().copied()
    }

    pub fn latency_sparkline(&self) -> Vec<f64> {
        self.samples.iter().map(|s| s.p99_latency_ms).collect()
    }

    pub fn cpu_sparkline(&self) -> Vec<f64> {
        self.samples.iter().map(|s| s.cpu_pct).collect()
    }

    pub fn throughput_sparkline(&self) -> Vec<f64> {
        self.samples.iter().map(|s| s.throughput_rps).collect()
    }

    /// Builds a BSP-sorted 3D telemetry `Analytical3DScene` combining:
    /// - 3D superquadric service nodes + cubic Bézier mesh links colored on OKLCH ramps
    /// - 3D flame/waterfall bars projected behind the topology
    pub fn build_scene(&self, camera: Camera3D) -> Result<Analytical3DScene, SemError> {
        let mut primitives = Vec::with_capacity(self.nodes.len() + self.edges.len());
        let mut next_id = 1u32;

        // 1. Service nodes as convex Superquadric primitives.
        let mut topo_nodes = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            let col = node.severity.oklch_color();
            let radius = 0.24 + 0.16 * node.load_norm;
            let semi = Vec3::new(radius, radius * 0.9, radius);
            primitives.push(RenderPrimitive {
                id: next_id,
                dom_node_id: next_id,
                geom: PrimitiveGeom::Superquadric {
                    center: node.pos,
                    semi_axes: semi,
                    eps1: 0.65,
                    eps2: 0.65,
                    leaf_id: next_id,
                },
                transform: Transform3D::IDENTITY,
                aabb: Aabb3D {
                    min: node.pos - semi,
                    max: node.pos + semi,
                },
                material: MaterialStyle {
                    fill: PaintStyle::Solid(col),
                    stroke: PaintStyle::Solid(col),
                    stroke_width: 1.6,
                    bevel_radius: 0.0,
                    sdf_feather: 0.0,
                    clip_id: None,
                    mask_id: None,
                    opaque: true,
                    zero_thickness_cull: false,
                },
                portal_id: 0,
            });
            topo_nodes.push((node.label.clone(), node.pos, radius, col));
            next_id += 1;
        }

        // 2. Service mesh links as CubicBezier3 primitives colored by worst endpoint severity.
        let mut topo_edges = Vec::with_capacity(self.edges.len());
        for &(a, b) in &self.edges {
            if a >= self.nodes.len() || b >= self.nodes.len() {
                continue;
            }
            let pa = self.nodes[a].pos;
            let pb = self.nodes[b].pos;
            let sev = match (self.nodes[a].severity, self.nodes[b].severity) {
                (AlertSeverity::Critical, _) | (_, AlertSeverity::Critical) => AlertSeverity::Critical,
                (AlertSeverity::Suboptimal, _) | (_, AlertSeverity::Suboptimal) => {
                    AlertSeverity::Suboptimal
                }
                _ => AlertSeverity::Optimal,
            };
            let col = sev.oklch_color();
            let mid = (pa + pb) * 0.5 + Vec3::new(0.0, 0.55, 0.0);
            let c1 = pa.lerp(mid, 0.65);
            let c2 = pb.lerp(mid, 0.65);
            primitives.push(RenderPrimitive {
                id: next_id,
                dom_node_id: next_id,
                geom: PrimitiveGeom::CubicBezier(CubicBezier3::new(pa, c1, c2, pb)),
                transform: Transform3D::IDENTITY,
                aabb: Aabb3D {
                    min: pa.min(c1).min(c2).min(pb),
                    max: pa.max(c1).max(c2).max(pb),
                },
                material: MaterialStyle {
                    fill: PaintStyle::Solid(col),
                    stroke: PaintStyle::Solid(col),
                    stroke_width: 1.8,
                    bevel_radius: 0.0,
                    sdf_feather: 0.0,
                    clip_id: None,
                    mask_id: None,
                    opaque: true,
                    zero_thickness_cull: false,
                },
                portal_id: 0,
            });
            topo_edges.push((a, b, col));
            next_id += 1;
        }

        let bsp = RenderBsp3D::build_static(&primitives, 2.0)?;

        // 3. 3D flame/waterfall bars positioned along an elevated rear trace plane (z = -2.0).
        let max_end = self
            .spans
            .iter()
            .map(|s| s.start + s.duration)
            .fold(1.0e-3f64, f64::max);
        let mut flame_bars = Vec::with_capacity(self.spans.len());
        for sp in &self.spans {
            let x_start = -2.2 + (sp.start / max_end) * 4.4;
            let bar_w = ((sp.duration / max_end) * 4.4).max(0.22);
            let x_center = x_start + bar_w * 0.5;
            let y_base = -1.65 + (sp.depth as f64) * 0.42;
            let sev = if sp.status_norm >= 0.74 {
                AlertSeverity::Critical
            } else if sp.status_norm >= 0.52 {
                AlertSeverity::Suboptimal
            } else {
                AlertSeverity::Optimal
            };
            flame_bars.push((
                Vec3::new(x_center, y_base, -2.0),
                [bar_w, 0.28, 0.35],
                sev.oklch_color(),
            ));
        }

        let scene = Analytical3DScene {
            camera,
            primitives,
            series: vec![
                DataSeriesSpec::TopologyNodeGraph {
                    id: String::from("service_topology"),
                    nodes: topo_nodes,
                    edges: topo_edges,
                },
                DataSeriesSpec::Bar3D {
                    id: String::from("telemetry_flame_bars_3d"),
                    bars: flame_bars,
                },
            ],
            bsp: Some(bsp),
            splats: Vec::new(),
            cluster_landmarks: Vec::new(),
            background: OklchColor::new(0.14, 0.02, 4.4, 1.0),
        };
        scene.validate()?;
        Ok(scene)
    }
}
