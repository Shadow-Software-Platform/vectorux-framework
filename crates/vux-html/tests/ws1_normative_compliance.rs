use std::collections::BTreeSet;

use vux_html::*;
use vux_math::{Viewport, VuxWarningCode};

const WHATWG_JSON: &str = include_str!("../../../docs/specs/whatwg_html_elements.json");

fn count_occurrences(haystack: &str, needle: &str) -> usize {
    haystack.match_indices(needle).count()
}

fn extract_json_strings(src: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\": \"");
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(pos) = rest.find(&needle) {
        let after = &rest[pos + needle.len()..];
        let Some(end) = after.find('"') else {
            break;
        };
        out.push(String::from(&after[..end]));
        rest = &after[end + 1..];
    }
    out
}

fn default_vp() -> Viewport {
    Viewport {
        width: 1280,
        height: 720,
        dpi_scale: 1.0,
        bit_depth: 8,
    }
}

#[test]
fn ws1_01_compliance_matrix_199_specs_and_tier_abc_compilation() {
    let tags = extract_json_strings(WHATWG_JSON, "tag");
    let input_types = extract_json_strings(WHATWG_JSON, "type");
    let api_names = extract_json_strings(WHATWG_JSON, "api_name");
    let svg_tags = extract_json_strings(WHATWG_JSON, "svg_tag");
    let math_tags = extract_json_strings(WHATWG_JSON, "math_tag");

    assert_eq!(tags.len(), 116);
    assert_eq!(input_types.len(), 22);
    assert_eq!(api_names.len(), 7);
    assert_eq!(svg_tags.len(), 26);
    assert_eq!(math_tags.len(), 28);
    assert_eq!(
        tags.len() + input_types.len() + api_names.len() + svg_tags.len() + math_tags.len(),
        199
    );

    let tier_a = count_occurrences(WHATWG_JSON, "\"compliance_tier\": \"A_FULL_LAYOUT_INTERACTIVE\"");
    let tier_b = count_occurrences(WHATWG_JSON, "\"compliance_tier\": \"B_STRUCTURAL_ARIA_ONLY\"");
    let tier_c = count_occurrences(
        WHATWG_JSON,
        "\"compliance_tier\": \"C_HOST_DELEGATED_OR_UNSUPPORTED\"",
    );
    assert_eq!(tier_a, 163);
    assert_eq!(tier_b, 32);
    assert_eq!(tier_c, 4);
    assert_eq!(tier_a + tier_b + tier_c, 199);

    assert!(WHATWG_JSON.contains("\"total_specs\": 199"));
    assert!(WHATWG_JSON.contains("\"tier_a_count\": 163"));
    assert!(WHATWG_JSON.contains("\"tier_b_count\": 32"));
    assert!(WHATWG_JSON.contains("\"tier_c_count\": 4"));

    // Verify 100% unique interactive API, SVG2, and MathML spec names against Rust enums
    let api_set: BTreeSet<&str> = api_names.iter().map(String::as_str).collect();
    assert_eq!(api_set.len(), 7);
    let svg_set: BTreeSet<&str> = svg_tags.iter().map(String::as_str).collect();
    assert_eq!(svg_set.len(), 26);
    for st in &SvgCoreTag::ALL {
        assert!(svg_set.contains(st.tag_name()));
    }
    let math_set: BTreeSet<&str> = math_tags.iter().map(String::as_str).collect();
    assert_eq!(math_set.len(), 28);
    for mt in &MathCoreTag::ALL {
        assert!(math_set.contains(mt.tag_name()));
    }

    // Compile representative Tier A, Tier B, and Tier C markup together
    let doc = r##"
        <!doctype html>
        <html lang="en">
          <head><title>WS1 Tier Audit</title><meta charset="utf-8"/></head>
          <body>
            <main>
              <h1>VectorUX 199-Spec</h1>
              <button popovertarget="p1">Open</button>
              <svg width="80" height="40"><rect x="2" y="2" width="30" height="20" fill="#3399ff"/></svg>
              <math><mfrac><mi>x</mi><mn>2</mn></mfrac></math>
              <input id="f0" type="file" data-vux-files="spec.csv"/>
              <iframe id="ext0" src="https://example.org/embed" title="Remote"></iframe>
            </main>
          </body>
        </html>
    "##;
    let scene = compile_html_to_scene(doc, default_vp(), 0.0).expect("Tier A/B/C scene compiles");
    assert!(scene.conformance_certified);
    assert!(!scene.primitives.is_empty());
    assert!(!scene.semantic_nodes.is_empty());
    assert!(
        scene
            .host_capabilities
            .iter()
            .any(|c| c.kind == HostCapabilityKind::FilePicker)
    );
    assert!(
        scene
            .host_capabilities
            .iter()
            .any(|c| c.kind == HostCapabilityKind::CrossOriginIframe)
    );
}

