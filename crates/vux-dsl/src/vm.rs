//! Headless Equation-Based User Experience Testing Virtual Machine (`VectorUxTestVm`)
//! (`VUX-SPEC-08` FR-DSL-10).
//!
//! Runs complete UI test cases and multi-step customer journeys in CI/CD pipelines with
//! **ZERO browser, ZERO GPU, and ZERO framebuffer rasterization**:
//! - Interacts with compiled VectorUX screens via exact analytical SDF hit-testing,
//!   3D occlusion checks, 5-tier scoped right-click context menus, global navigation FSM
//!   traversals, closed-form Spring ODE settling, and non-blocking correlation-ID requests.
//! - Evaluates 26 exact analytical equation assertions (spatial bounds, non-overlap,
//!   `INV-CONTAIN`, alignment, Auto Layout spacing, exact SDF distance, 3D occlusion,
//!   WCAG 2.1 contrast, `5x7` Nyquist legibility, ARMv6-M `D_Q` bounds, Lyapunov spring
//!   settling, breadcrumbs, scoped values, context menu state, event traces, and arbitrary
//!   algebraic equations).
//! - Emits deterministic JUnit XML and FIPS 180-4 SHA-256 canonical JSON proof receipts!

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vux_font::{NyquistStatus, check_nyquist_legibility_px};
use vux_math::{Sha256Hasher, Vec3, abs_f64};
use vux_render::RuntimeTarget;

use crate::ast::{DslValue, JourneyDecl, TestStep, evaluate_dsl_expr, norm_zero};
use crate::compiler::{CompiledDslBundle, compile_dsl};
use crate::diagnostics::push_json_escaped;
use crate::events::{CorrelationStatus, EventKind};
use crate::navigation::NavigationOutcome;
use crate::query::match_selector;
use crate::runtime::RuntimeWorld;

/// Outcome of one action or analytical equation assertion inside a test case/journey.
#[derive(Debug, Clone)]
pub struct VmStepReport {
    pub index: usize,
    pub verb: String,
    pub equation: String,
    pub passed: bool,
    pub detail: String,
    pub viewport_id: String,
}

/// Complete report for a single executed `test` or `journey`.
#[derive(Debug, Clone)]
pub struct VmCaseReport {
    pub name: String,
    pub is_journey: bool,
    pub passed: bool,
    pub steps: Vec<VmStepReport>,
    pub final_viewport: String,
    pub final_breadcrumbs: Vec<String>,
    pub total_events_dispatched: u64,
    pub internal_blocking_stalls: u64,
    pub final_state_sha256: [u8; 32],
}

/// Aggregated CI/CD suite report across all executed tests & journeys.
#[derive(Debug, Clone)]
pub struct VmSuiteReport {
    pub total_cases: usize,
    pub passed_cases: usize,
    pub failed_cases: usize,
    pub total_steps: usize,
    pub passed_steps: usize,
    pub failed_steps: usize,
    pub cases: Vec<VmCaseReport>,
    pub suite_sha256: [u8; 32],
}

impl VmSuiteReport {
    #[inline]
    pub fn all_passed(&self) -> bool {
        self.total_cases > 0 && self.failed_cases == 0
    }

    /// Serializes deterministic JUnit XML for GitHub Actions / GitLab CI / Jenkins ingestion.
    pub fn to_junit_xml(&self) -> String {
        let mut xml = String::new();
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        xml.push_str(&format!(
            "<testsuites name=\"VectorUX-Headless-Equation-VM\" tests=\"{}\" failures=\"{}\" errors=\"0\">\n",
            self.total_cases, self.failed_cases
        ));
        xml.push_str(&format!(
            "  <testsuite name=\"VectorUX-Headless-Equation-VM\" tests=\"{}\" failures=\"{}\" errors=\"0\" skipped=\"0\">\n",
            self.total_cases, self.failed_cases
        ));
        for c in &self.cases {
            let class = if c.is_journey {
                "vux.vm.journey"
            } else {
                "vux.vm.test"
            };
            xml.push_str("  <testcase classname=\"");
            push_xml_escaped(&mut xml, class);
            xml.push_str("\" name=\"");
            push_xml_escaped(&mut xml, &c.name);
            xml.push_str(&format!("\" assertions=\"{}\"", c.steps.len()));
            if c.passed {
                xml.push_str("/>\n");
            } else {
                xml.push_str(">\n");
                for st in c.steps.iter().filter(|s| !s.passed) {
                    xml.push_str("    <failure message=\"");
                    push_xml_escaped(&mut xml, &st.detail);
                    xml.push_str("\">");
                    push_xml_escaped(
                        &mut xml,
                        &format!(
                            "Step #{} `{}` [viewport={}]: {} -> {}",
                            st.index, st.verb, st.viewport_id, st.equation, st.detail
                        ),
                    );
                    xml.push_str("</failure>\n");
                }
                xml.push_str("  </testcase>\n");
            }
        }
        xml.push_str("  </testsuite>\n</testsuites>\n");
        xml
    }

    /// Serializes deterministic RFC 8259 JSON receipt with `suite_sha256`.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{{\"schema\":\"vux-vm-report/1.0\",\"total_cases\":{},\"passed_cases\":{},\"failed_cases\":{},\"total_steps\":{},\"passed_steps\":{},\"failed_steps\":{},\"all_passed\":{},\"suite_sha256\":\"{}\",\"cases\":[",
            self.total_cases,
            self.passed_cases,
            self.failed_cases,
            self.total_steps,
            self.passed_steps,
            self.failed_steps,
            self.all_passed(),
            bytes_hex(&self.suite_sha256),
        ));
        for (ci, c) in self.cases.iter().enumerate() {
            if ci > 0 {
                out.push(',');
            }
            out.push_str("{\"name\":\"");
            push_json_escaped(&mut out, &c.name);
            out.push_str(&format!(
                "\",\"is_journey\":{},\"passed\":{},\"final_viewport\":\"",
                c.is_journey, c.passed
            ));
            push_json_escaped(&mut out, &c.final_viewport);
            out.push_str("\",\"final_breadcrumbs\":[");
            for (bi, b) in c.final_breadcrumbs.iter().enumerate() {
                if bi > 0 {
                    out.push(',');
                }
                out.push('"');
                push_json_escaped(&mut out, b);
                out.push('"');
            }
            out.push_str(&format!(
                "],\"total_events_dispatched\":{},\"internal_blocking_stalls\":{},\"final_state_sha256\":\"{}\",\"steps\":[",
                c.total_events_dispatched,
                c.internal_blocking_stalls,
                bytes_hex(&c.final_state_sha256),
            ));
            for (si, st) in c.steps.iter().enumerate() {
                if si > 0 {
                    out.push(',');
                }
                out.push_str(&format!("{{\"index\":{},\"verb\":\"", st.index));
                push_json_escaped(&mut out, &st.verb);
                out.push_str("\",\"equation\":\"");
                push_json_escaped(&mut out, &st.equation);
                out.push_str(&format!("\",\"passed\":{},\"detail\":\"", st.passed));
                push_json_escaped(&mut out, &st.detail);
                out.push_str("\",\"viewport\":\"");
                push_json_escaped(&mut out, &st.viewport_id);
                out.push_str("\"}");
            }
            out.push_str("]}");
        }
        out.push_str("]}");
        out
    }
}

/// Interactive Headless Equation-Based Testing Virtual Machine (`FR-DSL-10`).
pub struct VectorUxTestVm {
    pub world: RuntimeWorld,
    pub steps: Vec<VmStepReport>,
    pub last_correlation_token: Option<String>,
}

impl VectorUxTestVm {
    /// Boots a headless testing VM directly from `.vuxdsl` source (zero browser/GPU!).
    pub fn from_dsl(source: &str) -> Self {
        let bundle = compile_dsl(source);
        Self::from_bundle(bundle)
    }

    pub fn from_bundle(bundle: CompiledDslBundle) -> Self {
        Self {
            world: RuntimeWorld::from_bundle(bundle),
            steps: Vec::new(),
            last_correlation_token: None,
        }
    }

    /// Executes ALL declarative `journey` and `test` blocks inside `source` in isolated fresh VMs
    /// and returns a complete deterministic `VmSuiteReport`!
    pub fn run_all_dsl_suites(source: &str) -> VmSuiteReport {
        let bundle = compile_dsl(source);
        Self::run_bundle_suites(&bundle)
    }

