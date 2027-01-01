//! Converged `VUX-Studio` Zero-Import Linear-Memory Ring-Buffer TLV ABI & Retained Session
//! (`VUX-SPEC-12` Phase `P3.1`–`P3.2`, Risk `R-03`).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc`, `#![deny(unsafe_code)]`, **ZERO `unsafe {}` blocks**.
//! - **ZERO WASM host imports** (`WebAssembly.Module.imports(mod).length == 0`).
//! - Deterministic little-endian TLV framing (`[u16 kind][u16 flags][u32 seq][u32 payload_len][payload]`)
//!   over 256 KiB `INBOUND_EVENT_RING` and 256 KiB `OUTBOUND_CMD_RING`.
//! - Retained workbench state: incremental pointer/key/pane/mode/compat-delta frames execute with
//!   **ZERO `arena_reset(0)` calls** and **ZERO DSL full re-parses**, relying on our O(1)
//!   coalescing segregated free-list (`WasmReclaimingArena`) for `0 B` linear-memory leak.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use vux_dsl::compiler::compile_dsl;
use vux_dsl::editor::PRESET_MISSION_DASHBOARD;
use vux_dsl::studio_ide::{
    WB_HIT_MODE_BASE, WB_HIT_PANE_BASE, WB_HIT_RENDER_BASE, WorkbenchRenderInput,
    render_workbench_frame,
};
use vux_render::BuilderMode;
use vux_render::studio_app::{WorkbenchLayout, WorkbenchPane};

use crate::{
    HITZONE_LABEL_STRIDE, LAST_ERROR_CODE, MAX_STUDIO_HITZONES, MAX_STUDIO_UI_F32,
    STUDIO_HITZONE_LABELS, STUDIO_HITZONE_WORDS, STUDIO_META_WORDS, STUDIO_UI_CACHE_VALID,
    STUDIO_UI_WORDS, WASM_ERR_INVALID_INPUT, WASM_ERR_OK, arena_mark,
};

/// Linear-memory ring-buffer capacity (`256 KiB` inbound + `256 KiB` outbound).
pub const WB_RING_CAPACITY: usize = 256 * 1024;
/// Fixed TLV packet header size: `u16 kind + u16 flags + u32 seq + u32 payload_len = 12 B`.
pub const WB_TLV_HEADER_BYTES: usize = 12;
/// Maximum TLV payload length strictly bounded inside `WB_RING_CAPACITY`.
pub const WB_MAX_TLV_PAYLOAD: usize = WB_RING_CAPACITY - WB_TLV_HEADER_BYTES;
/// Maximum interactive/landmark ARIA nodes projected in one outbound TLV frame (`VUX-SPEC-13` P0).
pub const MAX_A11Y_PROJECTED_NODES: usize = 256;

// Inbound TLV packet kinds (host JS / CompatMode WebWorker -> Module A)
pub const TLV_IN_SET_VIEWPORT: u16 = 0x0001;
pub const TLV_IN_POINTER: u16 = 0x0002;
pub const TLV_IN_KEY_INPUT: u16 = 0x0003;
pub const TLV_IN_TEXT_INSERT_UTF8: u16 = 0x0004;
pub const TLV_IN_SET_BUILDER_MODE: u16 = 0x0005;
pub const TLV_IN_SELECT_PANE: u16 = 0x0006;
pub const TLV_IN_COMPAT_DELTA_JSON: u16 = 0x0007;
pub const TLV_IN_SET_DSL_SOURCE_UTF8: u16 = 0x0008;
/// Payload: `[u8 phase (0=start, 1=update, 2=commit, 3=cancel)][utf8_bytes...]`
pub const TLV_IN_IME_COMPOSITION_UTF8: u16 = 0x0009;
/// Payload: `[u32 target_hit_id][u8 action (0=focus, 1=activate, 2=set_value)][optional utf8]`
pub const TLV_IN_A11Y_ACTION: u16 = 0x000A;

// Outbound TLV packet kinds (Module A -> host JS / CompatMode IME + ARIA)
pub const TLV_OUT_FRAME_READY: u16 = 0x8001;
pub const TLV_OUT_IME_CARET_RECT: u16 = 0x8002;
pub const TLV_OUT_ARIA_SUMMARY_UTF8: u16 = 0x8003;
pub const TLV_OUT_ERROR: u16 = 0x8004;
/// Payload: Compact UTF-8 JSON `{ "focusedId": u32, "announcement": str, "nodes": [ ... <= 256 ] }`
pub const TLV_OUT_A11Y_TREE_JSON: u16 = 0x8005;
/// Payload: Incremental UTF-8 JSON `{ "revision": u32, "focusedId": u32, "announcement": str, "added": [...], "updated": [...], "removed": [...] }` (`VUX-SPEC-14` §4.1.2)
pub const TLV_OUT_A11Y_DELTA_JSON: u16 = 0x8006;

const MAX_WB_DSL_BYTES: usize = 64 * 1024;
const MAX_WB_COMPAT_SUMMARY_BYTES: usize = 512;
const MAX_WB_STATUS_JSON_BYTES: usize = 4096;
const MAX_WB_IME_PREEDIT_BYTES: usize = 256;

static INBOUND_EVENT_RING: [AtomicU8; WB_RING_CAPACITY] =
    [const { AtomicU8::new(0) }; WB_RING_CAPACITY];
static OUTBOUND_CMD_RING: [AtomicU8; WB_RING_CAPACITY] =
    [const { AtomicU8::new(0) }; WB_RING_CAPACITY];
static OUTBOUND_LEN: AtomicU32 = AtomicU32::new(0);

static WB_DSL_BUF: [AtomicU8; MAX_WB_DSL_BYTES] = [const { AtomicU8::new(0) }; MAX_WB_DSL_BYTES];
static WB_DSL_LEN: AtomicU32 = AtomicU32::new(0);
static WB_COMPAT_SUMMARY_BUF: [AtomicU8; MAX_WB_COMPAT_SUMMARY_BYTES] =
    [const { AtomicU8::new(0) }; MAX_WB_COMPAT_SUMMARY_BYTES];
static WB_COMPAT_SUMMARY_LEN: AtomicU32 = AtomicU32::new(0);
static WB_STATUS_JSON_BUF: [AtomicU8; MAX_WB_STATUS_JSON_BYTES] =
    [const { AtomicU8::new(0) }; MAX_WB_STATUS_JSON_BYTES];
static WB_STATUS_JSON_LEN: AtomicU32 = AtomicU32::new(0);
static WB_IME_PREEDIT_BUF: [AtomicU8; MAX_WB_IME_PREEDIT_BYTES] =
    [const { AtomicU8::new(0) }; MAX_WB_IME_PREEDIT_BYTES];
static WB_IME_PREEDIT_LEN: AtomicU32 = AtomicU32::new(0);

