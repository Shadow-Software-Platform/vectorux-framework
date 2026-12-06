//! Native `x86_64` Cross-ISA Determinism Baseline Harness for `vux-wasm-shim`.
//!
//! Runs the exact same `#![no_std]` + `alloc` 4-workload canonical hash suite natively on
//! `x86_64-pc-windows-msvc` (both debug `-O0` and release `-O3`) and verifies repeated-run
//! bit-exact determinism plus telemetry bounds.

use vux_wasm_shim::{
    WORKLOAD_COUNT, last_glyph_count, last_html_prims, last_vuxb_bytes, run_canonical_hash_suite,
    wasm_digest_byte, wasm_run_canonical_hash_suite,
};

fn to_hex(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for &b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

#[test]
fn native_canonical_4_workloads_deterministic_and_emit_json() {
    let d1 = run_canonical_hash_suite().expect("canonical suite run 1");
    let d2 = run_canonical_hash_suite().expect("canonical suite run 2");
    assert_eq!(d1, d2, "Native repeated runs diverged!");

    // Also verify the exact C ABI static AtomicU8 export path returns bit-identical digests!
    let count = wasm_run_canonical_hash_suite();
    assert_eq!(count, WORKLOAD_COUNT as u32);
    let mut from_abi = [[0u8; 32]; WORKLOAD_COUNT];
    for (w, slot) in from_abi.iter_mut().enumerate() {
        for (i, b) in slot.iter_mut().enumerate() {
            *b = wasm_digest_byte((w * 32 + i) as u32);
        }
    }
    assert_eq!(d1, from_abi, "ABI byte accessor diverged from direct Rust call!");

    let glyph_count = last_glyph_count();
    let vuxb_bytes = last_vuxb_bytes();
    let html_prims = last_html_prims();
    assert!(glyph_count >= 455, "Expected >= 455 Tier-1 glyphs, got {glyph_count}");
    assert!(vuxb_bytes > 64, "Expected real VUXB stream, got {vuxb_bytes} B");
    assert!(html_prims > 0, "Expected compiled HTML 3D primitives, got 0");

    let profile = if cfg!(debug_assertions) {
        "x86_64_debug_O0"
    } else {
        "x86_64_release_O3"
    };
    println!(
        "VUX_NATIVE_DIGESTS_JSON:{{\"profile\":\"{}\",\"math\":\"{}\",\"font\":\"{}\",\"bsp\":\"{}\",\"html_render\":\"{}\",\"glyph_count\":{},\"vuxb_bytes\":{},\"html_prims\":{}}}",
        profile,
        to_hex(&d1[0]),
        to_hex(&d1[1]),
        to_hex(&d1[2]),
        to_hex(&d1[3]),
        glyph_count,
        vuxb_bytes,
        html_prims
    );
}

#[test]
fn top_layer_title_and_dialog_render_in_studio_and_bsp_without_body_overwrite() {
    use vux_bsp::{BspTraverseOrder, DynamicSlab};
    use vux_html::compile_html_to_scene;
    use vux_math::{Camera3D, PI, RenderPrimitive, Vec3, Viewport};
    use vux_render::backend::{RenderInput, collect_bsp_order};
    use vux_render::studio_app::{StudioState, studio_render_frame_with_html};
    use vux_render::tessellator::LiveHtmlSceneInput;

    const DIALOG_HTML: &str = r#"<!DOCTYPE html>
<html><head><title>Dlg</title>
<style>body { background: #141824; color: #eef2ff; } dialog { background: #dc2626; color: #ffffff; }</style>
</head><body><main><p>Body</p></main><dialog open><h2>Modal</h2></dialog></body></html>"#;

    let scene = compile_html_to_scene(DIALOG_HTML, Viewport::new(720, 440, 1.0, 8), 0.0)
        .expect("compile dialog html");
    assert!(
        scene.top_layer_primitives.len() >= 2,
        "expected <title> + <dialog open> top_layer_primitives, got {}",
        scene.top_layer_primitives.len()
    );

    // 1. Verify resolved BSP BackToFront order places body (prim 0) FIRST, never last!
    let base_len = scene.primitives.len();
    let mut resolved_prims: Vec<RenderPrimitive> = Vec::with_capacity(base_len + scene.top_layer_primitives.len());
    resolved_prims.extend_from_slice(&scene.primitives);
    resolved_prims.extend_from_slice(&scene.top_layer_primitives);
    let resolved_slabs: Vec<DynamicSlab> = scene
        .dynamic_slabs
        .iter()
        .map(|s| {
            let mut adj = *s;
            if adj.is_top_layer {
                adj.prim_index = (base_len as u32).saturating_add(adj.prim_index);
            }
            adj
        })
        .collect();
    let vp = Viewport::new(720, 440, 1.0, 8);
    let cam = Camera3D {
        eye: Vec3::new(360.0, 220.0, 500.0),
        target: Vec3::new(360.0, 220.0, 0.0),
        up: Vec3::new(0.0, -1.0, 0.0),
        fov_y_rad: PI / 3.0,
        z_near: 0.5,
        z_far: 1500.0,
        zoom: 1.0,
        orthographic: false,
    };
    let mut bsp_inp = RenderInput::new(
        &resolved_prims,
        &scene.positioned_glyphs,
        &scene.glyph_runs,
        cam,
        vp,
    );
    bsp_inp.dynamic_slabs = &resolved_slabs;
    bsp_inp.bsp = Some(&scene.bsp_static);
    let (order, _) = collect_bsp_order(&bsp_inp, BspTraverseOrder::BackToFront);
    assert_eq!(order.first().copied(), Some(0), "body prim 0 must paint FIRST in BackToFront, got {order:?}");
    assert!(
        order.iter().any(|&idx| idx >= base_len),
        "resolved top_layer indices >= {base_len} must appear in BSP traversal: {order:?}"
    );

    // 2. Verify Studio Scene 05 LiveHtmlSceneInput emits top-layer triangles in BOTH 2D Flatten & 3D BSP!
    let without_top = LiveHtmlSceneInput {
        primitives: &scene.primitives,
        top_layer_primitives: &[],
        dynamic_slabs: &[],
        positioned_glyphs: &scene.positioned_glyphs,
        glyph_runs: &scene.glyph_runs,
        gradient_stops: &scene.gradient_stops,
        contour_segs: &scene.contour_segs,
        background: scene.background,
        layout_width: 720.0,
        layout_height: 440.0,
        bsp_max_depth: scene.bsp_static.max_depth as u32,
        dom_node_count: scene.dom.nodes.len() as u32,
        aria_node_count: scene.aria_tree.nodes.len() as u32,
        rev: 1,
    };
    let with_top = LiveHtmlSceneInput {
        top_layer_primitives: &scene.top_layer_primitives,
        dynamic_slabs: &scene.dynamic_slabs,
        ..without_top
    };

    for flatten_2d in [true, false] {
        let mut st_no = StudioState {
            scene_index: 4,
            flatten_2d,
            auto_orbit: false,
            ..StudioState::default()
        };
        let mut st_yes = st_no;
        let out_no = studio_render_frame_with_html(&mut st_no, 1280.0, 720.0, 0.0, Some(&without_top));
        let out_yes = studio_render_frame_with_html(&mut st_yes, 1280.0, 720.0, 0.0, Some(&with_top));
        assert!(
            out_yes.scene.tri_count > out_no.scene.tri_count,
            "flatten_2d={flatten_2d}: expected top-layer tris > base tris ({} <= {})",
            out_yes.scene.tri_count,
            out_no.scene.tri_count
        );
    }

    // 3. Verify title-only HTML emits top_layer_primitives > 0 (so primitives.len() + top_layer_primitives.len() > 0)
    // and wasm_studio_render_frame renders Scene 05 cleanly.
    let title_only = compile_html_to_scene("<title>OnlyTitle</title>", Viewport::new(720, 440, 1.0, 8), 0.0)
        .expect("compile title-only html");
    assert!(
        title_only.primitives.len().saturating_add(title_only.top_layer_primitives.len()) > 0,
        "title-only HTML must report non-zero primitive count"
    );
    vux_wasm_shim::wasm_studio_init(0, 0);
    vux_wasm_shim::wasm_studio_set_param(1, 4); // scene_index = 4
    let total_tris = vux_wasm_shim::wasm_studio_render_frame(1280.0, 720.0, 0.0);
    assert!(total_tris > 100, "wasm_studio_render_frame scene 4 returned {total_tris}");
}

#[test]
fn native_perceptual_phase1_digest_deterministic() {
    let d1 = vux_wasm_shim::run_perceptual_digest().expect("perceptual digest 1");
    let d2 = vux_wasm_shim::run_perceptual_digest().expect("perceptual digest 2");
    assert_eq!(d1, d2, "Perceptual Phase 1 digest not deterministic across runs");

    assert_eq!(vux_wasm_shim::wasm_run_perceptual_digest(), 1);
    let mut from_abi = [0u8; 32];
    for (i, b) in from_abi.iter_mut().enumerate() {
        *b = vux_wasm_shim::wasm_perceptual_digest_byte(i as u32);
    }
    assert_eq!(d1, from_abi, "Perceptual ABI byte accessor diverged");
    println!("VUX_NATIVE_PERCEPTUAL_SHA256:{}", to_hex(&d1));
}

#[test]
fn native_nre_phase2_digest_deterministic() {
    let d1 = vux_wasm_shim::run_nre_parity_digest().expect("nre digest 1");
    let d2 = vux_wasm_shim::run_nre_parity_digest().expect("nre digest 2");
    assert_eq!(d1, d2, "Phase 2 NRE parity digest not deterministic across runs");

    assert_eq!(vux_wasm_shim::wasm_run_nre_parity_digest(), 1);
    let mut from_abi = [0u8; 32];
    for (i, b) in from_abi.iter_mut().enumerate() {
        *b = vux_wasm_shim::wasm_nre_parity_digest_byte(i as u32);
    }
    assert_eq!(d1, from_abi, "NRE ABI byte accessor diverged");
    println!("VUX_NATIVE_NRE_SHA256:{}", to_hex(&d1));
}

#[test]
fn native_hci_ptc_phase3_digest_deterministic() {
    let d1 = vux_wasm_shim::run_hci_ptc_digest().expect("hci/ptc digest 1");
    let d2 = vux_wasm_shim::run_hci_ptc_digest().expect("hci/ptc digest 2");
    assert_eq!(d1, d2, "Phase 3 HCI+Presentron digest not deterministic across runs");

    assert_eq!(vux_wasm_shim::wasm_run_hci_ptc_digest(), 1);
    let mut from_abi = [0u8; 32];
    for (i, b) in from_abi.iter_mut().enumerate() {
        *b = vux_wasm_shim::wasm_hci_ptc_digest_byte(i as u32);
    }
    assert_eq!(d1, from_abi, "HCI+PTC ABI byte accessor diverged");
    println!("VUX_NATIVE_HCI_PTC_SHA256:{}", to_hex(&d1));
}

#[test]
fn native_dsl_cross_isa_digest_deterministic() {
    let d1 = vux_wasm_shim::run_dsl_parity_digest();
    let d2 = vux_wasm_shim::run_dsl_parity_digest();
    assert_eq!(d1, d2, "VUX-DSL cross-ISA digest not deterministic across runs");

    assert_eq!(vux_wasm_shim::wasm_run_dsl_digest(), 1);
    let mut from_abi = [0u8; 32];
    for (i, b) in from_abi.iter_mut().enumerate() {
        *b = vux_wasm_shim::wasm_dsl_digest_byte(i as u32);
    }
    assert_eq!(d1, from_abi, "VUX-DSL ABI byte accessor diverged");
    println!("VUX_NATIVE_DSL_SHA256:{}", to_hex(&d1));
}

#[test]
fn adv2_49_wasm_dsl_ide_utf8_truncation_empty_doc_and_valid_status_json() {
    vux_wasm_shim::wasm_dsl_ide_init(0, 0);
    let cap = vux_wasm_shim::wasm_dsl_ide_src_cap() as usize;
    assert_eq!(cap, 65_536);

    // 1. Construct a >65,536-byte DSL buffer where a 4-byte emoji '🚀' straddles byte 65_536!
    let mut doc = String::from("screen custom_big_doc {\n    text #t \"");
    while doc.len() < cap - 2 {
        doc.push('a');
    }
    doc.push('🚀'); // bytes [cap-2 .. cap+2] -> byte `cap` slices right inside '🚀'!
    doc.push_str("\"\n}\n");
    let raw = doc.as_bytes();
    assert!(raw.len() > cap);

    // Stage bytes [0..cap] cleanly (0 unsafe blocks!)
    vux_wasm_shim::host_dsl_ide_stage_source_bytes(&raw[..cap]);
    let _ = vux_wasm_shim::wasm_dsl_ide_set_source(cap as u32, 0);
    let _ = vux_wasm_shim::wasm_dsl_ide_render_frame(1280.0, 800.0, 0.0);

    let stored = vux_wasm_shim::host_dsl_ide_read_source_bytes();
    let stored_str = String::from_utf8(stored).expect("stored DSL source must be valid UTF-8");
    assert!(
        stored_str.starts_with("screen custom_big_doc"),
        "UTF-8 truncation at 64 KiB silently wiped user doc to Preset 0! prefix={:?}",
        &stored_str[..stored_str.len().min(60)]
    );

    // 2. Intentionally clearing the document (len = 0) must stay empty, NOT resurrect Preset 0!
    let _ = vux_wasm_shim::wasm_dsl_ide_set_source(0, 0);
    let _ = vux_wasm_shim::wasm_dsl_ide_render_frame(1280.0, 800.0, 0.0);
    assert_eq!(
        vux_wasm_shim::wasm_dsl_ide_src_len(),
        0,
        "intentionally empty document was overwritten back to Preset 0!"
    );

    // 3. Status JSON must remain valid balanced JSON even with 200+ diagnostics!
    let mut spam = String::from("screen s {\n");
    for i in 0..200 {
        spam.push_str(&format!("    buton #b{i} \"x\" w: 100 h: 40\n"));
    }
    spam.push_str("}\n");
    let sb = spam.as_bytes();
    let slen = sb.len().min(cap);
    vux_wasm_shim::host_dsl_ide_stage_source_bytes(&sb[..slen]);
    let _ = vux_wasm_shim::wasm_dsl_ide_set_source(slen as u32, 0);
    let _ = vux_wasm_shim::wasm_dsl_ide_render_frame(1280.0, 800.0, 0.0);
    let st_bytes = vux_wasm_shim::host_dsl_ide_read_status_bytes();
    let st_json = String::from_utf8(st_bytes).expect("status JSON must be valid UTF-8");
    assert!(
        st_json.starts_with('{') && st_json.ends_with("]}"),
        "status JSON truncated mid-object! len={} tail={:?}",
        st_json.len(),
        &st_json[st_json.len().saturating_sub(40)..]
    );
}