    pub fn run_bundle_suites(bundle: &CompiledDslBundle) -> VmSuiteReport {
        let mut cases = Vec::new();
        for journey in &bundle.journeys {
            let mut vm = Self::from_bundle(bundle.clone());
            vm.execute_journey_decl(journey);
            cases.push(vm.finish_case(&journey.name, journey.is_journey));
        }
        finalize_suite_report(cases)
    }

    fn record(&mut self, verb: &str, equation: String, passed: bool, detail: String) -> bool {
        let idx = self.steps.len();
        self.steps.push(VmStepReport {
            index: idx,
            verb: String::from(verb),
            equation,
            passed,
            detail,
            viewport_id: self.world.nav.pointer.viewport_id.clone(),
        });
        passed
    }

    pub fn finish_case(&self, name: &str, is_journey: bool) -> VmCaseReport {
        let passed = !self.steps.is_empty() && self.steps.iter().all(|s| s.passed);
        VmCaseReport {
            name: String::from(name),
            is_journey,
            passed,
            steps: self.steps.clone(),
            final_viewport: self.world.nav.pointer.viewport_id.clone(),
            final_breadcrumbs: self
                .world
                .breadcrumbs()
                .into_iter()
                .map(|b| b.label)
                .collect(),
            total_events_dispatched: self.world.events.total_dispatched,
            internal_blocking_stalls: self.world.events.internal_blocking_stalls,
            final_state_sha256: self.world.state_sha256(),
        }
    }

    // ========================================================================
    // Mathematical User & System Actions
    // ========================================================================

