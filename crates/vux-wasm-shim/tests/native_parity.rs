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
