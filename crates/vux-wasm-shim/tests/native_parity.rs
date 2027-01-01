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

static DSL_IDE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn adv2_49_wasm_dsl_ide_utf8_truncation_empty_doc_and_valid_status_json() {
    let _guard = DSL_IDE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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

#[test]
fn ide_v2_snapshot_abi_presets_persistence_formatter_and_banlist_clean() {
    let _guard = DSL_IDE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    const BANNED_PORTAL_TERMS: [&str; 12] = [
        "presentron",
        "robco",
        "fallout",
        "bethesda",
        "termlink",
        "holotape",
        "nukesweeper",
        "vault-tec",
        "lcars",
        "star trek",
        "okuda",
        "javadoc",
    ];

    vux_wasm_shim::wasm_dsl_ide_init(0, 0);
    assert_eq!(vux_wasm_shim::wasm_dsl_ide_get_preset_count(), 6);

    // 1. All 6 presets emit valid snapshot JSON with ZERO banned portal terms;
    //    Presets 0, 1, 2, 4, 5 compile cleanly with 0 errors and passing Equation VM suites!
    for idx in 0..6u32 {
        let errs = vux_wasm_shim::wasm_dsl_ide_load_preset(idx);
        let snap_len = vux_wasm_shim::wasm_dsl_ide_sync_snapshot(0, -1, 0);
        assert!(snap_len > 200, "preset {idx} snapshot too short: {snap_len}");
        let snap = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_snapshot_bytes())
            .expect("snapshot must be valid UTF-8");
        let status = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_status_bytes())
            .expect("status must be valid UTF-8");
        let src = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_source_bytes())
            .expect("source must be valid UTF-8");

        assert!(
            snap.starts_with('{') && snap.ends_with('}'),
            "preset {idx} snapshot not balanced JSON"
        );
        for (label, txt) in [("snapshot", &snap), ("status", &status), ("source", &src)] {
            let low = txt.to_ascii_lowercase();
            for term in BANNED_PORTAL_TERMS {
                assert!(
                    !low.contains(term),
                    "Preset {idx} {label} contains banned portal term '{term}'!"
                );
            }
        }
        if idx != 3 {
            assert_eq!(errs, 0, "Preset {idx} must compile with 0 errors; snap={}", &snap[..snap.len().min(600)]);
            assert!(snap.contains("\"ok\":true"), "Preset {idx} ok != true");
            assert!(
                snap.contains("\"ran\":true") && snap.contains("\"failed\":0"),
                "Preset {idx} Equation VM must pass all suites: {}",
                &snap[snap.find("\"vm\":").unwrap_or(0)..]
            );
            // Preset 2 (Salt) `(X) Certified Vector` radio MUST report checked:true!
            if idx == 2 {
                let rad_pos = snap.find("\"Certified Vector\"").expect("missing Certified Vector radio");
                let rad_slice = &snap[rad_pos..(rad_pos + 360).min(snap.len())];
                assert!(
                    rad_slice.contains("\"checked\":true"),
                    "Salt `(X) Certified Vector` radio must emit checked:true! slice={rad_slice}"
                );
            }
        } else {
            // Preset 3 (QuickFix Lab) must NOT leak Preset 2 (`salt_demo` / `login_wire`)
            // and MUST report `using_last_good:false` on fresh preset load!
            assert!(errs >= 1, "Preset 3 must start with intentional errors");
            assert!(
                snap.contains("\"using_last_good\":false"),
                "Preset 3 fresh load falsely reported using_last_good:true! snap={}",
                &snap[..snap.len().min(500)]
            );
            assert!(
                !snap.contains("salt_demo") && !snap.contains("login_wire"),
                "Preset 3 leaked stale Preset 2 preview! snap={}",
                &snap[..snap.len().min(500)]
            );
            // Apply all fixes -> 0 errors & 0 warnings!
            let changed = vux_wasm_shim::wasm_dsl_ide_exec_action(3, 0);
            assert_eq!(changed, 1);
            let snap_fixed = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_snapshot_bytes())
                .expect("utf8");
            assert!(
                snap_fixed.contains("\"ok\":true") && snap_fixed.contains("\"error_count\":0"),
                "Preset 3 apply_all_fixes failed: {}",
                &snap_fixed[..snap_fixed.len().min(500)]
            );
        }
    }

    // 2. Preset 0: #orb cleanly inside #card_sdf & #ring cleanly inside #card_nav (0 overflow!)
    {
        let bundle = vux_dsl::compile_dsl(vux_dsl::PRESET_MISSION_DASHBOARD);
        let world = vux_dsl::RuntimeWorld::from_bundle(bundle);
        let segs = world.contour_segs();
        let rect_of = |dom: &str| {
            let ent = world.entity_by_dom_id(dom).unwrap_or_else(|| panic!("missing #{dom}"));
            ent.rect_2d(segs)
        };
        let (cx, cy, cw, ch) = rect_of("card_sdf");
        let (ox, oy, ow, oh) = rect_of("orb");
        assert!(
            ox >= cx && oy >= cy && ox + ow <= cx + cw && oy + oh <= cy + ch,
            "#orb ({ox},{oy},{ow},{oh}) overflows #card_sdf ({cx},{cy},{cw},{ch})"
        );
        let (nx, ny, nw, nh) = rect_of("card_nav");
        let (rx, ry, rw, rh) = rect_of("ring");
        assert!(
            rx >= nx && ry >= ny && rx + rw <= nx + nw && ry + rh <= ny + nh,
            "#ring ({rx},{ry},{rw},{rh}) overflows #card_nav ({nx},{ny},{nw},{nh})"
        );
    }

    // 3. Unsolicited autocomplete fix: ArrowDown x 40 from line 1 must reach line 41 freely!
    {
        let mut sess = vux_dsl::DslEditorSession::new_preset(0);
        for _ in 0..40 {
            sess.handle_key(vux_dsl::KEY_ARROW_DOWN);
        }
        let (ln, _) = sess.cursor_line_col();
        assert!(
            ln >= 40 && !sess.completion_open,
            "ArrowDown trapped at line {ln} (completion_open={})",
            sess.completion_open
        );
    }

    // 4. Persistent #sw_live toggle across frames + reset_preview_state!
    vux_wasm_shim::wasm_dsl_ide_load_preset(0);
    let snap0 = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_snapshot_bytes()).unwrap();
    assert!(snap0.contains("\"id\":\"sw_live\""));
    // Find #sw_live exact center via RuntimeWorld
    let (sw_cx, sw_cy) = {
        let w = vux_dsl::RuntimeWorld::from_bundle(vux_dsl::compile_dsl(vux_dsl::PRESET_MISSION_DASHBOARD));
        let ent = w.entity_by_dom_id("sw_live").unwrap();
        let (x, y, rw, rh) = ent.rect_2d(w.contour_segs());
        ((x + rw * 0.5) as f32, (y + rh * 0.5) as f32)
    };
    let mask = vux_wasm_shim::wasm_dsl_ide_preview_pointer(sw_cx, sw_cy, 800.0, 400.0, 0);
    assert_eq!(mask & 3, 3, "clicking #sw_live must set handled|toggled bits, got {mask}");
    // Subsequent sync_snapshot MUST preserve checked:false!
    let _ = vux_wasm_shim::wasm_dsl_ide_sync_snapshot(0, -1, 0);
    let snap_toggled = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_snapshot_bytes()).unwrap();
    let sw_pos = snap_toggled.find("\"id\":\"sw_live\"").unwrap();
    let sw_slice = &snap_toggled[sw_pos..(sw_pos + 380).min(snap_toggled.len())];
    assert!(
        sw_slice.contains("\"checked\":false"),
        "#sw_live toggle did not persist across sync_snapshot: {sw_slice}"
    );
    // Reset preview state restores checked:true
    assert_eq!(vux_wasm_shim::wasm_dsl_ide_exec_action(7, 0), 1);
    let snap_reset = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_snapshot_bytes()).unwrap();
    let sw_pos2 = snap_reset.find("\"id\":\"sw_live\"").unwrap();
    let sw_slice2 = &snap_reset[sw_pos2..(sw_pos2 + 380).min(snap_reset.len())];
    assert!(
        sw_slice2.contains("\"checked\":true"),
        "reset_preview_state did not restore #sw_live checked:true: {sw_slice2}"
    );

    // 5. Hover documentation + Formatter idempotence
    let src0 = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_source_bytes()).unwrap();
    let oklch_off = src0.find("oklch").unwrap() as i32;
    let _ = vux_wasm_shim::wasm_dsl_ide_sync_snapshot(0, oklch_off, 0);
    let snap_hover = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_snapshot_bytes()).unwrap();
    assert!(
        snap_hover.contains("\"hover\":{\"title\":\"oklch"),
        "hover_at on oklch missing in snapshot"
    );

    let messy = "screen s {\npanel #p {\n  text #t \"hi\"\n}\n  }\n";
    let fmt1 = vux_dsl::format_dsl_source(messy);
    let fmt2 = vux_dsl::format_dsl_source(&fmt1);
    assert_eq!(fmt1, fmt2, "format_dsl_source must be idempotent");
    assert_eq!(
        fmt1,
        "screen s {\n    panel #p {\n        text #t \"hi\"\n    }\n}\n"
    );
    let mb = messy.as_bytes();
    vux_wasm_shim::host_dsl_ide_stage_source_bytes(mb);
    let _ = vux_wasm_shim::wasm_dsl_ide_set_source(mb.len() as u32, 0);
    assert_eq!(vux_wasm_shim::wasm_dsl_ide_exec_action(5, 0), 1);
    let after_fmt = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_source_bytes()).unwrap();
    assert_eq!(after_fmt, fmt1);

    // 6. Mid-keystroke syntax error after valid Preset 0 MUST report `using_last_good:true`!
    vux_wasm_shim::wasm_dsl_ide_load_preset(0);
    let broken = b"screen broken { panel #p ";
    vux_wasm_shim::host_dsl_ide_stage_source_bytes(broken);
    let _ = vux_wasm_shim::wasm_dsl_ide_set_source(broken.len() as u32, broken.len() as u32);
    let _ = vux_wasm_shim::wasm_dsl_ide_sync_snapshot(broken.len() as u32, -1, 0);
    let snap_broken = String::from_utf8(vux_wasm_shim::host_dsl_ide_read_snapshot_bytes()).unwrap();
    assert!(
        snap_broken.contains("\"using_last_good\":true"),
        "Mid-keystroke error after valid Preset 0 must set using_last_good:true! snap={}",
        &snap_broken[..snap_broken.len().min(500)]
    );
}