    /// Analytically clicks the first entity matching `selector`: verifies existence, visibility,
    /// enabled state, SDF inclusion at center, AND zero opaque 3D occlusion!
    pub fn click(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "click",
                format!("hit_test({})", selector),
                false,
                format!("No entity matches selector `{}`.", selector),
            );
        };
        let (dom_id, visible, enabled, center) = {
            let segs = self.world.contour_segs();
            let ent = &self.world.entities[&eid];
            (ent.dom_id.clone(), ent.visible, ent.enabled, ent.center_3d(segs))
        };
        if !visible {
            return self.record(
                "click",
                format!("visible(#{}) == true", dom_id),
                false,
                format!("Entity `#{}` is hidden and cannot be clicked.", dom_id),
            );
        }
        if !enabled {
            return self.record(
                "click",
                format!("enabled(#{}) == true", dom_id),
                false,
                format!("Entity `#{}` is disabled.", dom_id),
            );
        }
        if let Some(occ_id) = self.world.find_occluder(eid) {
            let occ_dom = self
                .world
                .entities
                .get(&occ_id)
                .map(|e| e.dom_id.clone())
                .unwrap_or_else(|| format!("node_{}", occ_id));
            return self.record(
                "click",
                format!("occluder(#{} @ ({:.1},{:.1})) == None", dom_id, center.x, center.y),
                false,
                format!(
                    "Entity `#{}` is analytically occluded at ({:.1}, {:.1}) by opaque entity `#{}`.",
                    dom_id, center.x, center.y, occ_dom
                ),
            );
        }
        if let Some(e) = self.world.entities.get_mut(&eid) {
            e.active = true;
            e.focused = true;
        }
        let mut payload = BTreeMap::new();
        payload.insert(String::from("x"), DslValue::Number(norm_zero(center.x)));
        payload.insert(String::from("y"), DslValue::Number(norm_zero(center.y)));
        self.world.dispatch_event(EventKind::Click, Some(eid), payload);
        if let Some(e) = self.world.entities.get_mut(&eid) {
            e.active = false;
        }
        self.record(
            "click",
            format!("click(#{} @ ({:.1},{:.1}))", dom_id, center.x, center.y),
            true,
            format!("Clicked `#{}` cleanly (0 occluders).", dom_id),
        )
    }

    /// Analytically clicks exact screen coordinates `(x, y)` via SDF `hit_test_2d`.
    pub fn click_point(&mut self, x: f64, y: f64) -> bool {
        let hit = self.world.hit_test_2d(x, y);
        // Snapshot dom_id BEFORE dispatch_event, because a click handler may navigate & clear entities!
        let hit_dom = hit.and_then(|eid| self.world.entities.get(&eid).map(|e| e.dom_id.clone()));
        let mut payload = BTreeMap::new();
        payload.insert(String::from("x"), DslValue::Number(norm_zero(x)));
        payload.insert(String::from("y"), DslValue::Number(norm_zero(y)));
        self.world.dispatch_event(EventKind::Click, hit, payload);
        match hit_dom {
            Some(dom) => self.record(
                "click_point",
                format!("hit_test_2d({:.1}, {:.1}) -> #{}", x, y, dom),
                true,
                format!("Point ({:.1}, {:.1}) hit `#{}`.", x, y, dom),
            ),
            None => self.record(
                "click_point",
                format!("hit_test_2d({:.1}, {:.1}) -> viewport", x, y),
                true,
                format!("Point ({:.1}, {:.1}) hit viewport background.", x, y),
            ),
        }
    }

    /// Simulates a right-click on `selector`, resolving the full 5-tier scoped + navigation-enriched
    /// contextual menu (`Element -> Group* -> Viewport -> Application -> Runtime`).
    pub fn right_click(&mut self, selector: &str) -> bool {
        let target = if selector == "viewport" || selector.is_empty() {
            None
        } else {
            let ids = match_selector(&self.world, selector);
            let Some(&eid) = ids.first() else {
                return self.record(
                    "right_click",
                    format!("context_menu({})", selector),
                    false,
                    format!("No entity matches selector `{}`.", selector),
                );
            };
            Some(eid)
        };
        let items = self.world.resolve_context_menu(target);
        self.world
            .dispatch_event(EventKind::ContextMenuRequest, target, BTreeMap::new());
        self.record(
            "right_click",
            format!("resolve_context_menu({}) -> {} items", selector, items.len()),
            true,
            format!("Resolved {} scoped context-menu items.", items.len()),
        )
    }

    /// Executes an item from the currently open contextual menu.
    pub fn context_action(&mut self, label_or_id: &str) -> bool {
        let ok = self.world.execute_context_menu_item(label_or_id);
        self.record(
            "context_action",
            format!("context_menu.execute(\"{}\")", label_or_id),
            ok,
            if ok {
                format!("Executed context menu action `{}`.", label_or_id)
            } else {
                format!("Context menu action `{}` not found in active resolved menu.", label_or_id)
            },
        )
    }

    pub fn type_text(&mut self, selector: &str, text: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "type_text",
                format!("type_text({}, \"{}\")", selector, text),
                false,
                format!("No entity matches selector `{}`.", selector),
            );
        };
        let Some(ent) = self.world.entities.get(&eid) else {
            return self.record(
                "type_text",
                format!("type_text({}, \"{}\")", selector, text),
                false,
                format!("Entity `{}` not found.", eid),
            );
        };
        if !ent.visible || !ent.enabled || !matches!(ent.kind.as_str(), "input" | "textarea" | "search") {
            return self.record(
                "type_text",
                format!("type_text({}, \"{}\")", selector, text),
                false,
                format!(
                    "Cannot type into `{}` (kind={}, visible={}, enabled={}).",
                    selector, ent.kind, ent.visible, ent.enabled
                ),
            );
        }
        self.world
            .apply_entity_prop(eid, "value", &DslValue::Text(String::from(text)));
        self.world
            .apply_entity_prop(eid, "text", &DslValue::Text(String::from(text)));
        let mut payload = BTreeMap::new();
        payload.insert(String::from("value"), DslValue::Text(String::from(text)));
        payload.insert(String::from("text"), DslValue::Text(String::from(text)));
        self.world
            .dispatch_event(EventKind::TextInput, Some(eid), payload.clone());
        self.world
            .dispatch_event(EventKind::ValueChanged, Some(eid), payload);
        self.record(
            "type_text",
            format!("{}.text = \"{}\"", selector, text),
            true,
            format!("Typed `{}` into `{}`.", text, selector),
        )
    }

    pub fn navigate(&mut self, trigger: &str) -> bool {
        let outcome = self.world.navigate(trigger);
        let ok = matches!(outcome, NavigationOutcome::Transitioned { .. });
        self.record(
            "navigate",
            format!("nav.trigger(\"{}\") -> {:?}", trigger, outcome),
            ok,
            format!("Navigation outcome: {:?}.", outcome),
        )
    }

    pub fn navigate_route(&mut self, route: &str) -> bool {
        let outcome = self.world.navigate_route(route);
        let ok = matches!(outcome, NavigationOutcome::Transitioned { .. });
        self.record(
            "navigate_route",
            format!("nav.route(\"{}\") -> {:?}", route, outcome),
            ok,
            format!("Route navigation outcome: {:?}.", outcome),
        )
    }

    pub fn click_breadcrumb(&mut self, index: usize) -> bool {
        let outcome = self.world.click_breadcrumb(index);
        let ok = matches!(outcome, NavigationOutcome::Transitioned { .. });
        self.record(
            "click_breadcrumb",
            format!("nav.breadcrumb[{}] -> {:?}", index, outcome),
            ok,
            format!("Breadcrumb click outcome: {:?}.", outcome),
        )
    }

    pub fn back(&mut self) -> bool {
        let outcome = self.world.navigate_back();
        let ok = matches!(outcome, NavigationOutcome::Transitioned { .. });
        self.record(
            "back",
            format!("nav.back() -> {:?}", outcome),
            ok,
            format!("Back navigation outcome: {:?}.", outcome),
        )
    }

    pub fn forward(&mut self) -> bool {
        let outcome = self.world.navigate_forward();
        let ok = matches!(outcome, NavigationOutcome::Transitioned { .. });
        self.record(
            "forward",
            format!("nav.forward() -> {:?}", outcome),
            ok,
            format!("Forward navigation outcome: {:?}.", outcome),
        )
    }

    pub fn tick(&mut self, dt_s: f64) -> bool {
        self.world.tick(dt_s);
        self.record(
            "tick",
            format!("world.tick({:.4}s) -> t={:.4}s", dt_s, self.world.events.sim_time_s),
            true,
            format!("Advanced simulation to tick #{}.", self.world.events.current_tick),
        )
    }

    pub fn settle(&mut self, max_s: f64) -> bool {
        if !max_s.is_finite() || max_s <= 0.0 {
            return self.record(
                "settle",
                format!("all_springs_settled(max_s={}) == false", max_s),
                false,
                String::from("`settle(max_s)` requires a finite positive duration in seconds."),
            );
        }
        let step = 0.016_f64;
        let max_steps = ((max_s / step).clamp(1.0, 2000.0)) as usize;
        for _ in 0..max_steps {
            self.world.tick(step);
            if self.world.entities.values().all(|e| e.spring_settled) {
                break;
            }
        }
        let all_settled = self.world.entities.values().all(|e| e.spring_settled);
        self.record(
            "settle",
            format!("all_springs_settled(max_s={:.2}s) == {}", max_s, all_settled),
            all_settled,
            if all_settled {
                String::from("All analytical Spring ODEs converged within Lyapunov bounds.")
            } else {
                String::from("One or more springs did not settle within max_s.")
            },
        )
    }

    // ========================================================================
    // Precise Analytical Equation Assertions (`FR-DSL-10`)
    // ========================================================================

    pub fn assert_exists(&mut self, selector: &str) -> bool {
        let count = match_selector(&self.world, selector).len();
        self.record(
            "assert_exists",
            format!("count({}) >= 1 (actual={})", selector, count),
            count >= 1,
            if count >= 1 {
                format!("Found {} matching entity(ies).", count)
            } else {
                format!("Expected >= 1 entity matching `{}`, found 0.", selector)
            },
        )
    }

    pub fn assert_count(&mut self, selector: &str, expected: usize) -> bool {
        let count = match_selector(&self.world, selector).len();
        self.record(
            "assert_count",
            format!("count({}) == {} (actual={})", selector, expected, count),
            count == expected,
            format!("Expected {}, found {}.", expected, count),
        )
    }

    pub fn assert_visible(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let ok = !ids.is_empty() && ids.iter().all(|id| self.world.entities[id].visible);
        self.record(
            "assert_visible",
            format!("visible({}) == true", selector),
            ok,
            if ok {
                String::from("All matched entities are visible.")
            } else {
                format!("Selector `{}` missing or hidden.", selector)
            },
        )
    }

    pub fn assert_hidden(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let ok = !ids.is_empty() && ids.iter().all(|id| !self.world.entities[id].visible);
        self.record(
            "assert_hidden",
            format!("visible({}) == false", selector),
            ok,
            if ok {
                String::from("All matched entities are hidden.")
            } else {
                format!("Selector `{}` missing or still visible.", selector)
            },
        )
    }

    pub fn assert_bounds(
        &mut self,
        selector: &str,
        ex: f64,
        ey: f64,
        ew: f64,
        eh: f64,
        tol: f64,
    ) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "assert_bounds",
                format!("bounds({})", selector),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let (x, y, w, h) = self.world.entities[&eid].rect_2d(self.world.contour_segs());
        let ok = abs_f64(x - ex) <= tol
            && abs_f64(y - ey) <= tol
            && abs_f64(w - ew) <= tol
            && abs_f64(h - eh) <= tol;
        self.record(
            "assert_bounds",
            format!(
                "rect({}) = ({:.2},{:.2},{:.2},{:.2}) ~= ({:.2},{:.2},{:.2},{:.2}) ±{:.2}",
                selector, x, y, w, h, ex, ey, ew, eh, tol
            ),
            ok,
            if ok {
                String::from("Exact analytical bounds match within tolerance.")
            } else {
                format!(
                    "Bounds mismatch: actual=({:.2},{:.2},{:.2},{:.2}), expected=({:.2},{:.2},{:.2},{:.2}).",
                    x, y, w, h, ex, ey, ew, eh
                )
            },
        )
    }

    pub fn assert_within_viewport(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "assert_within_viewport",
                format!("within_viewport({})", selector),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let vp = self
            .world
            .active_compiled_screen()
            .map(|s| s.graph.design_viewport)
            .unwrap_or(vux_math::Viewport {
                width: 1280,
                height: 720,
                dpi_scale: 1.0,
                bit_depth: 8,
            });
        let (x, y, w, h) = self.world.entities[&eid].rect_2d(self.world.contour_segs());
        let ok = x >= -1.0e-6
            && y >= -1.0e-6
            && (x + w) <= (vp.width as f64) + 1.0e-6
            && (y + h) <= (vp.height as f64) + 1.0e-6;
        self.record(
            "assert_within_viewport",
            format!(
                "[{:.1}..{:.1}, {:.1}..{:.1}] <= [0..{}, 0..{}]",
                x,
                x + w,
                y,
                y + h,
                vp.width,
                vp.height
            ),
            ok,
            if ok {
                String::from("Entity stays strictly inside design viewport.")
            } else {
                format!(
                    "Entity overflows viewport {}x{}: rect=({:.1},{:.1},{:.1},{:.1}).",
                    vp.width, vp.height, x, y, w, h
                )
            },
        )
    }

    /// Exact analytical non-overlap proof between two entities (`intersection_area == 0`).
    pub fn assert_no_overlap(&mut self, sel_a: &str, sel_b: &str) -> bool {
        let ids_a = match_selector(&self.world, sel_a);
        let ids_b = match_selector(&self.world, sel_b);
        let (Some(&a), Some(&b)) = (ids_a.first(), ids_b.first()) else {
            return self.record(
                "assert_no_overlap",
                format!("area({} ∩ {}) == 0", sel_a, sel_b),
                false,
                format!("Missing entity for `{}` or `{}`.", sel_a, sel_b),
            );
        };
        let segs = self.world.contour_segs();
        let ra = self.world.entities[&a].rect_2d(segs);
        let rb = self.world.entities[&b].rect_2d(segs);
        let ov_x = (ra.0 + ra.2).min(rb.0 + rb.2) - ra.0.max(rb.0);
        let ov_y = (ra.1 + ra.3).min(rb.1 + rb.3) - ra.1.max(rb.1);
        let area = if ov_x > 1.0e-6 && ov_y > 1.0e-6 {
            ov_x * ov_y
        } else {
            0.0
        };
        self.record(
            "assert_no_overlap",
            format!("area({} ∩ {}) == 0 (actual={:.3})", sel_a, sel_b, area),
            area == 0.0,
            if area == 0.0 {
                String::from("Zero analytical overlap verified.")
            } else {
                format!("Overlap violation of {:.2} sq-units ({:.2}x{:.2}).", area, ov_x, ov_y)
            },
        )
    }

    /// Verifies pairwise non-overlap across all direct visible children of `container_sel`.
    pub fn assert_siblings_no_overlap(&mut self, container_sel: &str) -> bool {
        let ids = match_selector(&self.world, container_sel);
        let Some(&cid) = ids.first() else {
            return self.record(
                "assert_siblings_no_overlap",
                format!("pairwise_disjoint(children({}))", container_sel),
                false,
                format!("No container matches `{}`.", container_sel),
            );
        };
        let children: Vec<u32> = self.world.entities[&cid]
            .children
            .iter()
            .copied()
            .filter(|id| self.world.entities.get(id).map(|e| e.visible).unwrap_or(false))
            .collect();
        let segs = self.world.contour_segs();
        let mut violation: Option<String> = None;
        'outer: for i in 0..children.len() {
            for j in (i + 1)..children.len() {
                let ra = self.world.entities[&children[i]].rect_2d(segs);
                let rb = self.world.entities[&children[j]].rect_2d(segs);
                let ov_x = (ra.0 + ra.2).min(rb.0 + rb.2) - ra.0.max(rb.0);
                let ov_y = (ra.1 + ra.3).min(rb.1 + rb.3) - ra.1.max(rb.1);
                if ov_x > 1.0e-6 && ov_y > 1.0e-6 {
                    violation = Some(format!(
                        "`#{}` overlaps `#{}` by {:.2}x{:.2}",
                        self.world.entities[&children[i]].dom_id,
                        self.world.entities[&children[j]].dom_id,
                        ov_x,
                        ov_y
                    ));
                    break 'outer;
                }
            }
        }
        let ok = violation.is_none();
        self.record(
            "assert_siblings_no_overlap",
            format!("pairwise_disjoint(children({}), n={})", container_sel, children.len()),
            ok,
            violation.unwrap_or_else(|| format!("All {} siblings strictly disjoint.", children.len())),
        )
    }

    /// Exact `INV-CONTAIN` proof: child's analytical bbox lies strictly inside parent's bbox.
    pub fn assert_contained_in(&mut self, child_sel: &str, parent_sel: &str) -> bool {
        let ca = match_selector(&self.world, child_sel);
        let pa = match_selector(&self.world, parent_sel);
        let (Some(&cid), Some(&pid)) = (ca.first(), pa.first()) else {
            return self.record(
                "assert_contained_in",
                format!("{} ⊆ {}", child_sel, parent_sel),
                false,
                format!("Missing entity for `{}` or `{}`.", child_sel, parent_sel),
            );
        };
        let segs = self.world.contour_segs();
        let c = self.world.entities[&cid].rect_2d(segs);
        let p = self.world.entities[&pid].rect_2d(segs);
        let ok = c.0 >= p.0 - 1.0e-6
            && c.1 >= p.1 - 1.0e-6
            && (c.0 + c.2) <= (p.0 + p.2) + 1.0e-6
            && (c.1 + c.3) <= (p.1 + p.3) + 1.0e-6;
        self.record(
            "assert_contained_in",
            format!(
                "INV-CONTAIN({} [{:.1},{:.1},{:.1},{:.1}] ⊆ {} [{:.1},{:.1},{:.1},{:.1}])",
                child_sel, c.0, c.1, c.2, c.3, parent_sel, p.0, p.1, p.2, p.3
            ),
            ok,
            if ok {
                String::from("INV-CONTAIN holds.")
            } else {
                String::from("Child overflows parent bounding box.")
            },
        )
    }

    /// Exact alignment equation across all entities matching `selector` (`axis = "x" | "y" | "cx" | "cy"`).
    pub fn assert_aligned(&mut self, selector: &str, axis: &str, tol: f64) -> bool {
        let ids = match_selector(&self.world, selector);
        if ids.len() < 2 {
            return self.record(
                "assert_aligned",
                format!("aligned({}, axis={}, n={})", selector, axis, ids.len()),
                false,
                String::from("Need at least 2 matched entities to verify alignment."),
            );
        }
        let segs = self.world.contour_segs();
        let valid_axis = matches!(
            axis,
            "x" | "left" | "y" | "top" | "cx" | "center_x" | "cy" | "center_y" | "right" | "bottom"
        );
        if !valid_axis {
            return self.record(
                "assert_aligned",
                format!("aligned({}, axis={})", selector, axis),
                false,
                format!(
                    "Unknown alignment axis `{}` (expected x/left/right/cx/center_x/y/top/bottom/cy/center_y).",
                    axis
                ),
            );
        }
        let vals: Vec<f64> = ids
            .iter()
            .map(|id| {
                let (x, y, w, h) = self.world.entities[id].rect_2d(segs);
                match axis {
                    "x" | "left" => x,
                    "right" => x + w,
                    "cx" | "center_x" => x + w * 0.5,
                    "cy" | "center_y" => y + h * 0.5,
                    "bottom" => y + h,
                    _ => y,
                }
            })
            .collect();
        let first = vals[0];
        let max_dev = vals
            .iter()
            .map(|&v| abs_f64(v - first))
            .fold(0.0_f64, f64::max);
        let ok = max_dev <= tol;
        self.record(
            "assert_aligned",
            format!("max_dev({}, axis={}) = {:.4} <= {:.4}", selector, axis, max_dev, tol),
            ok,
            format!("Max deviation {:.4} (tol {:.4}).", max_dev, tol),
        )
    }

    /// Exact closed-form analytical SDF inclusion check `f(x, y, z) <= 0`.
    pub fn assert_sdf_contains(&mut self, selector: &str, x: f64, y: f64, z: f64) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "assert_sdf_contains",
                format!("sdf({}, ({:.2},{:.2},{:.2})) <= 0", selector, x, y, z),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let d = self.world.entities[&eid].evaluate_sdf_world(Vec3::new(x, y, z), self.world.contour_segs());
        let ok = d <= 1.0e-6;
        self.record(
            "assert_sdf_contains",
            format!("sdf({}, ({:.2},{:.2},{:.2})) = {:.6} <= 0", selector, x, y, z, d),
            ok,
            format!("Exact analytical SDF distance = {:.6}.", d),
        )
    }

    /// Exact closed-form analytical SDF distance equation `|f(p) - expected| <= tol`.
    pub fn assert_sdf_distance(
        &mut self,
        selector: &str,
        x: f64,
        y: f64,
        z: f64,
        expected: f64,
        tol: f64,
    ) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "assert_sdf_distance",
                format!("sdf({}) == {:.4}", selector, expected),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let d = self.world.entities[&eid].evaluate_sdf_world(Vec3::new(x, y, z), self.world.contour_segs());
        let err = abs_f64(d - expected);
        let ok = err <= tol;
        self.record(
            "assert_sdf_distance",
            format!(
                "|sdf({}, ({:.2},{:.2},{:.2})) - {:.4}| = {:.6} <= {:.4}",
                selector, x, y, z, expected, err, tol
            ),
            ok,
            format!("SDF={:.6}, expected={:.4}, err={:.6}.", d, expected, err),
        )
    }

    /// Exact 3D occlusion proof: target center is unobstructed by any opaque front entity.
    pub fn assert_not_occluded(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "assert_not_occluded",
                format!("occluder({}) == None", selector),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let occ = self.world.find_occluder(eid);
        let ok = occ.is_none();
        self.record(
            "assert_not_occluded",
            format!("occluder({}) == None", selector),
            ok,
            match occ {
                None => String::from("Unoccluded from active camera."),
                Some(oid) => format!(
                    "Occluded by opaque front entity `#{}`.",
                    self.world.entities[&oid].dom_id
                ),
            },
        )
    }

    /// Verifies minimum ergonomic touch/gaze target size (`w >= min_w && h >= min_h`).
    pub fn assert_min_target_size(&mut self, selector: &str, min_w: f64, min_h: f64) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "assert_min_target_size",
                format!("size({}) >= ({:.1},{:.1})", selector, min_w, min_h),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let (_, _, w, h) = self.world.entities[&eid].rect_2d(self.world.contour_segs());
        let ok = w >= min_w - 1.0e-6 && h >= min_h - 1.0e-6;
        self.record(
            "assert_min_target_size",
            format!("size({}) = ({:.1}x{:.1}) >= ({:.1}x{:.1})", selector, w, h, min_w, min_h),
            ok,
            format!("Measured {:.1}x{:.1} px.", w, h),
        )
    }

    /// Exact Ottosson OKLCH -> linear sRGB WCAG 2.1 contrast ratio verification (`>= min_ratio`).
    pub fn assert_wcag_contrast(&mut self, selector: &str, min_ratio: f64) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "assert_wcag_contrast",
                format!("wcag_contrast({}) >= {:.2}", selector, min_ratio),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let ratio = self.world.entity_wcag_contrast(eid).unwrap_or(0.0);
        let ok = ratio >= min_ratio;
        self.record(
            "assert_wcag_contrast",
            format!("wcag_contrast({}) = {:.2}:1 >= {:.2}:1", selector, ratio, min_ratio),
            ok,
            format!("Computed exact OKLCH WCAG contrast {:.2}:1.", ratio),
        )
    }

    /// Verifies Theorem 3.2 `5x7` pixel Nyquist legibility on the active target display.
    pub fn assert_nyquist_legible(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "assert_nyquist_legible",
                format!("nyquist_legible({})", selector),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let Some(txt) = self.world.entities[&eid].node.text.as_ref() else {
            return self.record(
                "assert_nyquist_legible",
                format!("nyquist_legible({}) -> missing text", selector),
                false,
                format!("Entity `{}` has no text element to validate Nyquist legibility.", selector),
            );
        };
        let px_h = txt.style.size_em;
        let px_w = (px_h * 0.6).clamp(1.0, 4096.0);
        let status = check_nyquist_legibility_px(px_w as u16, px_h.clamp(1.0, 4096.0) as u16);
        let ok = matches!(status, NyquistStatus::FullAsciiLegible);
        self.record(
            "assert_nyquist_legible",
            format!("nyquist({:.1}x{:.1} px) == FullAsciiLegible ({:?})", px_w, px_h, status),
            ok,
            format!("Nyquist status: {:?}.", status),
        )
    }

    pub fn assert_text(&mut self, selector: &str, expected: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "assert_text",
                format!("text({}) == \"{}\"", selector, expected),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let actual = self.world.entities[&eid]
            .node
            .text
            .as_ref()
            .map(|t| t.content.as_str())
            .unwrap_or("");
        let ok = actual == expected;
        self.record(
            "assert_text",
            format!("text({}) == \"{}\" (actual=\"{}\")", selector, expected, actual),
            ok,
            if ok {
                String::from("Exact text match.")
            } else {
                format!("Expected `{}`, got `{}`.", expected, actual)
            },
        )
    }

    /// Verifies Class 1A ARMv6-M `D_Q = [-128, +128]` local coordinate bounds.
    pub fn assert_in_dq_bounds(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "assert_in_dq_bounds",
                format!("aabb({}) ⊆ [-128, 128]^3", selector),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let b = self.world.entities[&eid].aabb_3d(self.world.contour_segs());
        let ok = b.min.x >= -128.0
            && b.max.x <= 128.0
            && b.min.y >= -128.0
            && b.max.y <= 128.0
            && b.min.z >= -128.0
            && b.max.z <= 128.0;
        self.record(
            "assert_in_dq_bounds",
            format!("aabb({}) ⊆ [-128, 128]^3", selector),
            ok,
            format!(
                "AABB=[({:.1},{:.1},{:.1})..({:.1},{:.1},{:.1})].",
                b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z
            ),
        )
    }

    pub fn assert_viewport(&mut self, expected_vp: &str) -> bool {
        let actual = self.world.nav.pointer.viewport_id.clone();
        let ok = actual == expected_vp;
        self.record(
            "assert_viewport",
            format!("nav.viewport == \"{}\" (actual=\"{}\")", expected_vp, actual),
            ok,
            format!("Active viewport pointer: `{}`.", actual),
        )
    }

    pub fn assert_route(&mut self, expected_route: &str) -> bool {
        let actual = self.world.nav.pointer.active_route.clone();
        let ok = actual == expected_route;
        self.record(
            "assert_route",
            format!("nav.route == \"{}\" (actual=\"{}\")", expected_route, actual),
            ok,
            format!("Active route: `{}`.", actual),
        )
    }

    pub fn assert_breadcrumbs(&mut self, expected: &[&str]) -> bool {
        let actual: Vec<String> = self
            .world
            .breadcrumbs()
            .into_iter()
            .map(|b| b.label)
            .collect();
        let exp_vec: Vec<String> = expected.iter().map(|s| String::from(*s)).collect();
        let ok = actual == exp_vec;
        self.record(
            "assert_breadcrumbs",
            format!("breadcrumbs == {:?} (actual={:?})", exp_vec, actual),
            ok,
            format!("Breadcrumb trail: {}.", actual.join(" > ")),
        )
    }

    pub fn assert_context_menu_contains(&mut self, selector: &str, expected_label: &str) -> bool {
        let target = if selector == "viewport" || selector.is_empty() {
            None
        } else {
            let matched = match_selector(&self.world, selector).first().copied();
            if matched.is_none() {
                return self.record(
                    "assert_context_menu_contains",
                    format!("context_menu({}) ∋ \"{}\"", selector, expected_label),
                    false,
                    format!("No entity matches selector `{}`.", selector),
                );
            }
            matched
        };
        let items = self.world.resolve_context_menu(target);
        let ok = items
            .iter()
            .any(|i| i.label == expected_label || i.id == expected_label);
        self.record(
            "assert_context_menu_contains",
            format!("context_menu({}) ∋ \"{}\"", selector, expected_label),
            ok,
            if ok {
                format!("Found `{}` in {} resolved items.", expected_label, items.len())
            } else {
                let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
                format!("`{}` absent from {:?}.", expected_label, labels)
            },
        )
    }

    pub fn assert_context_menu_excludes(&mut self, selector: &str, forbidden_label: &str) -> bool {
        let target = if selector == "viewport" || selector.is_empty() {
            None
        } else {
            let matched = match_selector(&self.world, selector).first().copied();
            if matched.is_none() {
                return self.record(
                    "assert_context_menu_excludes",
                    format!("context_menu({}) ∌ \"{}\"", selector, forbidden_label),
                    false,
                    format!("No entity matches selector `{}`.", selector),
                );
            }
            matched
        };
        let items = self.world.resolve_context_menu(target);
        let present = items
            .iter()
            .any(|i| i.label == forbidden_label || i.id == forbidden_label);
        self.record(
            "assert_context_menu_excludes",
            format!("context_menu({}) ∌ \"{}\"", selector, forbidden_label),
            !present,
            if !present {
                format!("`{}` properly excluded by state/scope guards.", forbidden_label)
            } else {
                format!("Forbidden item `{}` unexpectedly present in menu.", forbidden_label)
            },
        )
    }

    pub fn assert_scope_value(&mut self, selector: &str, key: &str, expected: &str) -> bool {
        let target = if selector == "viewport" || selector.is_empty() {
            None
        } else {
            let matched = match_selector(&self.world, selector).first().copied();
            if matched.is_none() {
                return self.record(
                    "assert_scope_value",
                    format!("scope({}).{} == \"{}\"", selector, key, expected),
                    false,
                    format!("No entity matches selector `{}`.", selector),
                );
            }
            matched
        };
        let actual = self
            .world
            .resolve_scope_value(target, key)
            .map(|v| v.to_display_string())
            .unwrap_or_else(|| String::from("null"));
        let ok = actual == expected;
        self.record(
            "assert_scope_value",
            format!("scope({}).{} == \"{}\" (actual=\"{}\")", selector, key, expected, actual),
            ok,
            format!("Resolved `{}` = `{}`.", key, actual),
        )
    }

    pub fn assert_event_emitted(&mut self, event_name: &str) -> bool {
        let found = self
            .world
            .events
            .history
            .iter()
            .any(|e| e.kind.as_event_name() == event_name);
        self.record(
            "assert_event_emitted",
            format!("event_history ∋ \"{}\"", event_name),
            found,
            if found {
                format!("Event `{}` recorded in non-blocking trace.", event_name)
            } else {
                format!("Event `{}` not found in history.", event_name)
            },
        )
    }

    pub fn hover(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "hover",
                format!("hover({})", selector),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        for e in self.world.entities.values_mut() {
            e.hovered = e.id == eid;
        }
        self.world
            .dispatch_event(EventKind::HoverEnter, Some(eid), BTreeMap::new());
        self.record(
            "hover",
            format!("hover({})", selector),
            true,
            format!("Hovered `{}`.", selector),
        )
    }

    pub fn focus(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "focus",
                format!("focus({})", selector),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        for e in self.world.entities.values_mut() {
            e.focused = e.id == eid;
        }
        self.world
            .dispatch_event(EventKind::Focus, Some(eid), BTreeMap::new());
        self.record(
            "focus",
            format!("focus({})", selector),
            true,
            format!("Focused `{}`.", selector),
        )
    }

    pub fn blur(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "blur",
                format!("blur({})", selector),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        if let Some(e) = self.world.entities.get_mut(&eid) {
            e.focused = false;
        }
        self.world
            .dispatch_event(EventKind::Blur, Some(eid), BTreeMap::new());
        self.record(
            "blur",
            format!("blur({})", selector),
            true,
            format!("Blurred `{}`.", selector),
        )
    }

    pub fn press_key(&mut self, selector: &str, key: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "press_key",
                format!("press_key({}, \"{}\")", selector, key),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let mut payload = BTreeMap::new();
        payload.insert(String::from("key"), DslValue::Text(String::from(key)));
        self.world
            .dispatch_event(EventKind::KeyDown, Some(eid), payload.clone());
        self.world
            .dispatch_event(EventKind::KeyUp, Some(eid), payload);
        self.record(
            "press_key",
            format!("press_key({}, \"{}\")", selector, key),
            true,
            format!("Dispatched KeyDown/KeyUp `{}` on `{}`.", key, selector),
        )
    }

    pub fn drag(&mut self, selector: &str, dx: f64, dy: f64) -> bool {
        if !dx.is_finite() || !dy.is_finite() {
            return self.record(
                "drag",
                format!("drag({}, {}, {})", selector, dx, dy),
                false,
                String::from("Drag delta must be finite."),
            );
        }
        let ids = match_selector(&self.world, selector);
        let Some(&eid) = ids.first() else {
            return self.record(
                "drag",
                format!("drag({}, {:.1}, {:.1})", selector, dx, dy),
                false,
                format!("No entity matches `{}`.", selector),
            );
        };
        let mut payload = BTreeMap::new();
        payload.insert(String::from("dx"), DslValue::Number(dx));
        payload.insert(String::from("dy"), DslValue::Number(dy));
        self.world
            .dispatch_event(EventKind::DragStart, Some(eid), payload.clone());
        self.world.select(selector).translate(dx, dy, 0.0);
        self.world
            .dispatch_event(EventKind::DragMove, Some(eid), payload.clone());
        self.world
            .dispatch_event(EventKind::DragEnd, Some(eid), payload);
        self.record(
            "drag",
            format!("drag({}, {:.1}, {:.1})", selector, dx, dy),
            true,
            format!("Dragged `{}` by ({:.1}, {:.1}).", selector, dx, dy),
        )
    }

    pub fn mutate_entity(&mut self, selector: &str, prop: &str, val: &DslValue) -> bool {
        let ids = match_selector(&self.world, selector);
        if ids.is_empty() {
            return self.record(
                "mutate",
                format!("mutate({}, {})", selector, prop),
                false,
                format!("No entity matches `{}`.", selector),
            );
        }
        for id in ids {
            self.world.apply_entity_prop(id, prop, val);
        }
        self.world.pump_all();
        self.record(
            "mutate",
            format!("mutate({}, {} = {})", selector, prop, val.to_display_string()),
            true,
            format!("Mutated `{}.{}` cleanly.", selector, prop),
        )
    }

    pub fn set_viewport(&mut self, w: f64, h: f64) -> bool {
        if !w.is_finite() || !h.is_finite() || w < 1.0 || h < 1.0 {
            return self.record(
                "set_viewport",
                format!("viewport = ({}, {})", w, h),
                false,
                String::from("Viewport dimensions must be finite and >= 1."),
            );
        }
        let wi = w.clamp(1.0, 16384.0) as u32;
        let hi = h.clamp(1.0, 16384.0) as u32;
        if let Some(sc) = self.world.bundle.screens.get_mut(&self.world.active_screen_id) {
            sc.graph.design_viewport.width = wi;
            sc.graph.design_viewport.height = hi;
        }
        let mut payload = BTreeMap::new();
        payload.insert(String::from("width"), DslValue::Number(wi as f64));
        payload.insert(String::from("height"), DslValue::Number(hi as f64));
        self.world
            .dispatch_event(EventKind::ViewportResized, None, payload);
        self.record(
            "set_viewport",
            format!("viewport = {}x{}", wi, hi),
            true,
            format!("Updated active screen viewport to {}x{}.", wi, hi),
        )
    }

    pub fn assert_spacing(&mut self, sel_a: &str, sel_b: &str, min_gap: f64) -> bool {
        let a_ids = match_selector(&self.world, sel_a);
        let b_ids = match_selector(&self.world, sel_b);
        let (Some(&a), Some(&b)) = (a_ids.first(), b_ids.first()) else {
            return self.record(
                "assert_spacing",
                format!("spacing({}, {}) >= {:.2}", sel_a, sel_b, min_gap),
                false,
                String::from("One or both selectors matched 0 entities."),
            );
        };
        let segs = self.world.contour_segs();
        let (ax, ay, aw, ah) = self.world.entities[&a].rect_2d(segs);
        let (bx, by, bw, bh) = self.world.entities[&b].rect_2d(segs);
        let gap_x = (bx - (ax + aw)).max(ax - (bx + bw));
        let gap_y = (by - (ay + ah)).max(ay - (by + bh));
        let sep = gap_x.max(gap_y);
        let ok = min_gap.is_finite() && sep >= min_gap - 1.0e-6;
        self.record(
            "assert_spacing",
            format!("spacing({}, {}) = {:.2} >= {:.2}", sel_a, sel_b, sep, min_gap),
            ok,
            format!("Measured separating gap {:.2} px.", sep),
        )
    }

    pub fn assert_spring_settled(&mut self, selector: &str) -> bool {
        let ids = match_selector(&self.world, selector);
        if ids.is_empty() {
            return self.record(
                "assert_spring_settled",
                format!("spring_settled({})", selector),
                false,
                format!("No entity matches `{}`.", selector),
            );
        }
        let ok = ids.iter().all(|id| self.world.entities[id].spring_settled);
        self.record(
            "assert_spring_settled",
            format!("spring_settled({}) == {}", selector, ok),
            ok,
            if ok {
                String::from("Entity spring ODE settled within Lyapunov threshold.")
            } else {
                String::from("Entity spring ODE still oscillating.")
            },
        )
    }

    pub fn assert_correlation_resolved(&mut self, token_opt: Option<&str>) -> bool {
        let tok = token_opt
            .filter(|s| !s.is_empty())
            .map(String::from)
            .or_else(|| self.last_correlation_token.clone());
        let Some(token) = tok else {
            return self.record(
                "assert_correlation_resolved",
                String::from("correlation_resolved(<none>)"),
                false,
                String::from("No correlation token provided or previously issued."),
            );
        };
        let status = self.world.blocking_bridge.poll(&token).cloned();
        let ok = matches!(status, Some(CorrelationStatus::Completed { ok: true, .. }));
        self.record(
            "assert_correlation_resolved",
            format!("correlation({}) == Completed(ok:true) ({:?})", token, status),
            ok,
            format!("Correlation `{}` status: {:?}.", token, status),
        )
    }

    pub fn assert_zero_blocking_stalls(&mut self) -> bool {
        let stalls = self.world.events.internal_blocking_stalls;
        self.record(
            "assert_zero_blocking_stalls",
            format!("internal_blocking_stalls == 0 (actual={})", stalls),
            stalls == 0,
            format!("Internal blocking stalls = {}.", stalls),
        )
    }

    /// Real Tier-2 `vux_bsp::RenderBsp3D` front-to-back visibility occlusion check!
    /// Builds an actual `RenderBsp3D` over all visible world entities, derives the camera eye
    /// dynamically from viewport + scene `max_z`, skips descendants of `target`, and verifies
    /// NO strictly nearer (or coplanar later-painted) opaque SDF covers `target`'s center!
    pub fn assert_bsp_unoccluded(&mut self, selector: &str) -> bool {
        let matched = self.world.select(selector).ids().to_vec();
        if matched.is_empty() {
            return self.record(
                "assert_bsp_unoccluded",
                format!("bsp_unoccluded({selector})"),
                false,
                format!("No entity matched selector `{selector}`."),
            );
        }
        let target_id = matched[0];
        let Some(target_ent) = self.world.entities.get(&target_id) else {
            return self.record(
                "assert_bsp_unoccluded",
                format!("bsp_unoccluded({selector})"),
                false,
                format!("Target entity `{target_id}` disappeared."),
            );
        };
        if !target_ent.visible {
            return self.record(
                "assert_bsp_unoccluded",
                format!("bsp_unoccluded({selector})"),
                false,
                format!("Target `{selector}` is hidden (`visible == false`)."),
            );
        }

        let segs = self.world.contour_segs();
        let target_aabb = target_ent.aabb_3d(segs);
        let t_cx = (target_aabb.min.x + target_aabb.max.x) * 0.5;
        let t_cy = (target_aabb.min.y + target_aabb.max.y) * 0.5;
        let t_order = self
            .world
            .entity_order
            .iter()
            .position(|&id| id == target_id)
            .unwrap_or(0);

        let mut prims: Vec<vux_math::RenderPrimitive> = Vec::new();
        let mut prim_to_ent: Vec<u32> = Vec::new();
        let mut max_z = target_aabb.max.z;
        for &eid in &self.world.entity_order {
            if let Some(ent) = self.world.entities.get(&eid)
                && ent.visible
            {
                // Build exact world-space RoundedBox proxies from `ent.aabb_3d(segs)` with
                // `Transform3D::IDENTITY` for ALL visible entities (including `geom == None`
                // and non-identity transforms) so BSP splitting planes match world-space AABBs & `eye`!
                let aabb = ent.aabb_3d(segs);
                if aabb.max.z > max_z {
                    max_z = aabb.max.z;
                }
                let center = (aabb.min + aabb.max) * 0.5;
                let he = (aabb.max - aabb.min) * 0.5;
                let proxy_he = vux_math::Vec3::new(
                    he.x.max(1.0e-3),
                    he.y.max(1.0e-3),
                    he.z.max(1.0e-3),
                );
                prims.push(vux_math::RenderPrimitive {
                    id: eid,
                    dom_node_id: eid,
                    geom: vux_math::PrimitiveGeom::RoundedBox {
                        center,
                        half_extents: proxy_he,
                        radius: 0.0,
                    },
                    transform: vux_math::Transform3D::IDENTITY,
                    aabb,
                    material: ent.node.material,
                    portal_id: 0,
                });
                prim_to_ent.push(eid);
            }
        }
        let bsp = match vux_bsp::RenderBsp3D::build_static(&prims, 32.0) {
            Ok(tree) => tree,
            Err(e) => {
                return self.record(
                    "assert_bsp_unoccluded",
                    format!("bsp_unoccluded({selector})"),
                    false,
                    format!("RenderBsp3D::build_static failed: {e:?}"),
                );
            }
        };

        let (vp_w, vp_h) = self
            .world
            .active_compiled_screen()
            .map(|s| {
                (
                    s.graph.design_viewport.width as f64,
                    s.graph.design_viewport.height as f64,
                )
            })
            .unwrap_or((1280.0, 720.0));
        let eye = vux_math::Vec3::new(vp_w * 0.5, vp_h * 0.5, max_z + 1000.0);
        let mut ftb_order: Vec<u32> = Vec::new();
        bsp.as_slice()
            .traverse_f64_with_stats(eye, vux_bsp::BspTraverseOrder::FrontToBack, |pidx| {
                if let Some(&eid) = prim_to_ent.get(pidx as usize) {
                    ftb_order.push(eid);
                }
            });

        // Evaluate all BSP FTB candidates (never early-break on a split fragment of target!)
        let mut seen_eids = alloc::collections::BTreeSet::new();
        let mut occluder: Option<String> = None;
        for eid in ftb_order {
            if !seen_eids.insert(eid) {
                continue;
            }
            if eid == target_id || self.world.is_descendant(eid, target_id) {
                continue;
            }
            if let Some(ent) = self.world.entities.get(&eid)
                && ent.visible
                && ent.node.material.opaque
            {
                let o_aabb = ent.aabb_3d(segs);
                let covers_xy = t_cx >= o_aabb.min.x
                    && t_cx <= o_aabb.max.x
                    && t_cy >= o_aabb.min.y
                    && t_cy <= o_aabb.max.y;
                if !covers_xy {
                    continue;
                }
                let o_order = self
                    .world
                    .entity_order
                    .iter()
                    .position(|&id| id == eid)
                    .unwrap_or(0);
                let in_front = o_aabb.max.z > target_aabb.max.z + 1.0e-6
                    || (abs_f64(o_aabb.max.z - target_aabb.max.z) <= 1.0e-6 && o_order > t_order);
                if in_front {
                    let z_mid = (o_aabb.min.z + o_aabb.max.z) * 0.5;
                    if ent.evaluate_sdf_world(Vec3::new(t_cx, t_cy, z_mid), segs) <= 0.5 {
                        occluder = Some(ent.dom_id.clone());
                        break;
                    }
                }
            }
        }
        let ok = occluder.is_none();
        self.record(
            "assert_bsp_unoccluded",
            format!("bsp_unoccluded({selector})"),
            ok,
            match occluder {
                None => format!("RenderBsp3D FTB verified `{selector}` unobstructed."),
                Some(occ) => {
                    format!("RenderBsp3D FTB detected occluder `#{occ}` covering `{selector}`.")
                }
            },
        )
    }

    /// Evaluates an arbitrary boolean DSL equation against live entity geometry & scoped variables!
    pub fn assert_equation_expr(&mut self, expr: &crate::ast::Expr) -> bool {
        let mut vars = self
            .world
            .current_nav_enrichment(&self.world.scope_path_for_viewport())
            .to_scope_vars();
        let segs = self.world.contour_segs();
        for ent in self.world.entities.values() {
            let (x, y, w, h) = ent.rect_2d(segs);
            vars.insert(format!("{}.x", ent.dom_id), DslValue::Number(x));
            vars.insert(format!("{}.y", ent.dom_id), DslValue::Number(y));
            vars.insert(format!("{}.w", ent.dom_id), DslValue::Number(w));
            vars.insert(format!("{}.h", ent.dom_id), DslValue::Number(h));
            vars.insert(format!("{}.visible", ent.dom_id), DslValue::Bool(ent.visible));
            if let Some(c) = self.world.entity_wcag_contrast(ent.id) {
                vars.insert(format!("{}.contrast", ent.dom_id), DslValue::Number(c));
            }
        }
        let env = self.world.scopes.build_eval_env(
            &self.world.scope_path_for_viewport(),
            &self.world.bundle.tokens,
            &vars,
        );
        let ok = evaluate_dsl_expr(expr, &env)
            .map(|v| v.as_bool())
            .unwrap_or(false);
        self.record(
            "assert_equation",
            format!("evaluate_equation == {}", ok),
            ok,
            if ok {
                String::from("Analytical equation holds.")
            } else {
                String::from("Analytical equation evaluated to false.")
            },
        )
    }

    // ========================================================================
    // Declarative `.vuxdsl` `journey` / `test` Executor
    // ========================================================================

    pub fn execute_journey_decl(&mut self, journey: &JourneyDecl) {
        for step in &journey.steps {
            self.execute_test_step(step);
        }
    }

    fn execute_test_step(&mut self, step: &TestStep) {
        let env = self.world.scopes.build_eval_env(
            &self.world.scope_path_for_viewport(),
            &self.world.bundle.tokens,
            &BTreeMap::new(),
        );
        let eval_args: Vec<DslValue> = step
            .args
            .iter()
            .map(|a| evaluate_dsl_expr(a, &env).unwrap_or(DslValue::Null))
            .collect();
        let s = |idx: usize| -> String {
            eval_args
                .get(idx)
                .map(DslValue::to_display_string)
                .unwrap_or_default()
        };
        let f = |idx: usize, def: f64| -> f64 {
            eval_args
                .get(idx)
                .and_then(DslValue::as_f64)
                .unwrap_or(def)
        };

        match step.verb.as_str() {
            "click" => {
                self.click(&s(0));
            }
            "click_point" => {
                self.click_point(f(0, 0.0), f(1, 0.0));
            }
            "right_click" => {
                self.right_click(&s(0));
            }
            "context_action" => {
                self.context_action(&s(0));
            }
            "type_text" => {
                self.type_text(&s(0), &s(1));
            }
            "navigate" => {
                self.navigate(&s(0));
            }
            "navigate_route" => {
                self.navigate_route(&s(0));
            }
            "hover" => {
                self.hover(&s(0));
            }
            "focus" => {
                self.focus(&s(0));
            }
            "blur" => {
                self.blur(&s(0));
            }
            "press_key" => {
                self.press_key(&s(0), &s(1));
            }
            "drag" => {
                self.drag(&s(0), f(1, 0.0), f(2, 0.0));
            }
            "mutate" => {
                let val = eval_args.get(2).cloned().unwrap_or(DslValue::Null);
                self.mutate_entity(&s(0), &s(1), &val);
            }
            "set_viewport" => {
                self.set_viewport(f(0, 0.0), f(1, 0.0));
            }
            "click_breadcrumb" => {
                let idx_f = f(0, -1.0);
                if !idx_f.is_finite() || idx_f < 0.0 {
                    self.record(
                        "click_breadcrumb",
                        format!("click_breadcrumb({})", idx_f),
                        false,
                        String::from("Breadcrumb index must be a non-negative integer."),
                    );
                } else {
                    self.click_breadcrumb(idx_f as usize);
                }
            }
            "back" => {
                self.back();
            }
            "forward" => {
                self.forward();
            }
            "push_modal" => {
                self.world.push_modal(s(0));
                self.record("push_modal", format!("push_modal({})", s(0)), true, String::from("Modal pushed."));
            }
            "pop_modal" => {
                let p = self.world.pop_modal();
                self.record("pop_modal", format!("pop_modal() -> {:?}", p), p.is_some(), String::from("Modal popped."));
            }
            "tick" => {
                self.tick(f(0, 0.016));
            }
            "settle" => {
                self.settle(f(0, 2.0));
            }
            "emit" => {
                self.world
                    .dispatch_event(EventKind::from_name(&s(0)), None, BTreeMap::new());
                self.record("emit", format!("emit(\"{}\")", s(0)), true, String::from("Event emitted."));
            }
            "request_blocking" => {
                let timeout = f(1, 10.0) as u64;
                let ticket = self.world.submit_legacy_blocking_request(
                    s(0),
                    None,
                    BTreeMap::new(),
                    timeout,
                );
                let status = self.world.await_legacy_blocking(&ticket, 0.016);
                let ok = matches!(status, CorrelationStatus::Completed { ok: true, .. });
                self.last_correlation_token = Some(ticket.correlation_id.token.clone());
                self.record(
                    "request_blocking",
                    format!("blocking_envelope({}, corr={}) -> {:?}", s(0), ticket.correlation_id.token, status),
                    ok,
                    format!("Correlation status: {:?}.", status),
                );
            }
            "set_target" => {
                if let Some(rt) = RuntimeTarget::from_name(&s(0)) {
                    self.world.active_target = rt;
                    self.record("set_target", format!("target = {}", s(0)), true, String::from("Target updated."));
                } else {
                    self.record("set_target", format!("target = {}", s(0)), false, String::from("Unknown target."));
                }
            }
            "assert_exists" => {
                self.assert_exists(&s(0));
            }
            "assert_count" => {
                let cnt_f = f(1, -1.0);
                if !cnt_f.is_finite() || cnt_f < 0.0 {
                    self.record(
                        "assert_count",
                        format!("count({}) == {}", s(0), cnt_f),
                        false,
                        String::from("Expected count must be a non-negative integer."),
                    );
                } else {
                    self.assert_count(&s(0), cnt_f as usize);
                }
            }
            "assert_visible" => {
                self.assert_visible(&s(0));
            }
            "assert_hidden" => {
                self.assert_hidden(&s(0));
            }
            "assert_bounds" => {
                self.assert_bounds(&s(0), f(1, 0.0), f(2, 0.0), f(3, 0.0), f(4, 0.0), f(5, 1.0));
            }
            "assert_within_viewport" => {
                self.assert_within_viewport(&s(0));
            }
            "assert_no_overlap" => {
                self.assert_no_overlap(&s(0), &s(1));
            }
            "assert_siblings_no_overlap" => {
                self.assert_siblings_no_overlap(&s(0));
            }
            "assert_contained_in" => {
                self.assert_contained_in(&s(0), &s(1));
            }
            "assert_aligned" => {
                self.assert_aligned(&s(0), &s(1), f(2, 1.0));
            }
            "assert_spacing" => {
                self.assert_spacing(&s(0), &s(1), f(2, 0.0));
            }
            "assert_spring_settled" => {
                self.assert_spring_settled(&s(0));
            }
            "assert_correlation_resolved" => {
                let tok = eval_args.first().map(DslValue::to_display_string);
                self.assert_correlation_resolved(tok.as_deref());
            }
            "assert_sdf_contains" => {
                self.assert_sdf_contains(&s(0), f(1, 0.0), f(2, 0.0), f(3, 0.0));
            }
            "assert_sdf_distance" => {
                self.assert_sdf_distance(&s(0), f(1, 0.0), f(2, 0.0), f(3, 0.0), f(4, 0.0), f(5, 0.01));
            }
            "assert_not_occluded" => {
                self.assert_not_occluded(&s(0));
            }
            "assert_bsp_unoccluded" => {
                self.assert_bsp_unoccluded(&s(0));
            }
            "assert_min_target_size" => {
                self.assert_min_target_size(&s(0), f(1, 24.0), f(2, 24.0));
            }
            "assert_wcag_contrast" => {
                self.assert_wcag_contrast(&s(0), f(1, 4.5));
            }
            "assert_nyquist_legible" => {
                self.assert_nyquist_legible(&s(0));
            }
            "assert_text" => {
                self.assert_text(&s(0), &s(1));
            }
            "assert_in_dq_bounds" => {
                self.assert_in_dq_bounds(&s(0));
            }
            "assert_viewport" => {
                self.assert_viewport(&s(0));
            }
            "assert_route" => {
                self.assert_route(&s(0));
            }
            "assert_breadcrumbs" => {
                let labels: Vec<String> = match eval_args.first() {
                    Some(DslValue::List(items)) => {
                        items.iter().map(DslValue::to_display_string).collect()
                    }
                    _ => eval_args.iter().map(DslValue::to_display_string).collect(),
                };
                let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                self.assert_breadcrumbs(&refs);
            }
            "assert_context_menu_contains" => {
                self.assert_context_menu_contains(&s(0), &s(1));
            }
            "assert_context_menu_excludes" => {
                self.assert_context_menu_excludes(&s(0), &s(1));
            }
            "assert_scope_value" => {
                self.assert_scope_value(&s(0), &s(1), &s(2));
            }
            "assert_event_emitted" => {
                self.assert_event_emitted(&s(0));
            }
            "assert_zero_blocking_stalls" => {
                self.assert_zero_blocking_stalls();
            }
            "assert_equation" => {
                if let Some(ex) = step.args.first() {
                    self.assert_equation_expr(ex);
                } else {
                    self.record(
                        "assert_equation",
                        String::from("assert_equation(<missing>)"),
                        false,
                        String::from("Missing equation expression argument for `assert_equation(...)`."),
                    );
                }
            }
            other => {
                self.record(
                    other,
                    format!("unknown_step({})", other),
                    false,
                    format!("Unknown headless VM test verb `{}`.", other),
                );
            }
        }
    }
}

pub fn finalize_suite_report(cases: Vec<VmCaseReport>) -> VmSuiteReport {
    let total_cases = cases.len();
    let passed_cases = cases.iter().filter(|c| c.passed).count();
    let failed_cases = total_cases.saturating_sub(passed_cases);
    let mut total_steps = 0usize;
    let mut passed_steps = 0usize;
    let mut h = Sha256Hasher::new();
    h.update(b"vux-vm-suite/1.0");
    for c in &cases {
        h.update(c.name.as_bytes());
        h.update(&[u8::from(c.passed)]);
        h.update(&c.final_state_sha256);
        total_steps += c.steps.len();
        passed_steps += c.steps.iter().filter(|s| s.passed).count();
    }
    let failed_steps = total_steps.saturating_sub(passed_steps);
    VmSuiteReport {
        total_cases,
        passed_cases,
        failed_cases,
        total_steps,
        passed_steps,
        failed_steps,
        cases,
        suite_sha256: h.finalize(),
    }
}

fn push_xml_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
}

pub fn bytes_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}