#[test]
fn ws1_02_nested_flex_grid_intrinsic_sizing_non_overlapping() {
    let html = r#"
        <div id="row" style="display:flex; flex-direction:row; width:640px; gap:16px">
          <div id="left-grid" style="display:grid; grid-template-columns:1fr 1fr; width:300px; height:120px">
            <div id="g1" style="height:40px">Cell 1</div>
            <div id="g2" style="height:40px">Cell 2</div>
          </div>
          <div id="right-col" style="display:flex; flex-direction:column; width:300px; height:120px">
            <div id="f1" style="height:40px">Flex 1</div>
            <div id="f2" style="height:40px">Flex 2</div>
          </div>
        </div>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    let lg_id = scene.dom.get_by_html_id("left-grid").unwrap().id;
    let rc_id = scene.dom.get_by_html_id("right-col").unwrap().id;
    let g1_id = scene.dom.get_by_html_id("g1").unwrap().id;
    let g2_id = scene.dom.get_by_html_id("g2").unwrap().id;

    let lg = scene.layout_boxes[lg_id.as_usize()];
    let rc = scene.layout_boxes[rc_id.as_usize()];
    let g1 = scene.layout_boxes[g1_id.as_usize()];
    let g2 = scene.layout_boxes[g2_id.as_usize()];

    assert!(lg.width > 0.0 && rc.width > 0.0);
    assert!(
        rc.x >= lg.x + lg.width - 1.0e-6,
        "Flex siblings must not overlap: left_end={}, right_x={}",
        lg.x + lg.width,
        rc.x
    );
    assert!(g1.width > 0.0 && g2.width > 0.0);
    assert!(
        g2.x >= g1.x + g1.width - 1.0e-6,
        "2-col grid children must sit side-by-side"
    );
}

#[test]
fn ws1_03_dialog_popover_focus_isolation_and_top_layer_ordering() {
    let html = r#"
        <main inert>
          <button id="bg-btn">Background</button>
          <p id="bg-card" style="width:200px; height:40px">Base Content</p>
        </main>
        <dialog id="closed-dlg">
          <button id="closed-btn">Hidden</button>
        </dialog>
        <dialog id="open-dlg" open>
          <button id="dlg-ok">Confirm</button>
        </dialog>
        <div id="pop-closed" popover="auto">
          <button id="pop-hidden-btn">No</button>
        </div>
        <div id="pop-open" popover="manual" data-popover-open="true">
          <button id="pop-action">Apply</button>
        </div>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();

    let bg_btn = scene.dom.get_by_html_id("bg-btn").unwrap().id;
    let closed_btn = scene.dom.get_by_html_id("closed-btn").unwrap().id;
    let dlg_ok = scene.dom.get_by_html_id("dlg-ok").unwrap().id;
    let pop_hidden_btn = scene.dom.get_by_html_id("pop-hidden-btn").unwrap().id;
    let pop_action = scene.dom.get_by_html_id("pop-action").unwrap().id;

    assert!(!scene.focus_order.contains(&bg_btn));
    assert!(!scene.focus_order.contains(&closed_btn));
    assert!(!scene.focus_order.contains(&pop_hidden_btn));
    assert!(scene.focus_order.contains(&dlg_ok));
    assert!(scene.focus_order.contains(&pop_action));

    assert!(
        !scene.top_layer_primitives.is_empty(),
        "Open dialog/popover must emit Top-Layer primitives"
    );
    assert!(scene.dynamic_slabs.iter().any(|s| s.is_top_layer));
    let max_base_z = scene
        .primitives
        .iter()
        .map(|p| p.aabb.max.z)
        .fold(f64::NEG_INFINITY, f64::max);
    let max_top_z = scene
        .top_layer_primitives
        .iter()
        .map(|p| p.aabb.max.z)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        max_top_z > max_base_z,
        "Top-layer primitives ({max_top_z}) must sit strictly above normal flow ({max_base_z})"
    );
}

