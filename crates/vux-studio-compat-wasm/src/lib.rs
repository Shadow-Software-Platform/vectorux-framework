//! Module B (`CompatMode` `std` `wasm32` WebWorker, `<= 128 MiB`) (`VUX-SPEC-12` Phase `P3.2`).
//!
//! Architectural guarantees:
//! - `#![deny(unsafe_code)]`, **ZERO `unsafe {}` blocks** (only `#[unsafe(no_mangle)]` C ABI exports).
//! - Wraps `vux-studio-core::process_compat_delta_json` to validate, migrate (`v1 -> v2`),
//!   sanitize (`R-09`), and project `VuxScreenGraph` + `ScreenAriaTree` deltas into Module A's
//!   `0`-import `INBOUND_EVENT_RING` (`0x0007`).

#![deny(unsafe_code)]

use core::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use vux_studio_core::{CompatDeltaStatus, process_compat_delta_json};

/// Module B hard memory ceiling (`128 MiB` per `VUX-SPEC-12` P3).
pub const MODULE_B_MEMORY_BUDGET_BYTES: u32 = 128 * 1024 * 1024;
/// Input/output staging buffer capacity (`256 KiB`).
pub const COMPAT_BUF_CAP: usize = 256 * 1024;

static COMPAT_IN_BUF: [AtomicU8; COMPAT_BUF_CAP] = [const { AtomicU8::new(0) }; COMPAT_BUF_CAP];
static COMPAT_OUT_BUF: [AtomicU8; COMPAT_BUF_CAP] = [const { AtomicU8::new(0) }; COMPAT_BUF_CAP];
static COMPAT_OUT_LEN: AtomicU32 = AtomicU32::new(0);

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_compat_in_ptr() -> *const AtomicU8 {
    COMPAT_IN_BUF.as_ptr()
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_compat_in_cap() -> u32 {
    COMPAT_BUF_CAP as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_compat_out_ptr() -> *const AtomicU8 {
    COMPAT_OUT_BUF.as_ptr()
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_compat_out_len() -> u32 {
    COMPAT_OUT_LEN.load(Ordering::Relaxed)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_compat_memory_budget_bytes() -> u32 {
    MODULE_B_MEMORY_BUDGET_BYTES
}

/// Processes a JSON compat request in `COMPAT_IN_BUF[0..in_len]`, writes the deterministic
/// JSON response into `COMPAT_OUT_BUF`, and returns `0` on `Ok` or `-22` on rejection.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_compat_process_delta(in_len: u32) -> i32 {
    let n = (in_len as usize).min(COMPAT_BUF_CAP);
    let mut raw = Vec::with_capacity(n);
    for slot in &COMPAT_IN_BUF[..n] {
        raw.push(slot.load(Ordering::Relaxed));
    }
    let resp = process_compat_delta_json(&raw);
    let ok = resp.status == CompatDeltaStatus::Ok;
    let out_bytes = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{\"status\":\"rejected\"}".to_vec());
    let wn = out_bytes.len().min(COMPAT_BUF_CAP);
    for (slot, &b) in COMPAT_OUT_BUF[..wn].iter().zip(out_bytes[..wn].iter()) {
        slot.store(b, Ordering::Relaxed);
    }
    COMPAT_OUT_LEN.store(wn as u32, Ordering::Relaxed);
    if ok { 0 } else { -22 }
}