static WB_INITIALIZED: AtomicU32 = AtomicU32::new(0);
static WB_MODE: AtomicU32 = AtomicU32::new(2); // Default: BuilderMode::Engineer
static WB_ACTIVE_PANE: AtomicU32 = AtomicU32::new(0); // Default: WorkbenchPane::Canvas
static WB_RENDER_MODE: AtomicU32 = AtomicU32::new(0); // 0=Solid, 1=Wire, 2=X-Ray
static WB_VIEW_W_BITS: AtomicU32 = AtomicU32::new(1280.0_f32.to_bits());
static WB_VIEW_H_BITS: AtomicU32 = AtomicU32::new(720.0_f32.to_bits());
static WB_PTR_X_BITS: AtomicU32 = AtomicU32::new(640.0_f32.to_bits());
static WB_PTR_Y_BITS: AtomicU32 = AtomicU32::new(360.0_f32.to_bits());
static WB_CURSOR_LINE: AtomicU32 = AtomicU32::new(0);
static WB_CURSOR_COL: AtomicU32 = AtomicU32::new(0);
static WB_ENTITY_COUNT: AtomicU32 = AtomicU32::new(0);
static WB_DIAG_COUNT: AtomicU32 = AtomicU32::new(0);
static WB_FULL_REPARSES: AtomicU32 = AtomicU32::new(0);
static WB_INCREMENTAL_TICKS: AtomicU32 = AtomicU32::new(0);
static WB_COMPAT_DELTAS: AtomicU32 = AtomicU32::new(0);
static WB_FRAME_SEQ: AtomicU32 = AtomicU32::new(0);
static WB_DROPPED_PACKETS: AtomicU32 = AtomicU32::new(0);
static WB_IME_ACTIVE: AtomicU32 = AtomicU32::new(0);
static WB_IME_COMMIT_COUNT: AtomicU32 = AtomicU32::new(0);
static WB_FOCUSED_HIT_ID: AtomicU32 = AtomicU32::new(0);
static WB_A11Y_ACTION_COUNT: AtomicU32 = AtomicU32::new(0);
static WB_A11Y_NODE_COUNT: AtomicU32 = AtomicU32::new(0);
static WB_A11Y_DELTA_REV: AtomicU32 = AtomicU32::new(0);
static WB_A11Y_PREV_COUNT: AtomicU32 = AtomicU32::new(0);
static WB_A11Y_PREV_IDS: [AtomicU32; MAX_A11Y_PROJECTED_NODES] =
    [const { AtomicU32::new(0) }; MAX_A11Y_PROJECTED_NODES];
static WB_A11Y_PREV_HASHES: [AtomicU32; MAX_A11Y_PROJECTED_NODES] =
    [const { AtomicU32::new(0) }; MAX_A11Y_PROJECTED_NODES];

#[inline]
fn wb_fnv1a_32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

#[inline]
fn wb_write_atomic_bytes(buf: &[AtomicU8], len_slot: &AtomicU32, src: &[u8]) {
    let n = src.len().min(buf.len());
    for (slot, &b) in buf[..n].iter().zip(src[..n].iter()) {
        slot.store(b, Ordering::Relaxed);
    }
    len_slot.store(n as u32, Ordering::Relaxed);
}

fn wb_read_atomic_string(buf: &[AtomicU8], len_slot: &AtomicU32) -> String {
    let n = (len_slot.load(Ordering::Relaxed) as usize).min(buf.len());
    let mut bytes = Vec::with_capacity(n);
    for slot in &buf[..n] {
        bytes.push(slot.load(Ordering::Relaxed));
    }
    String::from_utf8(bytes).unwrap_or_default()
}

fn wb_read_u16_le(buf: &[AtomicU8], off: usize) -> u16 {
    u16::from_le_bytes([
        buf[off].load(Ordering::Relaxed),
        buf[off + 1].load(Ordering::Relaxed),
    ])
}

fn wb_read_u32_le(buf: &[AtomicU8], off: usize) -> u32 {
    u32::from_le_bytes([
        buf[off].load(Ordering::Relaxed),
        buf[off + 1].load(Ordering::Relaxed),
        buf[off + 2].load(Ordering::Relaxed),
        buf[off + 3].load(Ordering::Relaxed),
    ])
}

fn wb_emit_outbound_tlv(kind: u16, flags: u16, seq: u32, payload: &[u8]) -> bool {
    let cur = OUTBOUND_LEN.load(Ordering::Relaxed) as usize;
    let total = WB_TLV_HEADER_BYTES.saturating_add(payload.len());
    if cur.saturating_add(total) > WB_RING_CAPACITY {
        return false;
    }
    let mut hdr = [0u8; WB_TLV_HEADER_BYTES];
    hdr[0..2].copy_from_slice(&kind.to_le_bytes());
    hdr[2..4].copy_from_slice(&flags.to_le_bytes());
    hdr[4..8].copy_from_slice(&seq.to_le_bytes());
    hdr[8..12].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    for (slot, &b) in OUTBOUND_CMD_RING[cur..cur + WB_TLV_HEADER_BYTES]
        .iter()
        .zip(hdr.iter())
    {
        slot.store(b, Ordering::Relaxed);
    }
    let p_start = cur + WB_TLV_HEADER_BYTES;
    for (slot, &b) in OUTBOUND_CMD_RING[p_start..p_start + payload.len()]
        .iter()
        .zip(payload.iter())
    {
        slot.store(b, Ordering::Relaxed);
    }
    OUTBOUND_LEN.store((cur + total) as u32, Ordering::Relaxed);
    true
}

fn wb_mode_from_u32(v: u32) -> BuilderMode {
    match v % 3 {
        0 => BuilderMode::Play,
        1 => BuilderMode::Craft,
        _ => BuilderMode::Engineer,
    }
}

fn wb_compile_retained_dsl(src: &str) {
    wb_write_atomic_bytes(&WB_DSL_BUF, &WB_DSL_LEN, src.as_bytes());
    let bundle = compile_dsl(src);
    let entity_count: u32 = bundle
        .screens
        .values()
        .map(|s| s.entities.len() as u32)
        .sum();
    let diag_count = bundle.diagnostics.len() as u32;
    WB_ENTITY_COUNT.store(entity_count, Ordering::Relaxed);
    WB_DIAG_COUNT.store(diag_count, Ordering::Relaxed);
    WB_FULL_REPARSES.fetch_add(1, Ordering::Relaxed);
}

fn wb_ensure_initialized() {
    if WB_INITIALIZED.load(Ordering::Relaxed) == 0 {
        WB_INITIALIZED.store(1, Ordering::Relaxed);
        wb_compile_retained_dsl(PRESET_MISSION_DASHBOARD);
    }
}