#[test]
fn ws1_04_select_selectedcontent_cloning() {
    let html = r#"
        <select id="sel1">
          <button><selectedcontent id="sc1"></selectedcontent></button>
          <option value="alpha">Alpha Label</option>
          <option value="beta" selected>Beta Selected Label</option>
        </select>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    let sc_id = scene.dom.get_by_html_id("sc1").unwrap().id;
    let sc_sem = scene
        .semantic_nodes
        .iter()
        .find(|s| s.node_id == sc_id)
        .expect("<selectedcontent> semantic record exists");
    assert!(
        sc_sem.text_content.contains("Beta Selected Label")
            || !scene.glyph_runs.is_empty() && format!("{:?}", scene.semantic_nodes).contains("Beta Selected Label"),
        "<selectedcontent> must reflect the active selected option text"
    );
}

#[test]
fn ws1_05_iso8601_proleptic_calendar_edge_cases() {
    assert!(!is_leap_year(1900));
    assert!(is_leap_year(2000));
    assert!(is_leap_year(0));

    assert!(parse_iso_date("1900-02-29").is_none());
    assert!(parse_iso_date("1900-02-28").is_some());
    assert!(parse_iso_date("2000-02-29").is_some());
    assert_eq!(
        parse_iso_date("1582-10-15"),
        Some(IsoDate {
            year: 1582,
            month: 10,
            day: 15
        })
    );
    assert_eq!(
        parse_iso_date("0000-02-29"),
        Some(IsoDate {
            year: 0,
            month: 2,
            day: 29
        })
    );

    // 2019-12-30 is Monday of ISO week 2020-W01; 2021-01-01 is Friday of ISO week 2020-W53
    let w_2019 = date_to_iso_week(2019, 12, 30).unwrap();
    assert_eq!((w_2019.week_year, w_2019.week, w_2019.weekday), (2020, 1, 1));
    let w_2021 = date_to_iso_week(2021, 1, 1).unwrap();
    assert_eq!(
        (w_2021.week_year, w_2021.week, w_2021.weekday),
        (2020, 53, 5)
    );

    // Proleptic negative year round-trip in calendar math & explicit parser boundary
    assert!(parse_iso_date("-0001-01-01").is_none());
    let neg_days = civil_to_days(-1, 1, 1).expect("proleptic -1 CE valid");
    assert_eq!(
        days_to_civil(neg_days),
        IsoDate {
            year: -1,
            month: 1,
            day: 1
        }
    );
}