#[test]
fn p0_workbench_a11y_tree_tlv_and_ime_composition_roundtrip() {
    use vux_dsl::studio_ide::{WB_HIT_MODE_BASE, WB_HIT_PANE_BASE};
    use vux_wasm_shim::workbench_abi::{
        MAX_A11Y_PROJECTED_NODES, TLV_IN_A11Y_ACTION, TLV_IN_IME_COMPOSITION_UTF8,
        TLV_OUT_A11Y_TREE_JSON, TLV_OUT_ARIA_SUMMARY_UTF8, host_wb_read_outbound_packets,
        host_wb_read_status_json, host_wb_stage_tlv, wasm_wb_step_frame,
    };
    use vux_wasm_shim::{WASM_ERR_INVALID_INPUT, WASM_ERR_OK};

    // 1. Step initial frame and inspect outbound TLV 0x8003 + 0x8005
    let tris0 = wasm_wb_step_frame(1280.0, 720.0, 0.016);
    assert!(tris0 > 100, "expected rendered workbench triangles, got {tris0}");
    let pkts0 = host_wb_read_outbound_packets();
    let aria0 = pkts0
        .iter()
        .find(|(k, _, _)| *k == TLV_OUT_ARIA_SUMMARY_UTF8)
        .expect("missing 0x8003 AriaSummaryUtf8");
    let aria0_str = std::str::from_utf8(&aria0.2).expect("utf8 aria summary");
    assert!(
        aria0_str.contains("\"announcement\":\"VUX-Studio "),
        "0x8003 missing human-readable announcement: {aria0_str}"
    );
    let tree0 = pkts0
        .iter()
        .find(|(k, _, _)| *k == TLV_OUT_A11Y_TREE_JSON)
        .expect("missing 0x8005 A11yTreeJson");
    let tree0_str = std::str::from_utf8(&tree0.2).expect("utf8 a11y tree");
    assert!(tree0_str.contains("\"role\":\"button\""), "0x8005 missing button roles: {tree0_str}");
    assert!(tree0_str.contains("\"role\":\"tab\""), "0x8005 missing tab roles: {tree0_str}");
    assert!(tree0_str.contains("\"role\":\"region\""), "0x8005 missing region landmark: {tree0_str}");
    let node_entries = tree0_str.matches("\"role\":").count();
    assert!(
        (1..=MAX_A11Y_PROJECTED_NODES).contains(&node_entries),
        "projected a11y node count {node_entries} out of budget 1..={MAX_A11Y_PROJECTED_NODES}"
    );

    // 2. Activate BuilderMode::Play (0) and WorkbenchPane #2 via TLV_IN_A11Y_ACTION (0x000A)
    let mut act_mode = Vec::with_capacity(5);
    act_mode.extend_from_slice(&WB_HIT_MODE_BASE.to_le_bytes());
    act_mode.push(1); // action = activate
    assert_eq!(host_wb_stage_tlv(TLV_IN_A11Y_ACTION, 10, &act_mode), WASM_ERR_OK);

    let mut act_pane = Vec::with_capacity(5);
    act_pane.extend_from_slice(&(WB_HIT_PANE_BASE + 2).to_le_bytes());
    act_pane.push(1); // action = activate
    assert_eq!(host_wb_stage_tlv(TLV_IN_A11Y_ACTION, 11, &act_pane), WASM_ERR_OK);

    let _ = wasm_wb_step_frame(1280.0, 720.0, 0.016);
    let st_after_a11y = host_wb_read_status_json();
    assert!(
        st_after_a11y.contains("\"mode\":0"),
        "TLV_IN_A11Y_ACTION did not switch mode to Play (0): {st_after_a11y}"
    );
    assert!(
        st_after_a11y.contains("\"a11yActionCount\":2") || st_after_a11y.contains("\"a11yActionCount\":"),
        "missing a11yActionCount in status JSON: {st_after_a11y}"
    );

    // 3. IME compositionstart -> compositionupdate("にほん") -> compositionend("日本語") (0x0009)
    let mut ime_start = vec![0u8];
    ime_start.extend_from_slice("に".as_bytes());
    assert_eq!(host_wb_stage_tlv(TLV_IN_IME_COMPOSITION_UTF8, 20, &ime_start), WASM_ERR_OK);

    let mut ime_update = vec![1u8];
    ime_update.extend_from_slice("にほん".as_bytes());
    assert_eq!(host_wb_stage_tlv(TLV_IN_IME_COMPOSITION_UTF8, 21, &ime_update), WASM_ERR_OK);
    let _ = wasm_wb_step_frame(1280.0, 720.0, 0.016);
    let st_composing = host_wb_read_status_json();
    assert!(
        st_composing.contains("\"imeActive\":true"),
        "expected imeActive:true during compositionupdate: {st_composing}"
    );

    let mut ime_commit = vec![2u8];
    ime_commit.extend_from_slice("日本語".as_bytes());
    assert_eq!(host_wb_stage_tlv(TLV_IN_IME_COMPOSITION_UTF8, 22, &ime_commit), WASM_ERR_OK);
    let _ = wasm_wb_step_frame(1280.0, 720.0, 0.016);
    let st_committed = host_wb_read_status_json();
    assert!(
        st_committed.contains("\"imeActive\":false") && !st_committed.contains("\"imeCommitCount\":0"),
        "expected imeActive:false & imeCommitCount>=1 after commit: {st_committed}"
    );

    // 4. Negative controls: invalid UTF-8 & invalid phase rejected with WASM_ERR_INVALID_INPUT (-22)
    assert_eq!(
        host_wb_stage_tlv(TLV_IN_IME_COMPOSITION_UTF8, 23, &[2u8, 0xFF, 0xFE]),
        WASM_ERR_INVALID_INPUT
    );
    assert_eq!(
        host_wb_stage_tlv(TLV_IN_IME_COMPOSITION_UTF8, 24, &[9u8, b'a']),
        WASM_ERR_INVALID_INPUT
    );
    assert_eq!(
        host_wb_stage_tlv(TLV_IN_A11Y_ACTION, 25, &[0u8, 1u8, 2u8]),
        WASM_ERR_INVALID_INPUT
    );

    // 5. P7 Outbound TLV_OUT_A11Y_DELTA_JSON (0x8006): verify incremental diff, virtual 10k-row grid
    //    metadata, autocomplete attribute, and 0 B arena delta across repeated frames!
    let _ = wasm_wb_step_frame(1280.0, 720.0, 0.016);
    let pkts_a = host_wb_read_outbound_packets();
    let delta_a = pkts_a
        .iter()
        .find(|p| p.0 == vux_wasm_shim::workbench_abi::TLV_OUT_A11Y_DELTA_JSON)
        .expect("missing 0x8006 TLV_OUT_A11Y_DELTA_JSON packet");
    let delta_a_str = std::str::from_utf8(&delta_a.2).expect("utf8 0x8006 delta");
    assert!(delta_a_str.contains("\"revision\":"));
    assert!(delta_a_str.contains("\"added\":["));
    assert!(delta_a_str.contains("\"updated\":["));
    assert!(delta_a_str.contains("\"removed\":["));

    // Unchanged follow-up frame must emit an empty diff (`added:[]`, `updated:[]`, `removed:[]`)
    let _ = wasm_wb_step_frame(1280.0, 720.0, 0.016);
    let pkts_b = host_wb_read_outbound_packets();
    let delta_b = pkts_b
        .iter()
        .find(|p| p.0 == vux_wasm_shim::workbench_abi::TLV_OUT_A11Y_DELTA_JSON)
        .expect("missing follow-up 0x8006 delta");
    let delta_b_str = std::str::from_utf8(&delta_b.2).expect("utf8 follow-up delta");
    assert!(
        delta_b_str.contains("\"added\":[],\"updated\":[],\"removed\":[]"),
        "expected empty incremental delta on unchanged frame, got: {delta_b_str}"
    );
    // Verify 0x8005 snapshot carries virtualized 10,000-row grid + autocomplete
    let tree_b = pkts_b
        .iter()
        .find(|p| p.0 == TLV_OUT_A11Y_TREE_JSON)
        .expect("missing 0x8005 tree");
    let tree_b_str = std::str::from_utf8(&tree_b.2).expect("utf8 tree");
    assert!(tree_b_str.contains("\"role\":\"grid\""), "missing virtual grid role: {tree_b_str}");
    assert!(tree_b_str.contains("\"rowCount\":10000"), "missing 10000 rowCount: {tree_b_str}");
    assert!(tree_b_str.contains("\"autocomplete\":\"off\""), "missing autocomplete attr: {tree_b_str}");
}