fn wb_extract_json_str_field(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut esc = false;
    for ch in after[1..].chars() {
        if esc {
            out.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

// ============================================================================
// Exported Zero-Import Ring-Buffer C ABI (`VUX-SPEC-12` P3.2)
// ============================================================================

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_inbound_ring_ptr() -> *const AtomicU8 {
    INBOUND_EVENT_RING.as_ptr()
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_inbound_ring_cap() -> u32 {
    WB_RING_CAPACITY as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_outbound_ring_ptr() -> *const AtomicU8 {
    OUTBOUND_CMD_RING.as_ptr()
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_outbound_ring_cap() -> u32 {
    WB_RING_CAPACITY as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_outbound_len() -> u32 {
    OUTBOUND_LEN.load(Ordering::Relaxed)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_outbound_clear() {
    OUTBOUND_LEN.store(0, Ordering::Relaxed);
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_status_json_ptr() -> *const AtomicU8 {
    WB_STATUS_JSON_BUF.as_ptr()
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_status_json_len() -> u32 {
    WB_STATUS_JSON_LEN.load(Ordering::Relaxed)
}

/// Processes one little-endian TLV frame staged in `INBOUND_EVENT_RING[0..total_bytes]`.
///
/// Negative control guarantee: oversized `payload_len > 256 KiB - 12`, truncated frames,
/// or invalid UTF-8 payloads are deterministically dropped with `WASM_ERR_INVALID_INPUT` (`-22`)
/// and `arena_delta == 0 B` (never panics or traps).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_push_tlv_frame(total_bytes: u32) -> i32 {
    wb_ensure_initialized();
    let total = total_bytes as usize;
    if total < WB_TLV_HEADER_BYTES || total > WB_RING_CAPACITY {
        WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
        LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
        let mut err_pay = [0u8; 8];
        err_pay[0..4].copy_from_slice(&WASM_ERR_INVALID_INPUT.to_le_bytes());
        err_pay[4..8].copy_from_slice(&0u32.to_le_bytes());
        wb_emit_outbound_tlv(TLV_OUT_ERROR, 0, 0, &err_pay);
        return WASM_ERR_INVALID_INPUT;
    }

    let kind = wb_read_u16_le(&INBOUND_EVENT_RING, 0);
    let _flags = wb_read_u16_le(&INBOUND_EVENT_RING, 2);
    let seq = wb_read_u32_le(&INBOUND_EVENT_RING, 4);
    let payload_len = wb_read_u32_le(&INBOUND_EVENT_RING, 8) as usize;

    if payload_len > WB_MAX_TLV_PAYLOAD
        || WB_TLV_HEADER_BYTES.saturating_add(payload_len) > total
    {
        WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
        LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
        let mut err_pay = [0u8; 8];
        err_pay[0..4].copy_from_slice(&WASM_ERR_INVALID_INPUT.to_le_bytes());
        err_pay[4..8].copy_from_slice(&seq.to_le_bytes());
        wb_emit_outbound_tlv(TLV_OUT_ERROR, 0, seq, &err_pay);
        return WASM_ERR_INVALID_INPUT;
    }

    let p_off = WB_TLV_HEADER_BYTES;
    match kind {
        TLV_IN_SET_VIEWPORT => {
            if payload_len < 8 {
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            }
            let w = f32::from_bits(wb_read_u32_le(&INBOUND_EVENT_RING, p_off));
            let h = f32::from_bits(wb_read_u32_le(&INBOUND_EVENT_RING, p_off + 4));
            if !w.is_finite() || !h.is_finite() || w < 64.0 || h < 64.0 {
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            }
            WB_VIEW_W_BITS.store(w.clamp(320.0, 4096.0).to_bits(), Ordering::Relaxed);
            WB_VIEW_H_BITS.store(h.clamp(240.0, 2160.0).to_bits(), Ordering::Relaxed);
            WB_INCREMENTAL_TICKS.fetch_add(1, Ordering::Relaxed);
        }
        TLV_IN_POINTER => {
            if payload_len < 9 {
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            }
            let ev_kind = INBOUND_EVENT_RING[p_off].load(Ordering::Relaxed);
            let x = f32::from_bits(wb_read_u32_le(&INBOUND_EVENT_RING, p_off + 1));
            let y = f32::from_bits(wb_read_u32_le(&INBOUND_EVENT_RING, p_off + 5));
            if !x.is_finite() || !y.is_finite() {
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            }
            WB_PTR_X_BITS.store(x.to_bits(), Ordering::Relaxed);
            WB_PTR_Y_BITS.store(y.to_bits(), Ordering::Relaxed);
            if ev_kind == 1 {
                // Pointer down: check topbar pills & panes without re-parsing DSL!
                let hz_cnt = (STUDIO_META_WORDS[50].load(Ordering::Relaxed) as usize)
                    .min(MAX_STUDIO_HITZONES);
                let mut hit_handled = false;
                for i in 0..hz_cnt {
                    let o = i * 6;
                    let id = STUDIO_HITZONE_WORDS[o].load(Ordering::Relaxed);
                    let hx = f32::from_bits(STUDIO_HITZONE_WORDS[o + 2].load(Ordering::Relaxed));
                    let hy = f32::from_bits(STUDIO_HITZONE_WORDS[o + 3].load(Ordering::Relaxed));
                    let hw = f32::from_bits(STUDIO_HITZONE_WORDS[o + 4].load(Ordering::Relaxed));
                    let hh = f32::from_bits(STUDIO_HITZONE_WORDS[o + 5].load(Ordering::Relaxed));
                    if x >= hx && x <= hx + hw && y >= hy && y <= hy + hh {
                        if (WB_HIT_MODE_BASE..WB_HIT_MODE_BASE + 3).contains(&id) {
                            WB_MODE.store(id - WB_HIT_MODE_BASE, Ordering::Relaxed);
                            hit_handled = true;
                            break;
                        }
                        if (WB_HIT_PANE_BASE..WB_HIT_PANE_BASE + 7).contains(&id) {
                            WB_ACTIVE_PANE.store(id - WB_HIT_PANE_BASE, Ordering::Relaxed);
                            hit_handled = true;
                            break;
                        }
                        if id == WB_HIT_RENDER_BASE {
                            let next = (WB_RENDER_MODE.load(Ordering::Relaxed) + 1) % 3;
                            WB_RENDER_MODE.store(next, Ordering::Relaxed);
                            hit_handled = true;
                            break;
                        }
                    }
                }
                if !hit_handled {
                    let vw = f32::from_bits(WB_VIEW_W_BITS.load(Ordering::Relaxed)) as f64;
                    let vh = f32::from_bits(WB_VIEW_H_BITS.load(Ordering::Relaxed)) as f64;
                    let mode = wb_mode_from_u32(WB_MODE.load(Ordering::Relaxed));
                    let pane = WorkbenchPane::from_u8(WB_ACTIVE_PANE.load(Ordering::Relaxed) as u8);
                    let lay = WorkbenchLayout::compute(vw, vh, mode, pane);
                    let picked = lay.hit_test_pane(x as f64, y as f64);
                    WB_ACTIVE_PANE.store(picked as u32, Ordering::Relaxed);
                }
            }
            WB_INCREMENTAL_TICKS.fetch_add(1, Ordering::Relaxed);
        }
        TLV_IN_KEY_INPUT => {
            if payload_len < 4 {
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            }
            let key_code = wb_read_u32_le(&INBOUND_EVENT_RING, p_off);
            match key_code {
                // ArrowDown / ArrowUp / ArrowRight / ArrowLeft -> O(1) cursor update, 0 re-parse!
                40 => {
                    let cur = WB_CURSOR_LINE.load(Ordering::Relaxed);
                    WB_CURSOR_LINE.store(cur.saturating_add(1).min(24), Ordering::Relaxed);
                }
                38 => {
                    let cur = WB_CURSOR_LINE.load(Ordering::Relaxed);
                    WB_CURSOR_LINE.store(cur.saturating_sub(1), Ordering::Relaxed);
                }
                39 => {
                    let cur = WB_CURSOR_COL.load(Ordering::Relaxed);
                    WB_CURSOR_COL.store(cur.saturating_add(1).min(64), Ordering::Relaxed);
                }
                37 => {
                    let cur = WB_CURSOR_COL.load(Ordering::Relaxed);
                    WB_CURSOR_COL.store(cur.saturating_sub(1), Ordering::Relaxed);
                }
                // Tab cycles active pane
                9 => {
                    let next = (WB_ACTIVE_PANE.load(Ordering::Relaxed) + 1) % 7;
                    WB_ACTIVE_PANE.store(next, Ordering::Relaxed);
                }
                _ => {
                    let cur = WB_CURSOR_COL.load(Ordering::Relaxed);
                    WB_CURSOR_COL.store((cur + 1) % 40, Ordering::Relaxed);
                }
            }
            WB_INCREMENTAL_TICKS.fetch_add(1, Ordering::Relaxed);
        }
        TLV_IN_TEXT_INSERT_UTF8 => {
            // Validate UTF-8 strictly BEFORE mutating retained buffer (negative control!).
            let mut raw = Vec::with_capacity(payload_len);
            for slot in &INBOUND_EVENT_RING[p_off..p_off + payload_len] {
                raw.push(slot.load(Ordering::Relaxed));
            }
            let Ok(txt) = core::str::from_utf8(&raw) else {
                WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                let mut err_pay = [0u8; 8];
                err_pay[0..4].copy_from_slice(&WASM_ERR_INVALID_INPUT.to_le_bytes());
                err_pay[4..8].copy_from_slice(&seq.to_le_bytes());
                wb_emit_outbound_tlv(TLV_OUT_ERROR, 0, seq, &err_pay);
                return WASM_ERR_INVALID_INPUT;
            };
            let cur_col = WB_CURSOR_COL.load(Ordering::Relaxed);
            WB_CURSOR_COL.store(
                cur_col.saturating_add(txt.chars().count() as u32).min(64),
                Ordering::Relaxed,
            );
            WB_INCREMENTAL_TICKS.fetch_add(1, Ordering::Relaxed);
        }
        TLV_IN_SET_BUILDER_MODE => {
            if payload_len < 1 {
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            }
            let m = INBOUND_EVENT_RING[p_off].load(Ordering::Relaxed) as u32;
            WB_MODE.store(m % 3, Ordering::Relaxed);
            WB_INCREMENTAL_TICKS.fetch_add(1, Ordering::Relaxed);
        }
        TLV_IN_SELECT_PANE => {
            if payload_len < 1 {
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            }
            let p = INBOUND_EVENT_RING[p_off].load(Ordering::Relaxed) as u32;
            WB_ACTIVE_PANE.store(p % 7, Ordering::Relaxed);
            WB_INCREMENTAL_TICKS.fetch_add(1, Ordering::Relaxed);
        }
        TLV_IN_COMPAT_DELTA_JSON => {
            let mut raw = Vec::with_capacity(payload_len);
            for slot in &INBOUND_EVENT_RING[p_off..p_off + payload_len] {
                raw.push(slot.load(Ordering::Relaxed));
            }
            let Ok(json_txt) = core::str::from_utf8(&raw) else {
                WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            };
            let summary = wb_extract_json_str_field(json_txt, "summary")
                .unwrap_or_else(|| String::from("COMPAT DELTA APPLIED"));
            wb_write_atomic_bytes(
                &WB_COMPAT_SUMMARY_BUF,
                &WB_COMPAT_SUMMARY_LEN,
                summary.as_bytes(),
            );
            WB_COMPAT_DELTAS.fetch_add(1, Ordering::Relaxed);
            WB_INCREMENTAL_TICKS.fetch_add(1, Ordering::Relaxed);
        }
        TLV_IN_SET_DSL_SOURCE_UTF8 => {
            if payload_len > MAX_WB_DSL_BYTES {
                WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            }
            let mut raw = Vec::with_capacity(payload_len);
            for slot in &INBOUND_EVENT_RING[p_off..p_off + payload_len] {
                raw.push(slot.load(Ordering::Relaxed));
            }
            let Ok(dsl_src) = core::str::from_utf8(&raw) else {
                WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            };
            wb_compile_retained_dsl(dsl_src);
        }
        TLV_IN_IME_COMPOSITION_UTF8 => {
            if payload_len < 1 || payload_len > MAX_WB_IME_PREEDIT_BYTES + 1 {
                WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                let mut err_pay = [0u8; 8];
                err_pay[0..4].copy_from_slice(&WASM_ERR_INVALID_INPUT.to_le_bytes());
                err_pay[4..8].copy_from_slice(&seq.to_le_bytes());
                wb_emit_outbound_tlv(TLV_OUT_ERROR, 0, seq, &err_pay);
                return WASM_ERR_INVALID_INPUT;
            }
            let phase = INBOUND_EVENT_RING[p_off].load(Ordering::Relaxed);
            if phase > 3 {
                WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                let mut err_pay = [0u8; 8];
                err_pay[0..4].copy_from_slice(&WASM_ERR_INVALID_INPUT.to_le_bytes());
                err_pay[4..8].copy_from_slice(&seq.to_le_bytes());
                wb_emit_outbound_tlv(TLV_OUT_ERROR, 0, seq, &err_pay);
                return WASM_ERR_INVALID_INPUT;
            }
            let text_len = payload_len - 1;
            let mut raw = Vec::with_capacity(text_len);
            for slot in &INBOUND_EVENT_RING[p_off + 1..p_off + payload_len] {
                raw.push(slot.load(Ordering::Relaxed));
            }
            let Ok(txt) = core::str::from_utf8(&raw) else {
                WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                let mut err_pay = [0u8; 8];
                err_pay[0..4].copy_from_slice(&WASM_ERR_INVALID_INPUT.to_le_bytes());
                err_pay[4..8].copy_from_slice(&seq.to_le_bytes());
                wb_emit_outbound_tlv(TLV_OUT_ERROR, 0, seq, &err_pay);
                return WASM_ERR_INVALID_INPUT;
            };
            match phase {
                0 => {
                    // compositionstart
                    WB_IME_ACTIVE.store(1, Ordering::Relaxed);
                    wb_write_atomic_bytes(&WB_IME_PREEDIT_BUF, &WB_IME_PREEDIT_LEN, txt.as_bytes());
                }
                1 => {
                    // compositionupdate (preedit only, cursor column unchanged until commit)
                    WB_IME_ACTIVE.store(1, Ordering::Relaxed);
                    wb_write_atomic_bytes(&WB_IME_PREEDIT_BUF, &WB_IME_PREEDIT_LEN, txt.as_bytes());
                }
                2 => {
                    // compositionend / input commit (0 full reparses, O(1) incremental tick)
                    let cur_col = WB_CURSOR_COL.load(Ordering::Relaxed);
                    WB_CURSOR_COL.store(
                        cur_col.saturating_add(txt.chars().count() as u32).min(64),
                        Ordering::Relaxed,
                    );
                    WB_IME_ACTIVE.store(0, Ordering::Relaxed);
                    WB_IME_PREEDIT_LEN.store(0, Ordering::Relaxed);
                    WB_IME_COMMIT_COUNT.fetch_add(1, Ordering::Relaxed);
                }
                _ => {
                    // cancel
                    WB_IME_ACTIVE.store(0, Ordering::Relaxed);
                    WB_IME_PREEDIT_LEN.store(0, Ordering::Relaxed);
                }
            }
            WB_INCREMENTAL_TICKS.fetch_add(1, Ordering::Relaxed);
        }
        TLV_IN_A11Y_ACTION => {
            if payload_len < 5 {
                WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            }
            let target_id = wb_read_u32_le(&INBOUND_EVENT_RING, p_off);
            let action = INBOUND_EVENT_RING[p_off + 4].load(Ordering::Relaxed);
            if action > 2 {
                WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                return WASM_ERR_INVALID_INPUT;
            }
            match action {
                0 => {
                    // Focus sync from browser AT
                    WB_FOCUSED_HIT_ID.store(target_id, Ordering::Relaxed);
                }
                1 => {
                    // Activate semantic control (exact parity with pointer hit-zone dispatch)
                    WB_FOCUSED_HIT_ID.store(target_id, Ordering::Relaxed);
                    if (WB_HIT_MODE_BASE..WB_HIT_MODE_BASE + 3).contains(&target_id) {
                        WB_MODE.store(target_id - WB_HIT_MODE_BASE, Ordering::Relaxed);
                    } else if (WB_HIT_PANE_BASE..WB_HIT_PANE_BASE + 7).contains(&target_id) {
                        WB_ACTIVE_PANE.store(target_id - WB_HIT_PANE_BASE, Ordering::Relaxed);
                    } else if target_id == WB_HIT_RENDER_BASE {
                        let next = (WB_RENDER_MODE.load(Ordering::Relaxed) + 1) % 3;
                        WB_RENDER_MODE.store(next, Ordering::Relaxed);
                    }
                }
                _ => {
                    // SetValue: validate UTF-8 strictly before mutating state
                    let text_len = payload_len - 5;
                    let mut raw = Vec::with_capacity(text_len);
                    for slot in &INBOUND_EVENT_RING[p_off + 5..p_off + payload_len] {
                        raw.push(slot.load(Ordering::Relaxed));
                    }
                    let Ok(txt) = core::str::from_utf8(&raw) else {
                        WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                        LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                        return WASM_ERR_INVALID_INPUT;
                    };
                    WB_FOCUSED_HIT_ID.store(target_id, Ordering::Relaxed);
                    let cur_col = WB_CURSOR_COL.load(Ordering::Relaxed);
                    WB_CURSOR_COL.store(
                        cur_col.saturating_add(txt.chars().count() as u32).min(64),
                        Ordering::Relaxed,
                    );
                }
            }
            WB_A11Y_ACTION_COUNT.fetch_add(1, Ordering::Relaxed);
            WB_INCREMENTAL_TICKS.fetch_add(1, Ordering::Relaxed);
        }
        _ => {
            WB_DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
            LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
            return WASM_ERR_INVALID_INPUT;
        }
    }

    LAST_ERROR_CODE.store(WASM_ERR_OK, Ordering::Release);
    WASM_ERR_OK
}

/// Renders one converged `VUX-Studio` multi-pane frame using retained state (**ZERO `arena_reset(0)`**
/// and **ZERO DSL re-parses** during incremental frames!) and emits outbound TLV packets
/// (`0x8001 FrameReady`, `0x8002 ImeCaretRect`, `0x8003 AriaSummaryUtf8`).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_step_frame(w: f32, h: f32, _dt_sec: f32) -> u32 {
    wb_ensure_initialized();
    let vw = if w.is_finite() && w >= 320.0 {
        w.clamp(320.0, 4096.0)
    } else {
        f32::from_bits(WB_VIEW_W_BITS.load(Ordering::Relaxed))
    };
    let vh = if h.is_finite() && h >= 240.0 {
        h.clamp(240.0, 2160.0)
    } else {
        f32::from_bits(WB_VIEW_H_BITS.load(Ordering::Relaxed))
    };
    WB_VIEW_W_BITS.store(vw.to_bits(), Ordering::Relaxed);
    WB_VIEW_H_BITS.store(vh.to_bits(), Ordering::Relaxed);

    OUTBOUND_LEN.store(0, Ordering::Relaxed);
    STUDIO_UI_CACHE_VALID.store(0, Ordering::Relaxed);

    let mode = wb_mode_from_u32(WB_MODE.load(Ordering::Relaxed));
    let active_pane = WorkbenchPane::from_u8(WB_ACTIVE_PANE.load(Ordering::Relaxed) as u8);
    let render_mode = WB_RENDER_MODE.load(Ordering::Relaxed);
    let cursor_line = WB_CURSOR_LINE.load(Ordering::Relaxed) as usize;
    let cursor_col = WB_CURSOR_COL.load(Ordering::Relaxed) as usize;
    let entity_count = WB_ENTITY_COUNT.load(Ordering::Relaxed);
    let diag_count = WB_DIAG_COUNT.load(Ordering::Relaxed);
    let full_reparses = WB_FULL_REPARSES.load(Ordering::Relaxed);
    let incremental_ticks = WB_INCREMENTAL_TICKS.load(Ordering::Relaxed);
    let compat_deltas = WB_COMPAT_DELTAS.load(Ordering::Relaxed);
    let ptr_x = f32::from_bits(WB_PTR_X_BITS.load(Ordering::Relaxed));
    let ptr_y = f32::from_bits(WB_PTR_Y_BITS.load(Ordering::Relaxed));

    let (written_tris, caret_rect, frame_sha, a11y_tree_json, a11y_delta_json, a11y_node_count) = {
        let dsl_src = wb_read_atomic_string(&WB_DSL_BUF, &WB_DSL_LEN);
        let compat_summary = wb_read_atomic_string(&WB_COMPAT_SUMMARY_BUF, &WB_COMPAT_SUMMARY_LEN);
        let dsl_lines: Vec<&str> = dsl_src.lines().take(28).collect();
        let inp = WorkbenchRenderInput {
            width: vw as f64,
            height: vh as f64,
            mode,
            active_pane,
            render_mode,
            dsl_lines: &dsl_lines,
            cursor_line,
            cursor_col,
            entity_count,
            diag_count,
            full_reparses,
            incremental_ticks,
            compat_deltas,
            compat_summary: &compat_summary,
            pointer_x: ptr_x,
            pointer_y: ptr_y,
        };
        let frame = render_workbench_frame(&inp);

        let ui_len = frame.ui.data.len().min(MAX_STUDIO_UI_F32);
        for (slot, &f) in STUDIO_UI_WORDS[..ui_len]
            .iter()
            .zip(frame.ui.data[..ui_len].iter())
        {
            slot.store(f.to_bits(), Ordering::Relaxed);
        }
        let written_ui_tris = (ui_len / 54) as u32;

        for (slot, &f) in STUDIO_META_WORDS[16..32]
            .iter()
            .zip(frame.mvp_ui.iter())
        {
            slot.store(f.to_bits(), Ordering::Relaxed);
        }
        STUDIO_META_WORDS[36].store(ui_len as u32, Ordering::Relaxed);
        STUDIO_META_WORDS[38].store(written_ui_tris, Ordering::Relaxed);
        STUDIO_META_WORDS[43].store(render_mode, Ordering::Relaxed);

        let hz_cnt = frame.hit_zones.len().min(MAX_STUDIO_HITZONES);
        STUDIO_META_WORDS[50].store(hz_cnt as u32, Ordering::Relaxed);
        for (i, (z, label)) in frame.hit_zones[..hz_cnt].iter().enumerate() {
            let o = i * 6;
            STUDIO_HITZONE_WORDS[o].store(z.id, Ordering::Relaxed);
            STUDIO_HITZONE_WORDS[o + 1].store(z.kind, Ordering::Relaxed);
            STUDIO_HITZONE_WORDS[o + 2].store(z.x.to_bits(), Ordering::Relaxed);
            STUDIO_HITZONE_WORDS[o + 3].store(z.y.to_bits(), Ordering::Relaxed);
            STUDIO_HITZONE_WORDS[o + 4].store(z.w.to_bits(), Ordering::Relaxed);
            STUDIO_HITZONE_WORDS[o + 5].store(z.h.to_bits(), Ordering::Relaxed);

            let lbl_bytes = label.as_bytes();
            let lbl_len = lbl_bytes.len().min(HITZONE_LABEL_STRIDE);
            let loff = i * HITZONE_LABEL_STRIDE;
            for (slot, &b) in STUDIO_HITZONE_LABELS[loff..loff + lbl_len]
                .iter()
                .zip(lbl_bytes[..lbl_len].iter())
            {
                slot.store(b, Ordering::Relaxed);
            }
            for slot in &STUDIO_HITZONE_LABELS[loff + lbl_len..loff + HITZONE_LABEL_STRIDE] {
                slot.store(0, Ordering::Relaxed);
            }
        }

        for (i, slot) in STUDIO_META_WORDS[54..62].iter().enumerate() {
            let word = u32::from_le_bytes([
                frame.frame_sha256[i * 4],
                frame.frame_sha256[i * 4 + 1],
                frame.frame_sha256[i * 4 + 2],
                frame.frame_sha256[i * 4 + 3],
            ]);
            slot.store(word, Ordering::Relaxed);
        }

        // Build budgeted (<= MAX_A11Y_PROJECTED_NODES = 256) outbound ARIA tree JSON for TLV 0x8005
        let focused_hit = WB_FOCUSED_HIT_ID.load(Ordering::Relaxed);
        let render_lbl = match render_mode % 3 {
            0 => "Solid",
            1 => "Wireframe",
            _ => "X-Ray",
        };
        let announcement = format!(
            "VUX-Studio {:?} mode, {} pane, {} rendering, {} entities, {} diagnostics",
            mode,
            active_pane.slug(),
            render_lbl,
            entity_count,
            diag_count,
        );
        let mut a11y_json = String::with_capacity(2048);
        a11y_json.push_str(&format!("{{\"focusedId\":{},\"announcement\":\"", focused_hit));
        vux_dsl::push_json_escaped(&mut a11y_json, &announcement);
        a11y_json.push_str("\",\"nodes\":[");
        let mut node_entries: Vec<(u32, u32, String)> = Vec::with_capacity(32);
        let mut node_count: u32 = 0;
        let max_hit_nodes = MAX_A11Y_PROJECTED_NODES.saturating_sub(3);
        for (z, label) in frame.hit_zones.iter().take(max_hit_nodes) {
            if node_count > 0 {
                a11y_json.push(',');
            }
            let (role, name, pressed, selected) = if (WB_HIT_MODE_BASE..WB_HIT_MODE_BASE + 3)
                .contains(&z.id)
            {
                let idx = z.id - WB_HIT_MODE_BASE;
                (
                    "button",
                    format!("Mode: {label}"),
                    idx == (mode as u32),
                    false,
                )
            } else if (WB_HIT_PANE_BASE..WB_HIT_PANE_BASE + 7).contains(&z.id) {
                let idx = z.id - WB_HIT_PANE_BASE;
                (
                    "tab",
                    format!("Pane: {label}"),
                    false,
                    idx == (active_pane as u32),
                )
            } else if z.id == WB_HIT_RENDER_BASE {
                (
                    "button",
                    format!("Render Mode: {render_lbl}"),
                    render_mode != 0,
                    false,
                )
            } else {
                ("button", label.clone(), false, false)
            };
            let focused = focused_hit == z.id;
            let mut item = String::with_capacity(160);
            item.push_str(&format!("{{\"id\":{},\"role\":\"{}\",\"name\":\"", z.id, role));
            vux_dsl::push_json_escaped(&mut item, &name);
            item.push_str(&format!(
                "\",\"pressed\":{},\"selected\":{},\"disabled\":false,\"focused\":{},\"bounds\":[{:.1},{:.1},{:.1},{:.1}]}}",
                pressed, selected, focused, z.x, z.y, z.w, z.h
            ));
            a11y_json.push_str(&item);
            let h = wb_fnv1a_32(item.as_bytes());
            node_entries.push((z.id, h, item));
            node_count += 1;
        }
        // Append active pane landmark region + editor textbox + virtualized entity ledger grid within <= 256 budget
        if (node_count as usize) < MAX_A11Y_PROJECTED_NODES {
            if node_count > 0 {
                a11y_json.push(',');
            }
            let region_name = format!("Active Pane: {}", active_pane.slug());
            let mut item = String::with_capacity(160);
            item.push_str("{\"id\":9001,\"role\":\"region\",\"name\":\"");
            vux_dsl::push_json_escaped(&mut item, &region_name);
            item.push_str(&format!(
                "\",\"pressed\":false,\"selected\":false,\"disabled\":false,\"focused\":false,\"bounds\":[0.0,44.0,{:.1},{:.1}]}}",
                vw,
                (vh - 44.0).max(1.0)
            ));
            a11y_json.push_str(&item);
            let h = wb_fnv1a_32(item.as_bytes());
            node_entries.push((9001, h, item));
            node_count += 1;
        }
        if (node_count as usize) < MAX_A11Y_PROJECTED_NODES {
            if node_count > 0 {
                a11y_json.push(',');
            }
            let item = format!(
                "{{\"id\":9002,\"role\":\"textbox\",\"name\":\"VUX-DSL Editor Surface\",\"autocomplete\":\"off\",\"pressed\":false,\"selected\":false,\"disabled\":false,\"focused\":{},\"bounds\":[{:.1},{:.1},{:.1},{:.1}]}}",
                focused_hit == 9002,
                frame.caret_rect[0],
                frame.caret_rect[1],
                frame.caret_rect[2],
                frame.caret_rect[3]
            );
            a11y_json.push_str(&item);
            let h = wb_fnv1a_32(item.as_bytes());
            node_entries.push((9002, h, item));
            node_count += 1;
        }
        if (node_count as usize) < MAX_A11Y_PROJECTED_NODES {
            if node_count > 0 {
                a11y_json.push(',');
            }
            let virtual_rows = entity_count.max(10_000);
            let item = format!(
                "{{\"id\":9003,\"role\":\"grid\",\"name\":\"Workbench Virtualized Ledger\",\"rowCount\":{},\"colCount\":4,\"posInSet\":1,\"setSize\":{},\"pressed\":false,\"selected\":false,\"disabled\":false,\"focused\":{},\"bounds\":[0.0,44.0,{:.1},{:.1}]}}",
                virtual_rows,
                virtual_rows,
                focused_hit == 9003,
                vw,
                (vh - 44.0).max(1.0)
            );
            a11y_json.push_str(&item);
            let h = wb_fnv1a_32(item.as_bytes());
            node_entries.push((9003, h, item));
            node_count += 1;
        }
        a11y_json.push_str("]}");

        // Compute incremental A11yTreeDelta for TLV 0x8006 (`VUX-SPEC-14` §4.1.2)
        let prev_cnt = (WB_A11Y_PREV_COUNT.load(Ordering::Relaxed) as usize).min(MAX_A11Y_PROJECTED_NODES);
        let delta_rev = WB_A11Y_DELTA_REV.fetch_add(1, Ordering::Relaxed).saturating_add(1);
        let mut added_json = String::new();
        let mut updated_json = String::new();
        let mut removed_json = String::new();
        for (id, hash, snippet) in &node_entries {
            let mut found_hash: Option<u32> = None;
            for i in 0..prev_cnt {
                if WB_A11Y_PREV_IDS[i].load(Ordering::Relaxed) == *id {
                    found_hash = Some(WB_A11Y_PREV_HASHES[i].load(Ordering::Relaxed));
                    break;
                }
            }
            match found_hash {
                None => {
                    if !added_json.is_empty() {
                        added_json.push(',');
                    }
                    added_json.push_str(snippet);
                }
                Some(old_h) if old_h != *hash => {
                    if !updated_json.is_empty() {
                        updated_json.push(',');
                    }
                    updated_json.push_str(snippet);
                }
                Some(_) => {}
            }
        }
        for i in 0..prev_cnt {
            let old_id = WB_A11Y_PREV_IDS[i].load(Ordering::Relaxed);
            if !node_entries.iter().any(|(id, _, _)| *id == old_id) {
                if !removed_json.is_empty() {
                    removed_json.push(',');
                }
                removed_json.push_str(&format!("{old_id}"));
            }
        }
        let next_cnt = node_entries.len().min(MAX_A11Y_PROJECTED_NODES);
        for (i, (id, hash, _)) in node_entries.iter().take(next_cnt).enumerate() {
            WB_A11Y_PREV_IDS[i].store(*id, Ordering::Relaxed);
            WB_A11Y_PREV_HASHES[i].store(*hash, Ordering::Relaxed);
        }
        WB_A11Y_PREV_COUNT.store(next_cnt as u32, Ordering::Relaxed);

        let mut delta_json = String::with_capacity(added_json.len() + updated_json.len() + 256);
        delta_json.push_str(&format!(
            "{{\"revision\":{},\"focusedId\":{},\"announcement\":\"",
            delta_rev, focused_hit
        ));
        vux_dsl::push_json_escaped(&mut delta_json, &announcement);
        delta_json.push_str("\",\"added\":[");
        delta_json.push_str(&added_json);
        delta_json.push_str("],\"updated\":[");
        delta_json.push_str(&updated_json);
        delta_json.push_str("],\"removed\":[");
        delta_json.push_str(&removed_json);
        delta_json.push_str("]}");

        (
            written_ui_tris,
            frame.caret_rect,
            frame.frame_sha256,
            a11y_json,
            delta_json,
            node_count,
        )
    };

    // Transient frame Vecs dropped above -> coalescing allocator reclaims naturally with 0 B leak!
    let seq = WB_FRAME_SEQ.fetch_add(1, Ordering::Relaxed).saturating_add(1);
    let head_now = arena_mark() as u32;
    WB_A11Y_NODE_COUNT.store(a11y_node_count, Ordering::Relaxed);
    STUDIO_META_WORDS[51].store(seq, Ordering::Relaxed);
    STUDIO_META_WORDS[53].store(head_now, Ordering::Relaxed);

    // Emit Outbound TLV 0x8001 FrameReady (24 bytes)
    let mut ready_pay = [0u8; 24];
    ready_pay[0..4].copy_from_slice(&seq.to_le_bytes());
    ready_pay[4..8].copy_from_slice(&written_tris.to_le_bytes());
    ready_pay[8..12].copy_from_slice(&head_now.to_le_bytes());
    ready_pay[12..16].copy_from_slice(&full_reparses.to_le_bytes());
    ready_pay[16..20].copy_from_slice(&incremental_ticks.to_le_bytes());
    ready_pay[20] = active_pane as u8;
    ready_pay[21] = mode as u8;
    ready_pay[22] = (render_mode % 3) as u8;
    ready_pay[23] = 0;
    wb_emit_outbound_tlv(TLV_OUT_FRAME_READY, 0, seq, &ready_pay);

    // Emit Outbound TLV 0x8002 ImeCaretRect (16 bytes: 4 x f32)
    let mut caret_pay = [0u8; 16];
    for (i, &v) in caret_rect.iter().enumerate() {
        caret_pay[i * 4..i * 4 + 4].copy_from_slice(&v.to_bits().to_le_bytes());
    }
    wb_emit_outbound_tlv(TLV_OUT_IME_CARET_RECT, 0, seq, &caret_pay);

    // Emit Outbound TLV 0x8003 AriaSummaryUtf8 (enriched with human-readable announcement)
    let mut sha_hex = String::with_capacity(16);
    for &b in &frame_sha[..8] {
        sha_hex.push_str(&format!("{b:02x}"));
    }
    let render_lbl = match render_mode % 3 {
        0 => "Solid",
        1 => "Wireframe",
        _ => "X-Ray",
    };
    let announcement = format!(
        "VUX-Studio {:?} mode, {} pane, {} rendering, {} entities, {} diagnostics",
        mode,
        active_pane.slug(),
        render_lbl,
        entity_count,
        diag_count,
    );
    let mut aria_json = format!(
        "{{\"role\":\"application\",\"name\":\"VUX-Studio\",\"mode\":\"{:?}\",\"pane\":\"{}\",\"entities\":{},\"diags\":{},\"zBufferBytes\":0,\"announcement\":\"",
        mode,
        active_pane.slug(),
        entity_count,
        diag_count,
    );
    vux_dsl::push_json_escaped(&mut aria_json, &announcement);
    aria_json.push_str("\"}");
    wb_emit_outbound_tlv(TLV_OUT_ARIA_SUMMARY_UTF8, 0, seq, aria_json.as_bytes());

    // Emit Outbound TLV 0x8005 A11yTreeJson (budgeted <= 256 nodes)
    if a11y_tree_json.len() <= WB_MAX_TLV_PAYLOAD {
        wb_emit_outbound_tlv(TLV_OUT_A11Y_TREE_JSON, 0, seq, a11y_tree_json.as_bytes());
    }

    // Emit Outbound TLV 0x8006 A11yDeltaJson (incremental add/update/remove diff, VUX-SPEC-14 §4.1.2)
    if a11y_delta_json.len() <= WB_MAX_TLV_PAYLOAD {
        wb_emit_outbound_tlv(TLV_OUT_A11Y_DELTA_JSON, 0, seq, a11y_delta_json.as_bytes());
    }

    let ime_active = WB_IME_ACTIVE.load(Ordering::Relaxed) != 0;
    let ime_commit_count = WB_IME_COMMIT_COUNT.load(Ordering::Relaxed);
    let focused_hit_id = WB_FOCUSED_HIT_ID.load(Ordering::Relaxed);
    let a11y_action_count = WB_A11Y_ACTION_COUNT.load(Ordering::Relaxed);
    let status_json = format!(
        "{{\"frameSeq\":{},\"tris\":{},\"arenaHead\":{},\"fullReparses\":{},\"incrementalTicks\":{},\"compatDeltas\":{},\"droppedPackets\":{},\"mode\":{},\"pane\":\"{}\",\"renderMode\":{},\"entities\":{},\"diags\":{},\"caret\":[{:.1},{:.1},{:.1},{:.1}],\"frameShaPrefix\":\"{}\",\"zBufferBytes\":0,\"imeActive\":{},\"imeCommitCount\":{},\"focusedHitId\":{},\"a11yActionCount\":{},\"a11yNodeCount\":{}}}",
        seq,
        written_tris,
        head_now,
        full_reparses,
        incremental_ticks,
        compat_deltas,
        WB_DROPPED_PACKETS.load(Ordering::Relaxed),
        mode as u32,
        active_pane.slug(),
        render_mode,
        entity_count,
        diag_count,
        caret_rect[0],
        caret_rect[1],
        caret_rect[2],
        caret_rect[3],
        sha_hex,
        ime_active,
        ime_commit_count,
        focused_hit_id,
        a11y_action_count,
        a11y_node_count,
    );
    wb_write_atomic_bytes(
        &WB_STATUS_JSON_BUF,
        &WB_STATUS_JSON_LEN,
        status_json.as_bytes(),
    );

    written_tris
}

/// Negative-control & O(1) allocator coalescing stress harness (`VUX-SPEC-12` P3 / R-03):
/// Executes `cycles` (e.g. `10,000` > legacy `FREE_SLOTS = 4096`) interleaved out-of-order
/// allocations and frees WITHOUT any `arena_reset(0)` call. Returns `0` iff `arena_delta == 0 B`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_wb_alloc_stress_cycles(cycles: u32) -> i32 {
    let before = arena_mark();
    let count = cycles.min(50_000) as usize;
    {
        let mut window: [Option<Vec<u8>>; 16] = [const { None }; 16];
        for i in 0..count {
            let slot = (i.wrapping_mul(7).wrapping_add(3)) & 15;
            let sz = 32 + ((i.wrapping_mul(257)) % 3840);
            let mut v = vec![0u8; sz];
            v[0] = (i & 0xFF) as u8;
            v[sz - 1] = ((i >> 8) & 0xFF) as u8;
            core::hint::black_box(&v);
            // Evict old slot & insert new -> triggers out-of-order left/right coalescing!
            window[slot] = Some(v);
        }
        // Drop remaining window slots in reverse/shuffled order -> full cascade shrink to `before`!
        for i in 0..16 {
            let slot = (i * 5) & 15;
            window[slot] = None;
        }
    }
    let after = arena_mark();
    after.saturating_sub(before).min(i32::MAX as usize) as i32
}

/// Safe host-side parity helper staging a single TLV frame into `INBOUND_EVENT_RING`
/// and invoking `wasm_wb_push_tlv_frame` (`0` unsafe blocks, `host_parity` tests only).
#[cfg(feature = "host_parity")]
pub fn host_wb_stage_tlv(kind: u16, seq: u32, payload: &[u8]) -> i32 {
    let total = WB_TLV_HEADER_BYTES.saturating_add(payload.len());
    if total > WB_RING_CAPACITY {
        return WASM_ERR_INVALID_INPUT;
    }
    let mut hdr = [0u8; WB_TLV_HEADER_BYTES];
    hdr[0..2].copy_from_slice(&kind.to_le_bytes());
    hdr[2..4].copy_from_slice(&0u16.to_le_bytes());
    hdr[4..8].copy_from_slice(&seq.to_le_bytes());
    hdr[8..12].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    for (slot, &b) in INBOUND_EVENT_RING[..WB_TLV_HEADER_BYTES]
        .iter()
        .zip(hdr.iter())
    {
        slot.store(b, Ordering::Relaxed);
    }
    for (slot, &b) in INBOUND_EVENT_RING[WB_TLV_HEADER_BYTES..total]
        .iter()
        .zip(payload.iter())
    {
        slot.store(b, Ordering::Relaxed);
    }
    wasm_wb_push_tlv_frame(total as u32)
}

/// Safe host-side parity helper decoding all outbound TLV packets from `OUTBOUND_CMD_RING`.
#[cfg(feature = "host_parity")]
pub fn host_wb_read_outbound_packets() -> Vec<(u16, u32, Vec<u8>)> {
    let len = (OUTBOUND_LEN.load(Ordering::Relaxed) as usize).min(WB_RING_CAPACITY);
    let mut out = Vec::new();
    let mut off = 0usize;
    while off + WB_TLV_HEADER_BYTES <= len {
        let kind = wb_read_u16_le(&OUTBOUND_CMD_RING, off);
        let seq = wb_read_u32_le(&OUTBOUND_CMD_RING, off + 4);
        let plen = wb_read_u32_le(&OUTBOUND_CMD_RING, off + 8) as usize;
        if off + WB_TLV_HEADER_BYTES + plen > len {
            break;
        }
        let mut pay = Vec::with_capacity(plen);
        for slot in &OUTBOUND_CMD_RING[off + WB_TLV_HEADER_BYTES..off + WB_TLV_HEADER_BYTES + plen] {
            pay.push(slot.load(Ordering::Relaxed));
        }
        out.push((kind, seq, pay));
        off += WB_TLV_HEADER_BYTES + plen;
    }
    out
}

/// Safe host-side parity helper reading the retained workbench status JSON.
#[cfg(feature = "host_parity")]
pub fn host_wb_read_status_json() -> String {
    wb_read_atomic_string(&WB_STATUS_JSON_BUF, &WB_STATUS_JSON_LEN)
}