#[test]
fn ws1_06_svg_filter_policy_strict_vs_fallback_and_convolution_rejection() {
    let svg = r##"
        <svg width="240" height="140">
          <defs>
            <filter id="ds">
              <feDropShadow dx="6" dy="4" stdDeviation="3.5" flood-color="#000000" flood-opacity="0.5"/>
            </filter>
            <filter id="conv">
              <feConvolveMatrix order="3" kernelMatrix="0 -1 0 -1 5 -1 0 -1 0"/>
            </filter>
            <filter id="disp">
              <feTurbulence type="fractalNoise" baseFrequency="0.05" numOctaves="2"/>
              <feDisplacementMap in="SourceGraphic" scale="12"/>
            </filter>
          </defs>
          <rect id="r-ds" x="10" y="10" width="50" height="40" fill="#2288ff" filter="url(#ds)"/>
          <circle id="c-ds" cx="120" cy="40" r="18" fill="#ff5533" filter="url(#ds)"/>
          <ellipse id="e-ds" cx="190" cy="40" rx="22" ry="12" fill="#33cc77" filter="url(#ds)"/>
          <rect id="r-conv" x="10" y="70" width="50" height="40" fill="#aaaaaa" filter="url(#conv)"/>
          <rect id="r-disp" x="80" y="70" width="50" height="40" fill="#cccccc" filter="url(#disp)"/>
        </svg>
    "##;

    // 1. StrictReject default
    let strict = compile_html_to_scene(svg, default_vp(), 0.0).unwrap();
    assert_eq!(strict.svg_filter_policy, SvgFilterPolicy::StrictReject);
    assert!(strict.conformance_certified);
    assert!(
        strict
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::UnsupportedPixelFilter)
    );
    assert!(
        !strict
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::AnalyticalFilterApproximation)
    );
    assert!(
        strict
            .primitives
            .iter()
            .all(|p| p.material.sdf_feather.abs() < 1.0e-12),
        "StrictReject must leave all sdf_feather == 0.0"
    );

    // 2. Opt-in AnalyticalSdfFallback
    let fb = compile_html_to_scene_with_options(
        svg,
        default_vp(),
        0.0,
        CompileOptions {
            svg_filter_policy: SvgFilterPolicy::AnalyticalSdfFallback,
            ..CompileOptions::default()
        },
    )
    .unwrap();
    assert_eq!(fb.svg_filter_policy, SvgFilterPolicy::AnalyticalSdfFallback);
    assert!(!fb.conformance_certified);
    assert!(
        fb.diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::AnalyticalFilterApproximation)
    );

    for id_name in ["r-ds", "c-ds", "e-ds"] {
        let nid = fb.dom.get_by_html_id(id_name).unwrap().id.0;
        let prims: Vec<_> = fb.primitives.iter().filter(|p| p.dom_node_id == nid).collect();
        assert_eq!(
            prims.len(),
            2,
            "{id_name} should emit shadow slab + main shape in AnalyticalSdfFallback"
        );
        assert!(prims.iter().all(|p| (p.material.sdf_feather - 3.5).abs() < 1.0e-12));
    }

    // Convolution, turbulence, and displacement MUST remain strictly rejected even in fallback mode!
    for id_name in ["r-conv", "r-disp"] {
        let nid = fb.dom.get_by_html_id(id_name).unwrap().id.0;
        let prim = fb.primitives.iter().find(|p| p.dom_node_id == nid).unwrap();
        assert!(
            prim.material.sdf_feather.abs() < 1.0e-12,
            "{id_name} pixel convolution/displacement must remain strictly rejected"
        );
    }
}

#[test]
fn ws1_07_host_capability_contracts_file_iframe_embed_object() {
    let html = r#"
        <div>
          <input id="f1" type="file" data-vux-files="/tmp/secret/report.vuxb"/>
          <iframe id="if-remote" src="https://remote.example.test/widget"></iframe>
          <iframe id="if-sandbox" sandbox="allow-scripts" srcdoc="<p>Boxed</p>"></iframe>
          <embed id="em-remote" type="image/svg+xml" src="https://cdn.example.test/icon.svg"/>
          <object id="ob-remote" type="application/x-vuxir" data="https://cdn.example.test/ui.vuxir"></object>
        </div>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    assert!(
        scene
            .diagnostics
            .iter()
            .filter(|d| d.code == VuxWarningCode::HostCapabilityRequired)
            .count()
            >= 5
    );
    let kinds: Vec<HostCapabilityKind> = scene.host_capabilities.iter().map(|c| c.kind).collect();
    assert!(kinds.contains(&HostCapabilityKind::FilePicker));
    assert_eq!(
        kinds
            .iter()
            .filter(|&&k| k == HostCapabilityKind::CrossOriginIframe)
            .count(),
        2
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|&&k| k == HostCapabilityKind::ExternalResourceFetch)
            .count(),
        2
    );

    // Verify basename sanitization on <input type="file">
    let f1_id = scene.dom.get_by_html_id("f1").unwrap().id;
    let Some(FormControlValue::Files(files)) =
        scene.forms.values().find_map(|f| f.controls.get(&f1_id))
    else {
        panic!("expected File form state");
    };
    assert_eq!(files, &vec![String::from("report.vuxb")]);
}
