//! Thin `#![no_std]` + `alloc` `wasm32-unknown-unknown` Cross-ISA Determinism Shim
//! (`VUX-SPEC-03` §6.1, `DEF-P3-02`, `ADR-01`, `ADR-07`).
//!
//! Architectural guarantees:
//! - `#![no_std]`, `extern crate alloc;`, `#![deny(unsafe_code)]`.
//! - ZERO `unsafe {}` blocks anywhere in this crate! Attribute-only `#[allow(unsafe_code)]`
//!   is restricted strictly to `#[unsafe(no_mangle)] pub extern "C" fn` exports and the
//!   WASM `#[global_allocator]` trait signature (`UnsafeCell::get` and `wrapping_add` are 100% safe).
//! - Zero `std` dependency across all 5 VectorUX crates (`vux-math`, `vux-font`, `vux-bsp`,
//!   `vux-render`, `vux-html`).
//! - Computes 4 canonical 256-bit FIPS 180-4 SHA-256 digests verified bit-for-bit across
//!   `x86_64-pc-windows-msvc` (`-O0` & `-O3`) and live `Node.js v24.16.0` `WebAssembly.instantiate`:
//!   0. `vux-math`: `det_f64` (15 transcendentals) + `Q16`/`Q30` + SDFs + Curves + Kinematics + OKLCH + FFT.
//!   1. `vux-font`: Full 486-glyph Tier-1 ROM + kerning + BiDi `"3.14 שלום 2026"` + Mode 2 Slug buffers.
//!   2. `vux-bsp`: `VUXB` v1.0 lossless/lossy encode + 0-ULP decode + `O(h)` queries + Stiefel Padé(13) + Render BSP.
//!   3. `vux-html` + `vux-render`: HTML5/SVG/MathML/CSS-3D compilation + all 7 display backends.

#![no_std]
#![deny(unsafe_code)]

extern crate alloc;
#[cfg(any(test, feature = "host_parity"))]
extern crate std;

pub mod workbench_abi;

use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicI32, AtomicU8, AtomicU32, Ordering};

use vux_bsp::{
    BspTraverseOrder, DataBspConfig, DataPrecision, DecodeBudget, RenderBsp3D, SplitStrategy,
    StiefelFrame, VuxbView, encode_vuxb, trustworthiness_tk,
};
use vux_font::{
    FontMode, FontStyle, TextDirection, build_mode2_contours, compute_kerning_weight_em,
    eval_glyph_mode1_sdf_f64, eval_glyph_mode2_sdf_f64, glyph_commands, glyph_count,
    lookup_glyph_by_idx, lookup_glyph_mode1, pack_slug_bands_f32, shape_text_run,
    shape_text_run_q16, stroke_radius_em,
};
use vux_html::compile_html_to_scene;
use vux_math::{
    Aabb3D, AluCycleCounter, Camera3D, CubicBezier3, LambOseenVortexField, Line3, OklchColor, PI,
    PlummerGravityField, PositionedGlyphQ16, PrimitiveGeom, Q16, Q16_ONE, Q16_ZERO, Q30, Q30_ONE,
    Q30_ZERO, QuadBezier3, RationalArc3D, RenderPrimitive, Sha256Hasher, SpringParams, SpringState,
    SpringStepperQ30, Superellipse3, Transform3D, Vec2, Vec2Q16, Vec3, Vec3Q16, VectorField3D,
    Viewport, VuxDiagnosticQ16, VuxError, VuxWarningCode, WendlandCursorField, acos_f64, asin_f64,
    atan_f64, atan2_f64, bsp_eval_q46, capsule_h_q30, catmull_rom_centripetal, cbrt_f64, cos_f64,
    eval_nurbs_clamped, exp_f64, expm1_f64, fft_radix2_f64, flatten_cubic_q16, hypot_f64,
    linear_srgb_to_srgb8, ln_f64, log2_f64, norm_q16, oklch_data_cylinder, oklch_lc_slice_sdf,
    oklch_srgb_max_chroma, oklch_to_linear_srgb_clamped, pow_f64, q16_div, q16_mul, q16_sdf_box,
    q16_sdf_capsule, q16_sdf_sphere, q16_sdf_torus, rk4_step_guarded, sdf_capsule_f64,
    sdf_extruded_rounded_rect_f64, sdf_quad_bezier_2d_f64, sdf_rounded_box_f64, sdf_sphere_f64,
    sdf_superquadric_f64, sdf_torus_f64, sin_cos_f64, sin_f64, smin_cubic_f64, smin_quad_q16,
    spring_eval_f64, spring_settle_time, sqrt_f64, srgb8_to_oklch, tan_f64, wang_segments_cubic,
    wcag_contrast_ratio, winding_quad_bezier_2d_f64,
};
use vux_render::screen_sor::VuxScreenGraph;
use vux_render::studio_app::{
    BuilderDragOp, MAX_STUDIO_SPLATS, STUDIO_SPLAT_STRIDE_F32, ScreenBuilderSession,
    StudioUiStaticCacheMeta, preset_slug, studio_key_down_with_builder,
    studio_pointer_down_with_builder, studio_pointer_move_with_builder,
    studio_pointer_up_with_builder, studio_render_frame_with_ui_cache, widget_label,
};
use vux_render::{
    BrailleTtyBackend, Canvas2dJsBackend, DisplayBackend, LiveHtmlSceneInput, Mono1BitBackend,
    PlotterHpglBackend, RenderInput, RgbRasterBackend, SHADER_PRESET_COUNT, STUDIO_SCENE_COUNT,
    StudioState, SvgPathBackend, TESS_FRAGMENT_SHADER_300_ES, TESS_VERTEX_SHADER_300_ES,
    VECTOR_FONT_COUNT, Webgl2SdfBackend, studio_wheel,
};

/// Number of canonical cross-ISA workloads.
pub const WORKLOAD_COUNT: usize = 4;
/// Total bytes stored in `DIGEST_BUF` (`4 * 32 = 128 B`).
pub const DIGEST_BUF_BYTES: usize = WORKLOAD_COUNT * 32;

/// Exported zero-pointer-deref static digest buffer (`4 x 32 B = 128 B`, ZERO `unsafe {}` blocks).
static DIGEST_BUF: [AtomicU8; DIGEST_BUF_BYTES] = [const { AtomicU8::new(0) }; DIGEST_BUF_BYTES];

/// Telemetry counters recorded during the latest canonical suite run.
static LAST_GLYPH_COUNT: AtomicU32 = AtomicU32::new(0);
static LAST_HTML_PRIMS: AtomicU32 = AtomicU32::new(0);
static LAST_VUXB_BYTES: AtomicU32 = AtomicU32::new(0);

/// Structured WASM ABI error codes (`VUX-STRESS-07`, zero-trap OOM pre-flight defense).
pub const WASM_ERR_OK: i32 = 0;
pub const WASM_ERR_OOM: i32 = -12;
pub const WASM_ERR_INVALID_INPUT: i32 = -22;
static LAST_ERROR_CODE: AtomicI32 = AtomicI32::new(WASM_ERR_OK);

#[cfg(all(target_arch = "wasm32", not(test)))]
mod wasm_runtime {
    use core::alloc::{GlobalAlloc, Layout};
    use core::cell::UnsafeCell;
    use core::panic::PanicInfo;
    use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

    /// 96 MiB zero-initialized `.bss` linear-memory arena backed by a ZERO-`unsafe`-block
    /// O(1) coalescing segregated free-list allocator (`VUX-SPEC-12` R-03 / P1 & P3).
    /// Total Module A linear memory remains well inside the `<= 256 MiB` ceiling.
    const ARENA_BYTES: usize = 96 * 1024 * 1024;
    /// Free-block node pool capacity (`1..=MAX_NODES`, `0` = NONE sentinel).
    const MAX_NODES: usize = 16_384;
    /// Segregated power-of-two size classes (`bin 0 = [16,32)`, ..., `bin 23 = [128 MiB, ..)`).
    const NUM_BINS: usize = 24;
    /// Address-hash bucket count for O(1) bidirectional left/right coalescing.
    const HASH_BUCKETS: usize = 32_768;
    const HASH_MASK: usize = HASH_BUCKETS - 1;

    #[inline]
    const fn size_to_bin(len: usize) -> usize {
        let units = if len >= 16 { len >> 4 } else { 1 };
        let b = units.ilog2() as usize;
        if b >= NUM_BINS { NUM_BINS - 1 } else { b }
    }

    #[inline]
    const fn addr_hash(off: usize) -> usize {
        ((off >> 4).wrapping_mul(2_654_435_761)) & HASH_MASK
    }

    #[repr(C, align(16))]
    pub struct WasmReclaimingArena {
        buf: UnsafeCell<[u8; ARENA_BYTES]>,
        head: AtomicUsize,
        peak: AtomicUsize,
        pool_top: AtomicU32,
        pool_free_head: AtomicU32,
        bin_bitmap: AtomicU32,
        bin_head: [AtomicU32; NUM_BINS],
        start_hash: [AtomicU32; HASH_BUCKETS],
        end_hash: [AtomicU32; HASH_BUCKETS],
        node_off: [AtomicU32; MAX_NODES + 1],
        node_len: [AtomicU32; MAX_NODES + 1],
        bin_prev: [AtomicU32; MAX_NODES + 1],
        bin_next: [AtomicU32; MAX_NODES + 1],
        start_next: [AtomicU32; MAX_NODES + 1],
        end_next: [AtomicU32; MAX_NODES + 1],
    }

    impl WasmReclaimingArena {
        #[inline]
        fn alloc_node_slot(&self) -> Option<usize> {
            let h = self.pool_free_head.load(Ordering::Relaxed);
            if h != 0 {
                let next = self.bin_next[h as usize].load(Ordering::Relaxed);
                self.pool_free_head.store(next, Ordering::Relaxed);
                return Some(h as usize);
            }
            let top = self.pool_top.load(Ordering::Relaxed) as usize;
            if top < MAX_NODES {
                let id = top + 1;
                self.pool_top.store(id as u32, Ordering::Relaxed);
                return Some(id);
            }
            None
        }

        #[inline]
        fn free_node_slot(&self, id: usize) {
            self.node_off[id].store(0, Ordering::Relaxed);
            self.node_len[id].store(0, Ordering::Relaxed);
            self.bin_prev[id].store(0, Ordering::Relaxed);
            self.start_next[id].store(0, Ordering::Relaxed);
            self.end_next[id].store(0, Ordering::Relaxed);
            let old = self.pool_free_head.load(Ordering::Relaxed);
            self.bin_next[id].store(old, Ordering::Relaxed);
            self.pool_free_head.store(id as u32, Ordering::Relaxed);
        }

        fn insert_node(&self, off: usize, len: usize) {
            let Some(id) = self.alloc_node_slot() else {
                return;
            };
            self.node_off[id].store(off as u32, Ordering::Relaxed);
            self.node_len[id].store(len as u32, Ordering::Relaxed);

            let b = size_to_bin(len);
            let old_head = self.bin_head[b].load(Ordering::Relaxed);
            self.bin_prev[id].store(0, Ordering::Relaxed);
            self.bin_next[id].store(old_head, Ordering::Relaxed);
            if old_head != 0 {
                self.bin_prev[old_head as usize].store(id as u32, Ordering::Relaxed);
            }
            self.bin_head[b].store(id as u32, Ordering::Relaxed);
            let bm = self.bin_bitmap.load(Ordering::Relaxed) | (1u32 << b);
            self.bin_bitmap.store(bm, Ordering::Relaxed);

            let sh = addr_hash(off);
            let old_sh = self.start_hash[sh].load(Ordering::Relaxed);
            self.start_next[id].store(old_sh, Ordering::Relaxed);
            self.start_hash[sh].store(id as u32, Ordering::Relaxed);

            let eh = addr_hash(off.saturating_add(len));
            let old_eh = self.end_hash[eh].load(Ordering::Relaxed);
            self.end_next[id].store(old_eh, Ordering::Relaxed);
            self.end_hash[eh].store(id as u32, Ordering::Relaxed);
        }

        fn remove_node(&self, id: usize) {
            let off = self.node_off[id].load(Ordering::Relaxed) as usize;
            let len = self.node_len[id].load(Ordering::Relaxed) as usize;

            let b = size_to_bin(len);
            let prev = self.bin_prev[id].load(Ordering::Relaxed);
            let next = self.bin_next[id].load(Ordering::Relaxed);
            if prev != 0 {
                self.bin_next[prev as usize].store(next, Ordering::Relaxed);
            } else {
                self.bin_head[b].store(next, Ordering::Relaxed);
            }
            if next != 0 {
                self.bin_prev[next as usize].store(prev, Ordering::Relaxed);
            }
            if self.bin_head[b].load(Ordering::Relaxed) == 0 {
                let bm = self.bin_bitmap.load(Ordering::Relaxed) & !(1u32 << b);
                self.bin_bitmap.store(bm, Ordering::Relaxed);
            }

            let sh = addr_hash(off);
            let mut prev_s = 0u32;
            let mut cur_s = self.start_hash[sh].load(Ordering::Relaxed);
            while cur_s != 0 {
                let nxt = self.start_next[cur_s as usize].load(Ordering::Relaxed);
                if cur_s as usize == id {
                    if prev_s == 0 {
                        self.start_hash[sh].store(nxt, Ordering::Relaxed);
                    } else {
                        self.start_next[prev_s as usize].store(nxt, Ordering::Relaxed);
                    }
                    break;
                }
                prev_s = cur_s;
                cur_s = nxt;
            }

            let eh = addr_hash(off.saturating_add(len));
            let mut prev_e = 0u32;
            let mut cur_e = self.end_hash[eh].load(Ordering::Relaxed);
            while cur_e != 0 {
                let nxt = self.end_next[cur_e as usize].load(Ordering::Relaxed);
                if cur_e as usize == id {
                    if prev_e == 0 {
                        self.end_hash[eh].store(nxt, Ordering::Relaxed);
                    } else {
                        self.end_next[prev_e as usize].store(nxt, Ordering::Relaxed);
                    }
                    break;
                }
                prev_e = cur_e;
                cur_e = nxt;
            }

            self.free_node_slot(id);
        }

        fn find_by_end(&self, target_end: usize) -> Option<usize> {
            let mut cur = self.end_hash[addr_hash(target_end)].load(Ordering::Relaxed);
            while cur != 0 {
                let id = cur as usize;
                let off = self.node_off[id].load(Ordering::Relaxed) as usize;
                let len = self.node_len[id].load(Ordering::Relaxed) as usize;
                if off.saturating_add(len) == target_end {
                    return Some(id);
                }
                cur = self.end_next[id].load(Ordering::Relaxed);
            }
            None
        }

        fn find_by_start(&self, target_start: usize) -> Option<usize> {
            let mut cur = self.start_hash[addr_hash(target_start)].load(Ordering::Relaxed);
            while cur != 0 {
                let id = cur as usize;
                if self.node_off[id].load(Ordering::Relaxed) as usize == target_start {
                    return Some(id);
                }
                cur = self.start_next[id].load(Ordering::Relaxed);
            }
            None
        }

        /// O(1)-per-block cascading LIFO shrink of `head` whenever reclaimed blocks touch the bump frontier.
        fn cascade_shrink_head(&self) {
            loop {
                let cur_head = self.head.load(Ordering::Relaxed);
                let Some(id) = self.find_by_end(cur_head) else {
                    break;
                };
                let new_head = self.node_off[id].load(Ordering::Relaxed) as usize;
                self.remove_node(id);
                self.head.store(new_head, Ordering::Relaxed);
            }
        }

        /// Reclaims `[off, off + len)` with O(1) bidirectional (left + right) coalescing and
        /// cascading LIFO `head` shrinking.
        fn push_free_block(&self, mut off: usize, mut len: usize) {
            if len < 16 {
                return;
            }
            while let Some(left_id) = self.find_by_end(off) {
                let lo = self.node_off[left_id].load(Ordering::Relaxed) as usize;
                let ll = self.node_len[left_id].load(Ordering::Relaxed) as usize;
                self.remove_node(left_id);
                off = lo;
                len = len.saturating_add(ll);
            }
            while let Some(right_id) = self.find_by_start(off.saturating_add(len)) {
                let rl = self.node_len[right_id].load(Ordering::Relaxed) as usize;
                self.remove_node(right_id);
                len = len.saturating_add(rl);
            }

            let cur_head = self.head.load(Ordering::Relaxed);
            if off.saturating_add(len) == cur_head {
                self.head.store(off, Ordering::Relaxed);
                self.cascade_shrink_head();
                return;
            }

            self.insert_node(off, len);
        }
    }

    #[allow(unsafe_code)]
    unsafe impl Sync for WasmReclaimingArena {}

    #[allow(unsafe_code)]
    unsafe impl GlobalAlloc for WasmReclaimingArena {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let align = layout.align().max(16);
            let size = layout.size().max(16);
            let Some(aligned_size) = size.checked_add(15).map(|s| s & !15) else {
                return core::ptr::null_mut();
            };
            let base = self.buf.get() as *mut u8;
            let base_addr = base as usize;

            // 1. O(1) segregated bin lookup via bitmask with strict absolute-address alignment.
            let min_bin = size_to_bin(aligned_size);
            let mut mask = self.bin_bitmap.load(Ordering::Relaxed) & (!0u32 << min_bin);
            while mask != 0 {
                let b = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let mut cur = self.bin_head[b].load(Ordering::Relaxed);
                let mut steps = 0usize;
                while cur != 0 && steps < 16 {
                    steps += 1;
                    let id = cur as usize;
                    cur = self.bin_next[id].load(Ordering::Relaxed);
                    let off = self.node_off[id].load(Ordering::Relaxed) as usize;
                    let blk_len = self.node_len[id].load(Ordering::Relaxed) as usize;
                    let abs_start = base_addr.wrapping_add(off);
                    let aligned_abs = (abs_start.wrapping_add(align - 1)) & !(align - 1);
                    let pad = aligned_abs.wrapping_sub(abs_start);
                    if blk_len >= aligned_size.saturating_add(pad) {
                        self.remove_node(id);
                        if pad >= 16 {
                            self.push_free_block(off, pad);
                        }
                        let aligned_off = off.saturating_add(pad);
                        let leftover = blk_len - (aligned_size + pad);
                        if leftover >= 16 {
                            self.push_free_block(aligned_off + aligned_size, leftover);
                        }
                        return base.wrapping_add(aligned_off);
                    }
                }
            }

            // 2. Deterministic bump allocation aligned against absolute `base_addr`.
            let cur = self.head.load(Ordering::Relaxed);
            let abs_cur = base_addr.wrapping_add(cur);
            let aligned_abs = (abs_cur.wrapping_add(align - 1)) & !(align - 1);
            let pad = aligned_abs.wrapping_sub(abs_cur);
            let Some(aligned) = cur.checked_add(pad) else {
                return core::ptr::null_mut();
            };
            let Some(next) = aligned.checked_add(aligned_size) else {
                return core::ptr::null_mut();
            };
            if next > ARENA_BYTES {
                return core::ptr::null_mut();
            }
            self.head.store(next, Ordering::Relaxed);
            if pad >= 16 {
                self.push_free_block(cur, pad);
            }
            let pk = self.peak.load(Ordering::Relaxed);
            if next > pk {
                self.peak.store(next, Ordering::Relaxed);
            }
            // `UnsafeCell::get` and `wrapping_add` are 100% safe — ZERO `unsafe {}` blocks.
            base.wrapping_add(aligned)
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            if ptr.is_null() {
                return;
            }
            let base = self.buf.get() as usize;
            let addr = ptr as usize;
            if addr < base || addr >= base + ARENA_BYTES {
                return;
            }
            let off = addr - base;
            let size = (layout.size().max(16).saturating_add(15)) & !15;
            self.push_free_block(off, size);
        }
    }

    #[global_allocator]
    static ALLOC: WasmReclaimingArena = WasmReclaimingArena {
        buf: UnsafeCell::new([0u8; ARENA_BYTES]),
        head: AtomicUsize::new(0),
        peak: AtomicUsize::new(0),
        pool_top: AtomicU32::new(0),
        pool_free_head: AtomicU32::new(0),
        bin_bitmap: AtomicU32::new(0),
        bin_head: [const { AtomicU32::new(0) }; NUM_BINS],
        start_hash: [const { AtomicU32::new(0) }; HASH_BUCKETS],
        end_hash: [const { AtomicU32::new(0) }; HASH_BUCKETS],
        node_off: [const { AtomicU32::new(0) }; MAX_NODES + 1],
        node_len: [const { AtomicU32::new(0) }; MAX_NODES + 1],
        bin_prev: [const { AtomicU32::new(0) }; MAX_NODES + 1],
        bin_next: [const { AtomicU32::new(0) }; MAX_NODES + 1],
        start_next: [const { AtomicU32::new(0) }; MAX_NODES + 1],
        end_next: [const { AtomicU32::new(0) }; MAX_NODES + 1],
    };

    pub fn peak_bytes() -> u32 {
        ALLOC.peak.load(Ordering::Relaxed) as u32
    }

    pub fn head_bytes() -> usize {
        ALLOC.head.load(Ordering::Relaxed)
    }

    pub fn remaining_bytes() -> usize {
        ARENA_BYTES.saturating_sub(ALLOC.head.load(Ordering::Relaxed))
    }

    pub fn reset_head(mark: usize) {
        let cur_head = ALLOC.head.load(Ordering::Relaxed);
        let target = mark.min(cur_head).min(ARENA_BYTES);
        let mut straddle: Option<(usize, usize)> = None;
        let mut mask = ALLOC.bin_bitmap.load(Ordering::Relaxed);
        while mask != 0 {
            let b = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let mut cur = ALLOC.bin_head[b].load(Ordering::Relaxed);
            while cur != 0 {
                let id = cur as usize;
                let nxt = ALLOC.bin_next[id].load(Ordering::Relaxed);
                let s_off = ALLOC.node_off[id].load(Ordering::Relaxed) as usize;
                let s_len = ALLOC.node_len[id].load(Ordering::Relaxed) as usize;
                if s_off >= target {
                    ALLOC.remove_node(id);
                } else if s_off.saturating_add(s_len) > target {
                    ALLOC.remove_node(id);
                    let trunc_len = target - s_off;
                    if trunc_len >= 16 {
                        straddle = Some((s_off, trunc_len));
                    }
                }
                cur = nxt;
            }
        }
        ALLOC.head.store(target, Ordering::Relaxed);
        if let Some((so, sl)) = straddle {
            ALLOC.push_free_block(so, sl);
        } else {
            ALLOC.cascade_shrink_head();
        }
        if target == 0 && ALLOC.bin_bitmap.load(Ordering::Relaxed) == 0 {
            ALLOC.pool_top.store(0, Ordering::Relaxed);
            ALLOC.pool_free_head.store(0, Ordering::Relaxed);
        }
    }

    #[panic_handler]
    fn panic(_info: &PanicInfo<'_>) -> ! {
        core::arch::wasm32::unreachable()
    }
}

/// Deterministic SplitMix64 PRNG (zero external crates, identical across x86_64 & wasm32).
struct SplitMix64(u64);

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    fn next_gauss(&mut self) -> f64 {
        let u1 = self.next_f64().max(1.0e-12);
        let u2 = self.next_f64();
        sqrt_f64(-2.0 * ln_f64(u1)) * cos_f64(2.0 * PI * u2)
    }
}

#[inline]
fn hash_f64(h: &mut Sha256Hasher, v: f64) {
    h.update(&v.to_bits().to_le_bytes());
}

#[inline]
fn hash_f32(h: &mut Sha256Hasher, v: f32) {
    h.update(&v.to_bits().to_le_bytes());
}

#[inline]
fn hash_u32(h: &mut Sha256Hasher, v: u32) {
    h.update(&v.to_le_bytes());
}

#[inline]
fn hash_i32(h: &mut Sha256Hasher, v: i32) {
    h.update(&v.to_le_bytes());
}

#[inline]
fn hash_i64(h: &mut Sha256Hasher, v: i64) {
    h.update(&v.to_le_bytes());
}

#[inline]
fn hash_vec3(h: &mut Sha256Hasher, v: Vec3) {
    hash_f64(h, v.x);
    hash_f64(h, v.y);
    hash_f64(h, v.z);
}

/// Workload 0: `vux-math` canonical `det_f64` + `Q16` + SDF + Curves + Spring + Vector Fields + OKLCH + FFT.
pub fn run_workload_1_math() -> Result<[u8; 32], VuxError> {
    let mut h = Sha256Hasher::new();

    // 1. All 15 deterministic `det_f64` transcendentals across normal, subnormal, near-1, and Payne-Hanek inputs.
    let xs = [
        -1.0e7,
        -123.456_789_012_345,
        -0.999_999_999_999,
        -0.5,
        -5.0e-324,
        -0.0,
        0.0,
        5.0e-324,
        2.5e-301,
        1.0e-9,
        0.375,
        0.999_999_999_999,
        1.0,
        core::f64::consts::E,
        42.125,
        1.0e7,
    ];
    for &x in &xs {
        let (s, c) = sin_cos_f64(x);
        hash_f64(&mut h, s);
        hash_f64(&mut h, c);
        hash_f64(&mut h, tan_f64(x));
        hash_f64(&mut h, cbrt_f64(x));
        hash_f64(&mut h, atan_f64(x));
        hash_f64(&mut h, exp_f64(x.clamp(-740.0, 700.0)));
        hash_f64(&mut h, expm1_f64(x.clamp(-740.0, 700.0)));
        hash_f64(&mut h, hypot_f64(x, 0.75 * x + 1.25));
        hash_f64(&mut h, atan2_f64(x, 1.5 - 0.1 * x));
        if x >= 0.0 {
            hash_f64(&mut h, sqrt_f64(x));
        }
        if x > 0.0 {
            hash_f64(&mut h, ln_f64(x));
            hash_f64(&mut h, log2_f64(x));
            hash_f64(&mut h, pow_f64(x.clamp(1.0e-100, 1.0e100), 1.375));
        }
        if (-1.0..=1.0).contains(&x) {
            hash_f64(&mut h, asin_f64(x));
            hash_f64(&mut h, acos_f64(x));
        }
    }

    // 2. Pure-integer Q16.16 / Q2.30 SDFs, curve flattening, BSP eval, and spring stepper.
    let pq = Vec3Q16::new(Q16::from_int(3), Q16(49_152), Q16(-32_768));
    hash_i32(&mut h, q16_mul(pq.x, pq.y).0);
    hash_i32(&mut h, q16_div(pq.x, Q16(98_304)).0);
    hash_i32(&mut h, norm_q16(pq).0);
    hash_i32(&mut h, capsule_h_q30(vux_math::Q32(123_456), vux_math::Q32(345_678)).0);
    hash_i64(&mut h, bsp_eval_q46([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16_ONE, pq));
    hash_i32(&mut h, q16_sdf_sphere(pq, Q16::from_int(2)).0);
    hash_i32(
        &mut h,
        q16_sdf_capsule(
            pq,
            Vec3Q16::new(Q16::from_int(-1), Q16_ZERO, Q16_ZERO),
            Vec3Q16::new(Q16::from_int(2), Q16_ONE, Q16_ZERO),
            Q16(16_384),
        )
        .0,
    );
    hash_i32(
        &mut h,
        q16_sdf_box(pq, Vec3Q16::new(Q16_ONE, Q16_ONE, Q16(32_768)), Q16(8_192)).0,
    );
    hash_i32(&mut h, q16_sdf_torus(pq, Q16(98_304), Q16(16_384)).0);
    hash_i32(
        &mut h,
        smin_quad_q16(Q16(32_768), Q16(49_152), Q16(16_384)).0,
    );

    let mut alu = AluCycleCounter::new();
    let (segs, _) = flatten_cubic_q16(
        [
            Vec2Q16::new(Q16::from_int(-4), Q16::from_int(-2)),
            Vec2Q16::new(Q16::from_int(-1), Q16::from_int(5)),
            Vec2Q16::new(Q16::from_int(2), Q16::from_int(-4)),
            Vec2Q16::new(Q16::from_int(4), Q16::from_int(2)),
        ],
        Q16(8_192),
        true,
        Some(&mut alu),
        |a, b| {
            hash_i32(&mut h, a.x.0);
            hash_i32(&mut h, a.y.0);
            hash_i32(&mut h, b.x.0);
            hash_i32(&mut h, b.y.0);
        },
    );
    hash_u32(&mut h, segs as u32);
    hash_i64(&mut h, alu.weighted_armv6m_cycles() as i64);

    let mut spring_q30 = SpringStepperQ30::new_precomputed(
        [
            [Q30(1_056_964_608), Q30(16_777_216)],
            [Q30(-16_777_216), Q30(1_040_187_392)],
        ],
        64,
    );
    let (mut su, mut sy) = (Q16::from_int(3), Q16::from_int(-1));
    for _ in 0..20 {
        let next = spring_q30.step(su, sy);
        su = next.0;
        sy = next.1;
        hash_i32(&mut h, su.0);
        hash_i32(&mut h, sy.0);
    }

    // 3. Full-precision f64 SDFs, NURBS, Catmull-Rom, Wang bounds, Winding, and Smooth Min.
    let pf = Vec3::new(1.35, -0.75, 0.42);
    hash_f64(&mut h, sdf_sphere_f64(pf, 0.9)?);
    hash_f64(&mut h, sdf_rounded_box_f64(pf, Vec3::new(1.0, 0.8, 0.6), 0.15)?);
    hash_f64(
        &mut h,
        sdf_extruded_rounded_rect_f64(pf, [1.2, 0.8], 0.2, 0.25, 0.05)?,
    );
    hash_f64(
        &mut h,
        sdf_capsule_f64(pf, Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.2), 0.25)?,
    );
    hash_f64(&mut h, sdf_torus_f64(pf, 0.9, 0.22)?);
    let (sq_d, sq_n) = sdf_superquadric_f64(pf, Vec3::new(1.1, 0.9, 0.7), 0.6, 1.3)?;
    hash_f64(&mut h, sq_d);
    hash_vec3(&mut h, sq_n);
    hash_f64(
        &mut h,
        sdf_quad_bezier_2d_f64(
            Vec2::new(0.4, 0.3),
            Vec2::new(0.0, 0.0),
            Vec2::new(0.5, 1.0),
            Vec2::new(1.0, 0.0),
        )?,
    );
    hash_i32(
        &mut h,
        winding_quad_bezier_2d_f64(
            Vec2::new(0.5, 0.2),
            Vec2::new(0.0, 0.0),
            Vec2::new(0.5, 1.0),
            Vec2::new(1.0, 0.0),
        )?,
    );
    hash_f64(&mut h, smin_cubic_f64(0.18, 0.24, 0.15)?);

    let ctrl = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 2.0, 0.5),
        Vec3::new(2.0, -1.0, 1.0),
        Vec3::new(3.0, 1.0, 0.0),
    ];
    let weights = [1.0, 1.5, 0.75, 1.0];
    let knots = [0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0];
    hash_vec3(&mut h, eval_nurbs_clamped(&ctrl, &weights, &knots, 2, 0.37)?);
    let cr = catmull_rom_centripetal(ctrl[0], ctrl[1], ctrl[2], ctrl[3])?;
    hash_vec3(&mut h, cr.p1);
    hash_vec3(&mut h, cr.p2);
    hash_u32(
        &mut h,
        wang_segments_cubic(&CubicBezier3::new(ctrl[0], ctrl[1], ctrl[2], ctrl[3]), 0.01)?,
    );

    // 4. Kinematics (3-branch spring ODE) + Continuous 3D Vector Fields + Adaptive RK4.
    let init = SpringState::new(Vec3::new(2.5, -1.2, 0.4), Vec3::new(-0.3, 0.8, 0.1));
    for zeta in [0.4, 1.0, 1.8] {
        let sp = SpringParams {
            omega0: 14.0,
            zeta,
            eps_pos: 1.0e-4,
            eps_vel: 1.0e-4,
        };
        hash_f64(&mut h, spring_settle_time(&sp, &init)?);
        let st = spring_eval_f64(&sp, &init, 0.17)?;
        hash_vec3(&mut h, st.pos);
        hash_vec3(&mut h, st.vel);
    }
    let grav = PlummerGravityField::new(Vec3::ZERO, 2.5, 0.35)?;
    let vort = LambOseenVortexField::new(Vec3::ZERO, Vec3::Z, 4.0, 0.4)?;
    let curs = WendlandCursorField::new(Vec3::new(1.0, 0.0, 0.0), 2.5, 1.5)?;
    hash_vec3(&mut h, grav.evaluate(pf)?);
    hash_vec3(&mut h, vort.evaluate(pf)?);
    hash_vec3(&mut h, curs.evaluate(pf)?);
    if let Some((seg, h_next)) = rk4_step_guarded(&vort, pf, 0.08, 0.005)? {
        hash_vec3(&mut h, seg.p3);
        hash_f64(&mut h, h_next);
    }

    // 5. Dual OKLCH Color, WCAG 2.1 contrast, and 16-point Radix-2 FFT.
    for i in 0..8 {
        let u = (i as f64) * 0.35 - 1.0;
        let col = oklch_data_cylinder(u, 0.6 * u, (i as f64) * 0.785)?;
        let cmax = oklch_srgb_max_chroma(col.l, col.h)?;
        let sdf_c = oklch_lc_slice_sdf(col.l, col.c, col.h)?;
        let lin = oklch_to_linear_srgb_clamped(col)?;
        let s8 = linear_srgb_to_srgb8(lin);
        let rt = srgb8_to_oklch(s8);
        let cr_ratio = wcag_contrast_ratio(col, OklchColor::new(0.12, 0.01, 4.2, 1.0))?;
        hash_f64(&mut h, cmax);
        hash_f64(&mut h, sdf_c);
        h.update(&[s8.r, s8.g, s8.b, s8.a]);
        hash_f64(&mut h, rt.l);
        hash_f64(&mut h, cr_ratio);
    }

    let mut re = [0.0f64; 16];
    let mut im = [0.0f64; 16];
    for (k, slot) in re.iter_mut().enumerate() {
        *slot = sin_f64((k as f64) * 0.75) + 0.5 * cos_f64((k as f64) * 1.5);
    }
    fft_radix2_f64(&mut re, &mut im)?;
    for k in 0..16 {
        hash_f64(&mut h, re[k]);
        hash_f64(&mut h, im[k]);
    }

    Ok(h.finalize())
}

/// Workload 1: `vux-font` canonical full 486-glyph Tier-1 ROM + BiDi `"3.14 שלום 2026"` + Mode 2 Slug digest.
pub fn run_workload_2_font() -> Result<[u8; 32], VuxError> {
    let mut h = Sha256Hasher::new();

    // 1. Exhaustive audit of every compiled Mode 1 Tier-1 glyph in ROM (486+ glyphs).
    let n = glyph_count();
    LAST_GLYPH_COUNT.store(n as u32, Ordering::Relaxed);
    hash_u32(&mut h, n as u32);
    for idx in 0..(n as u16) {
        let (cp, meta, bands) = lookup_glyph_by_idx(idx);
        h.update(&cp.to_le_bytes());
        h.update(&[meta.advance_u8, meta.band_mask, meta.flags]);
        h.update(glyph_commands(idx));
        for pair in &bands.lr {
            h.update(&[pair[0] as u8, pair[1] as u8]);
        }
    }

    // 2. Optical bandwise kerning + Mode 1 SDF probes across ASCII, symbols, RTL, and CJK.
    let probe_chars = ['A', 'V', 'T', 'o', 'W', 'a', '.', '\'', '∞', '⌘', 'ש', '漢'];
    let mut prev_idx: Option<u16> = None;
    let r600 = stroke_radius_em(600);
    for ch in probe_chars {
        let (idx, _, _) = lookup_glyph_mode1(ch as u32);
        hash_f64(&mut h, eval_glyph_mode1_sdf_f64(idx, Vec2::new(0.28, 0.42), r600)?);
        if let Some(l_idx) = prev_idx {
            hash_f64(&mut h, compute_kerning_weight_em(l_idx, idx, 700, 0.02)?);
        }
        prev_idx = Some(idx);
    }

    // 3. Canonical BiDi `"3.14 שלום 2026"` + multilingual + Zalgo torture shaping (`f64` + `Q16`).
    let mut glyphs = Vec::new();
    let mut diags = Vec::new();
    for (dir, sample) in [
        (TextDirection::Auto, "3.14 שלום 2026"),
        (TextDirection::Rtl, "3.14 שלום 2026"),
        (TextDirection::Auto, "(שלום 123) AV Vector 2026! 漢字日本語 ∞∑∏∫⌘"),
        (
            TextDirection::Ltr,
            "a\u{0300}\u{0301}\u{0302}\u{0303}\u{0304}\u{0305}\u{0306}\u{0307}\u{0308}\u{0309}",
        ),
    ] {
        glyphs.clear();
        diags.clear();
        let style = FontStyle {
            size_em: 18.0,
            weight: 600,
            slant_rad: 0.12,
            extrude_depth: 0.5,
            tracking: 0.01,
            mode: FontMode::Mode2MultiMasterClosed,
            direction: dir,
        };
        let (start, len) = shape_text_run(sample, &style, &mut glyphs, &mut diags)?;
        hash_u32(&mut h, start);
        hash_u32(&mut h, len);
        for g in &glyphs {
            hash_u32(&mut h, g.codepoint);
            h.update(&g.glyph_idx.to_le_bytes());
            hash_f64(&mut h, g.pen_x);
            hash_f64(&mut h, g.pen_y);
            hash_f64(&mut h, g.scale);
            h.update(&[u8::from(g.is_combining)]);
        }
        hash_u32(&mut h, diags.len() as u32);
    }

    let mut q16_g = [PositionedGlyphQ16 {
        glyph_idx: 0,
        pen_x: Q16_ZERO,
        pen_y: Q16_ZERO,
        scale_q16: Q16_ONE,
        weight: 400,
        flags: 0,
    }; 32];
    let mut q16_d = [VuxDiagnosticQ16 {
        code: VuxWarningCode::DepthCapExceeded,
        node_id: 0,
        metric_a: Q16_ZERO,
        metric_b: Q16_ZERO,
    }; 4];
    let (ng_q16, nd_q16, adv_q16) = shape_text_run_q16(
        "3.14 VUX 2026!",
        Q16::from_int(14),
        700,
        Q16_ZERO,
        TextDirection::Auto,
        &mut q16_g,
        &mut q16_d,
    )?;
    hash_u32(&mut h, ng_q16 as u32);
    hash_u32(&mut h, nd_q16 as u32);
    hash_i32(&mut h, adv_q16.0);
    for g in &q16_g[..ng_q16] {
        h.update(&g.glyph_idx.to_le_bytes());
        hash_i32(&mut h, g.pen_x.0);
        hash_i32(&mut h, g.pen_y.0);
    }

    // 4. Mode 2 Multi-Master closed quadratic Bézier outlines + Lengyel/Slug GPU band buffers.
    for ch in ['E', 'H', 'L', 'O', 'T', 'V', 'A', '∞', 'ש', '漢'] {
        let (idx, _, _) = lookup_glyph_mode1(ch as u32);
        for weight in [200u16, 400, 700, 900] {
            let contours = build_mode2_contours(idx, weight);
            hash_u32(&mut h, contours.len() as u32);
            hash_f64(
                &mut h,
                eval_glyph_mode2_sdf_f64(idx, weight, Vec2::new(0.24, 0.38))?,
            );
            let slug = pack_slug_bands_f32(idx, weight)?;
            for b in &slug.bbox_em {
                hash_f32(&mut h, *b);
            }
            for tex in &slug.curve_texels {
                for v in tex {
                    hash_f32(&mut h, *v);
                }
            }
            for hdr in &slug.band_headers {
                for v in hdr {
                    hash_u32(&mut h, *v);
                }
            }
            for &bi in &slug.band_indices {
                hash_u32(&mut h, bi);
            }
        }
    }

    Ok(h.finalize())
}

/// Workload 2: `vux-bsp` canonical `VUXB` v1.0 encode + 0-ULP decode + `O(h)` queries + Stiefel geodesic + Render BSP.
pub fn run_workload_3_bsp() -> Result<[u8; 32], VuxError> {
    let mut h = Sha256Hasher::new();

    // 1. Deterministic Class A1 correlated 3D curved manifold embedded in N = 8 dimensions (M = 128).
    let m = 128usize;
    let dims = 8usize;
    let mut rng = SplitMix64::new(2026_1127);
    let mut mix = [[0.0f64; 3]; 8];
    for (j, row) in mix.iter_mut().enumerate() {
        for (c, slot) in row.iter_mut().enumerate() {
            *slot = sin_f64(((j * 7 + c * 13 + 1) as f64) * 0.73)
                + 0.5 * cos_f64(((j * 3 + c * 17 + 2) as f64) * 0.41);
        }
    }
    let mut records = Vec::with_capacity(m * dims);
    for _ in 0..m {
        let u = (rng.next_f64() - 0.5) * 4.0;
        let v = (rng.next_f64() - 0.5) * 4.0;
        let w = sin_f64(u) * cos_f64(v) + 0.25 * (rng.next_f64() - 0.5);
        for row in &mix {
            records.push(row[0] * u + row[1] * v + row[2] * w + 0.005 * rng.next_gauss());
        }
    }

    // 2. Encode VUXB v1.0 in lossless F32 HybridBfos, lossless F64 ObliquePca, and lossy F32.
    let mut diag = Vec::new();
    let cfg_f32 = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F32,
        lossless: true,
        min_leaf_size: 4,
        store_row_ids: true,
        store_sha256_footer: true,
        store_stiefel_init: true,
        store_leaf_cov: true,
        store_internal_centroid: true,
        ..DataBspConfig::default()
    };
    let bytes_f32 = encode_vuxb(&records, m, dims, &cfg_f32, &mut diag)?;
    LAST_VUXB_BYTES.store(bytes_f32.len() as u32, Ordering::Relaxed);
    h.update(&bytes_f32);

    let cfg_f64 = DataBspConfig {
        strategy: SplitStrategy::ObliquePca,
        precision: DataPrecision::F64,
        lossless: true,
        min_leaf_size: 8,
        store_sha256_footer: true,
        ..DataBspConfig::default()
    };
    let bytes_f64 = encode_vuxb(&records, m, dims, &cfg_f64, &mut diag)?;
    h.update(&bytes_f64);

    let cfg_lossy = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F32,
        lossless: false,
        min_leaf_size: 8,
        ..DataBspConfig::default()
    };
    let bytes_lossy = encode_vuxb(&records, m, dims, &cfg_lossy, &mut diag)?;
    h.update(&bytes_lossy);

    // 3. Parse + 0-ULP decode + O(h) query_point, query_range, query_knn, query_aggregate.
    let budget = DecodeBudget::default();
    let view = VuxbView::parse(&bytes_f32)?;
    let dec = view.decode_all(&budget)?;
    for (src, dst) in records.iter().zip(dec.iter()) {
        if (*dst as f32).to_bits() != (*src as f32).to_bits() {
            return Err(VuxError::ChecksumMismatch);
        }
    }

    for r_idx in (0..m).step_by(16) {
        let probe = &records[r_idx * dims..(r_idx + 1) * dims];
        if let Some(hit) = view.query_point(probe)? {
            hash_u32(&mut h, hit.leaf_id);
            hash_u32(&mut h, hit.leaf_point_count);
            h.update(&hit.depth.to_le_bytes());
            hash_i64(&mut h, hit.leaf_byte_offset as i64);
            hash_u32(&mut h, hit.stats.bytes_touched as u32);
        }
    }

    let min_b = [-1.2f64; 8];
    let max_b = [1.2f64; 8];
    let (rng_pts, rng_cnt, rng_st) = view.query_range(&min_b, &max_b, &budget)?;
    hash_u32(&mut h, rng_cnt as u32);
    hash_u32(&mut h, rng_st.nodes_visited);
    for &v in &rng_pts {
        hash_f64(&mut h, v);
    }

    let (knn_hits, knn_st) = view.query_knn(&records[0..dims], 5, &budget)?;
    hash_u32(&mut h, knn_st.leaves_decoded);
    for (dist, pt) in &knn_hits {
        hash_f64(&mut h, *dist);
        for &v in pt {
            hash_f64(&mut h, v);
        }
    }

    let (agg, agg_st) = view.query_aggregate(&min_b, &max_b)?;
    hash_i64(&mut h, agg.count as i64);
    hash_u32(&mut h, agg_st.bytes_touched as u32);
    for &mu in &agg.mean {
        hash_f64(&mut h, mu);
    }
    for &var in &agg.variance {
        hash_f64(&mut h, var);
    }

    // 4. Stiefel manifold V_3(R^8) PCA frame + Padé(13) geodesic evolution + Trustworthiness T(15).
    let y0 = StiefelFrame::from_pca(&records, m, dims)?;
    let mut tangent = vec![[0.0f64; 3]; dims];
    for (i, row) in tangent.iter_mut().enumerate() {
        row[0] = 0.25 * sin_f64((i as f64) * 0.9 + 0.1);
        row[1] = 0.20 * cos_f64((i as f64) * 1.1 + 0.4);
        row[2] = 0.15 * sin_f64((i as f64) * 1.7 + 0.8);
    }
    let y1 = y0.evolve_geodesic(&tangent, 0.75)?;
    hash_f64(&mut h, y1.orthonormality_error());
    for row in &y1.basis {
        for &v in row {
            hash_f64(&mut h, v);
        }
    }
    let mut low_3d = Vec::with_capacity(m);
    for r in 0..m {
        let p3 = y1.project_3d(&records[r * dims..(r + 1) * dims])?;
        hash_vec3(&mut h, p3);
        low_3d.push(p3);
    }
    // Exact full-set T(15) over all `m = 128` records (`max_n = m`; note: `stiefel.rs:583`
    // `(state as usize) % rem` subsampling path truncates u64 on 32-bit wasm32 — reported as DEF-W3A0-01!).
    let tk = trustworthiness_tk(&records, m, dims, &low_3d, 15, 2026_1127, m)?;
    hash_f64(&mut h, tk);

    // 5. Tier 2 3D Render BSP build & traversal (incl. s_v(eye) == 0 edge-on coplanar pose).
    let mut prims = Vec::with_capacity(12);
    for i in 0..12u32 {
        let vis = y1.project_leaf_visual(
            i,
            &records[(i as usize) * dims..((i as usize) + 1) * dims],
            &[0.12; 8],
            &[0.0; 8],
            &[1.0; 8],
        )?;
        prims.push(vis.to_render_primitive(i + 1, i + 1));
    }
    let render_bsp = RenderBsp3D::build_static(&prims, 2.5)?;
    let render_slice = render_bsp.as_slice();
    for eye in [Vec3::new(0.0, 0.0, 12.0), Vec3::new(0.0, 0.0, 0.0)] {
        for order in [BspTraverseOrder::BackToFront, BspTraverseOrder::FrontToBack] {
            render_slice.traverse_f64(eye, order, |idx| {
                hash_u32(&mut h, idx);
            });
        }
    }

    Ok(h.finalize())
}

/// Similarity-normalizes a compiled `RenderPrimitive` into the canonical Class 0/1A
/// `D_Q = [-128, +128]` local coordinate domain via `p' = (p - origin) * scale`.
fn map_prim_to_dq(prim: &RenderPrimitive, origin: Vec3, scale: f64) -> RenderPrimitive {
    let mp = |v: Vec3| -> Vec3 { (v - origin) * scale };
    let ms = |r: f64| -> f64 { r * scale };
    let geom = match prim.geom {
        PrimitiveGeom::Line(l) => PrimitiveGeom::Line(Line3::new(mp(l.p0), mp(l.p1))),
        PrimitiveGeom::QuadBezier(q) => {
            PrimitiveGeom::QuadBezier(QuadBezier3::new(mp(q.p0), mp(q.p1), mp(q.p2)))
        }
        PrimitiveGeom::CubicBezier(c) => PrimitiveGeom::CubicBezier(CubicBezier3::new(
            mp(c.p0),
            mp(c.p1),
            mp(c.p2),
            mp(c.p3),
        )),
        PrimitiveGeom::RationalArc(a) => PrimitiveGeom::RationalArc(RationalArc3D {
            p0: mp(a.p0),
            p1: mp(a.p1),
            p2: mp(a.p2),
            w0: a.w0,
            w1: a.w1,
            w2: a.w2,
        }),
        PrimitiveGeom::Superellipse(se) => PrimitiveGeom::Superellipse(Superellipse3 {
            center: mp(se.center),
            e1: se.e1,
            e2: se.e2,
            a: ms(se.a),
            b: ms(se.b),
            eps: se.eps,
        }),
        PrimitiveGeom::Sphere { center, radius } => PrimitiveGeom::Sphere {
            center: mp(center),
            radius: ms(radius),
        },
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            radius,
        } => PrimitiveGeom::RoundedBox {
            center: mp(center),
            half_extents: half_extents * scale,
            radius: ms(radius),
        },
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            half_depth_z,
            bevel_radius,
        } => PrimitiveGeom::ExtrudedRoundedRect {
            center: mp(center),
            half_extents_xy: [ms(half_extents_xy[0]), ms(half_extents_xy[1])],
            corner_radius: ms(corner_radius),
            half_depth_z: ms(half_depth_z),
            bevel_radius: ms(bevel_radius),
        },
        PrimitiveGeom::ClosedContour2D {
            seg_offset,
            seg_len,
            z_center,
            half_depth_z,
            fill_rule_evenodd,
        } => PrimitiveGeom::ClosedContour2D {
            seg_offset,
            seg_len,
            z_center: (z_center - origin.z) * scale,
            half_depth_z: ms(half_depth_z),
            fill_rule_evenodd,
        },
        PrimitiveGeom::Capsule { a, b, radius } => PrimitiveGeom::Capsule {
            a: mp(a),
            b: mp(b),
            radius: ms(radius),
        },
        PrimitiveGeom::Torus {
            center,
            normal,
            major_r,
            minor_r,
        } => PrimitiveGeom::Torus {
            center: mp(center),
            normal,
            major_r: ms(major_r),
            minor_r: ms(minor_r),
        },
        PrimitiveGeom::Superquadric {
            center,
            semi_axes,
            eps1,
            eps2,
            leaf_id,
        } => PrimitiveGeom::Superquadric {
            center: mp(center),
            semi_axes: semi_axes * scale,
            eps1,
            eps2,
            leaf_id,
        },
        PrimitiveGeom::QuadPanel {
            corners,
            corner_radius,
            thickness,
        } => PrimitiveGeom::QuadPanel {
            corners: [
                mp(corners[0]),
                mp(corners[1]),
                mp(corners[2]),
                mp(corners[3]),
            ],
            corner_radius: ms(corner_radius),
            thickness: ms(thickness),
        },
        PrimitiveGeom::ColorSlice2D {
            center,
            half_extents,
            hue_rad,
        } => PrimitiveGeom::ColorSlice2D {
            center: mp(center),
            half_extents: half_extents * scale,
            hue_rad,
        },
    };
    let mut xf = prim.transform;
    xf.m[0][3] *= scale;
    xf.m[1][3] *= scale;
    xf.m[2][3] *= scale;
    let mn = mp(prim.aabb.min);
    let mx = mp(prim.aabb.max);
    let aabb = Aabb3D { min: mn, max: mx };
    let mut mat = prim.material;
    mat.stroke_width = ms(mat.stroke_width).clamp(0.0, 16.0);
    RenderPrimitive {
        id: prim.id,
        dom_node_id: prim.dom_node_id,
        geom,
        transform: xf,
        aabb,
        material: mat,
        portal_id: prim.portal_id,
    }
}

/// Workload 3: `vux-html` + `vux-render` canonical HTML5/SVG/MathML/CSS-3D + all 7 Display Backends.
pub fn run_workload_4_html_render() -> Result<[u8; 32], VuxError> {
    let mut h = Sha256Hasher::new();

    const HTML_DOC: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <title>VectorUX Cross-ISA Parity</title>
  <style>
    body { background: #141824; color: #eef2ff; margin: 0; padding: 1px; font-size: 6px; }
    header { padding: 1px; margin: 0; background: #1f2942; }
    h1 { margin: 0; padding: 0; font-size: 8px; }
    p { margin: 0; padding: 0; font-size: 6px; }
    form { margin: 0; padding: 1px; }
    button { background: #38bdf8; color: #090d16; padding: 1px; font-size: 6px; }
    details { margin: 0; padding: 1px; font-size: 6px; }
  </style>
</head>
<body>
  <header>
    <h1>VUX 3D</h1>
    <p dir="auto">3.14 שלום 2026 — ∞∑∏</p>
  </header>
  <main>
    <form>
      <input type="range" min="0" max="100" value="64" />
      <input type="checkbox" switch checked />
      <button type="submit">Go</button>
    </form>
    <svg width="36" height="16" viewBox="0 0 36 16">
      <circle cx="10" cy="8" r="5" fill="#f59e0b" />
      <path d="M18 14 Q26 2 34 14 Z" fill="#10b981" />
    </svg>
    <math>
      <mfrac><mi>x</mi><msqrt><mn>2</mn></msqrt></mfrac>
    </math>
    <details open>
      <summary>BSP</summary>
      <p>0 Z</p>
    </details>
  </main>
</body>
</html>"##;

    let vp_html = Viewport::new(240, 160, 1.0, 8);
    let scene = compile_html_to_scene(HTML_DOC, vp_html, 0.25)?;
    LAST_HTML_PRIMS.store(scene.primitives.len() as u32, Ordering::Relaxed);

    hash_u32(&mut h, scene.primitives.len() as u32);
    hash_u32(&mut h, scene.positioned_glyphs.len() as u32);
    hash_u32(&mut h, scene.aria_tree.nodes.len() as u32);
    for node in &scene.aria_tree.nodes {
        h.update(node.role.as_bytes());
        h.update(node.name.as_bytes());
    }

    let camera = Camera3D {
        eye: Vec3::new(120.0, 80.0, 220.0),
        target: Vec3::new(120.0, 80.0, 0.0),
        up: Vec3::new(0.0, -1.0, 0.0),
        fov_y_rad: PI / 3.0,
        z_near: 0.5,
        z_far: 1000.0,
        zoom: 1.0,
        orthographic: false,
    };

    let base_len = scene.primitives.len();
    let mut resolved_prims = Vec::with_capacity(base_len + scene.top_layer_primitives.len());
    resolved_prims.extend_from_slice(&scene.primitives);
    resolved_prims.extend_from_slice(&scene.top_layer_primitives);
    let mut resolved_slabs = Vec::with_capacity(scene.dynamic_slabs.len());
    for slab in &scene.dynamic_slabs {
        if slab.is_top_layer {
            let mut adjusted = *slab;
            adjusted.prim_index = (base_len as u32).saturating_add(slab.prim_index);
            resolved_slabs.push(adjusted);
        } else {
            resolved_slabs.push(*slab);
        }
    }

    let make_input = |vp: Viewport| -> RenderInput<'_> {
        let mut inp = RenderInput::new(
            &resolved_prims,
            &scene.positioned_glyphs,
            &scene.glyph_runs,
            camera,
            vp,
        );
        inp.gradient_stops = &scene.gradient_stops;
        inp.contour_segs = &scene.contour_segs;
        inp.pattern_prims = &scene.pattern_prims;
        inp.clip_contours = &scene.clip_contours;
        inp.dynamic_slabs = &resolved_slabs;
        inp.portals = &scene.portals;
        inp.background = scene.background;
        inp.bsp = Some(&scene.bsp_static);
        inp.time_sec = scene.time_sec;
        inp
    };

    // Similarity-map compiled HTML SceneIr strictly into D_Q = [-32, +32] for Class 0/1A integer backends.
    let mut bb_min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut bb_max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in scene.primitives.iter().chain(scene.top_layer_primitives.iter()) {
        bb_min.x = bb_min.x.min(p.aabb.min.x);
        bb_min.y = bb_min.y.min(p.aabb.min.y);
        bb_min.z = bb_min.z.min(p.aabb.min.z);
        bb_max.x = bb_max.x.max(p.aabb.max.x);
        bb_max.y = bb_max.y.max(p.aabb.max.y);
        bb_max.z = bb_max.z.max(p.aabb.max.z);
    }
    let origin = if bb_min.x.is_finite() {
        (bb_min + bb_max) * 0.5
    } else {
        Vec3::ZERO
    };
    let max_half = if bb_min.x.is_finite() {
        (bb_max - origin).max_abs().max(1.0)
    } else {
        1.0
    };
    let dq_scale = (24.0 / max_half).min(1.0);
    let dq_prims: Vec<RenderPrimitive> = scene
        .primitives
        .iter()
        .chain(scene.top_layer_primitives.iter())
        .map(|p| map_prim_to_dq(p, origin, dq_scale))
        .collect();
    let dq_xf = Transform3D::from_rows([
        [dq_scale, 0.0, 0.0, -origin.x * dq_scale],
        [0.0, dq_scale, 0.0, -origin.y * dq_scale],
        [0.0, 0.0, dq_scale, -origin.z * dq_scale],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    let dq_glyph_runs: Vec<vux_font::GlyphRunSpan> = scene
        .glyph_runs
        .iter()
        .map(|r| {
            let mut copy = *r;
            copy.transform = dq_xf.mul_mat(&r.transform);
            copy
        })
        .collect();
    let dq_bsp = RenderBsp3D::build_layered(&dq_prims, 2.5)?;
    let dq_cam = Camera3D {
        eye: Vec3::new(0.0, 0.0, 60.0),
        target: Vec3::ZERO,
        up: Vec3::new(0.0, -1.0, 0.0),
        fov_y_rad: PI / 3.0,
        z_near: 0.5,
        z_far: 120.0,
        zoom: 1.0,
        orthographic: false,
    };
    let make_dq_input = |vp: Viewport| -> RenderInput<'_> {
        let mut inp = RenderInput::new(
            &dq_prims,
            &scene.positioned_glyphs,
            &dq_glyph_runs,
            dq_cam,
            vp,
        );
        inp.gradient_stops = &scene.gradient_stops;
        inp.background = scene.background;
        inp.bsp = Some(&dq_bsp);
        inp.time_sec = scene.time_sec;
        inp
    };

    // Render across ALL 7 independent Vector-Law display backends from the exact same compiled HTML SceneIr!
    let out_svg = SvgPathBackend::default().render(&make_input(Viewport::new(120, 80, 1.0, 8)))?;
    let out_png = RgbRasterBackend::png().render(&make_input(Viewport::new(64, 48, 1.0, 8)))?;
    let out_braille =
        BrailleTtyBackend::mono().render(&make_dq_input(Viewport::new(40, 16, 1.0, 1)))?;
    let out_mono =
        Mono1BitBackend::packed_vram().render(&make_dq_input(Viewport::new(128, 64, 1.0, 1)))?;
    let out_hpgl = PlotterHpglBackend::hpgl2().render(&make_input(Viewport::new(120, 80, 1.0, 8)))?;
    let out_c2d = Canvas2dJsBackend::default().render(&make_input(Viewport::new(120, 80, 1.0, 8)))?;
    let out_gl = Webgl2SdfBackend::json().render(&make_input(Viewport::new(120, 80, 1.0, 8)))?;

    for out in [
        &out_svg,
        &out_png,
        &out_braille,
        &out_mono,
        &out_hpgl,
        &out_c2d,
        &out_gl,
    ] {
        hash_u32(&mut h, out.bytes.len() as u32);
        hash_u32(&mut h, out.z_buffer_bytes as u32);
        h.update(&out.sha256);
    }

    Ok(h.finalize())
}

/// Executes all 4 canonical workloads and returns `[math, font, bsp, html_render]` SHA-256 digests.
pub fn run_canonical_hash_suite() -> Result<[[u8; 32]; WORKLOAD_COUNT], VuxError> {
    Ok([
        run_workload_1_math()?,
        run_workload_2_font()?,
        run_workload_3_bsp()?,
        run_workload_4_html_render()?,
    ])
}

/// Returns the recorded glyph count from workload 1.
pub fn last_glyph_count() -> u32 {
    LAST_GLYPH_COUNT.load(Ordering::Relaxed)
}

/// Returns the recorded HTML primitive count from workload 3.
pub fn last_html_prims() -> u32 {
    LAST_HTML_PRIMS.load(Ordering::Relaxed)
}

/// Returns the recorded `VUXB` v1.0 byte length from workload 2.
pub fn last_vuxb_bytes() -> u32 {
    LAST_VUXB_BYTES.load(Ordering::Relaxed)
}

/// WASM C ABI export: runs all 4 canonical workloads, stores the 128 digest bytes in `DIGEST_BUF`,
/// and returns `4` on success (`0` on error). Zero pointer dereferences, zero `unsafe {}` blocks!
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_run_canonical_hash_suite() -> u32 {
    let mark = arena_mark();
    let res = match run_canonical_hash_suite() {
        Ok(digests) => {
            let mut off = 0usize;
            for d in &digests {
                for &b in d {
                    DIGEST_BUF[off].store(b, Ordering::Relaxed);
                    off += 1;
                }
            }
            WORKLOAD_COUNT as u32
        }
        Err(_) => 0,
    };
    arena_reset(mark);
    res
}

/// WASM C ABI export: reads byte `idx` (`0..128`) of the computed 4x32-byte digest table.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_digest_byte(idx: u32) -> u8 {
    let i = idx as usize;
    if i < DIGEST_BUF_BYTES {
        DIGEST_BUF[i].load(Ordering::Relaxed)
    } else {
        0
    }
}

/// WASM C ABI export: returns telemetry counts for verification receipts.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_metric(kind: u32) -> u32 {
    match kind {
        0 => LAST_GLYPH_COUNT.load(Ordering::Relaxed),
        1 => LAST_VUXB_BYTES.load(Ordering::Relaxed),
        2 => LAST_HTML_PRIMS.load(Ordering::Relaxed),
        #[cfg(all(target_arch = "wasm32", not(test)))]
        3 => wasm_runtime::peak_bytes(),
        _ => 0,
    }
}

// ============================================================================
// Live Interactive Zero-Copy WASM32 + WebGL2 Pure-Vector Studio Exports (DIR-05)
// ZERO `unsafe {}` blocks, ZERO host imports, ZERO per-frame heap leak!
// ============================================================================

const MAX_STUDIO_SCENE_F32: usize = 2_621_440; // 10 MiB .bss (48,545 tris; 0 B on disk in .wasm)
const MAX_STUDIO_UI_F32: usize = 4_320_000;    // 16.5 MiB .bss (80,000 tris; 0 B on disk in .wasm)
const MAX_STUDIO_META_U32: usize = 128;
const MAX_STUDIO_HITZONES: usize = 80;
const MAX_STUDIO_HITZONE_F32: usize = MAX_STUDIO_HITZONES * 6;
const HITZONE_LABEL_STRIDE: usize = 32;
const MAX_STUDIO_HTML_BYTES: usize = 262_144;  // 256 KiB .bss live HTML staging (0 B on disk)
const MAX_STUDIO_SOR_BYTES: usize = 262_144;   // 256 KiB .bss canonical SoR JSON (0 B on disk)

/// Built-in daylight Web UI showcase compiled by real `vux-html` when Scene 05 runs offline.
const DEFAULT_STUDIO_LIVE_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>VectorUX Live Web UI</title>
  <style>
    body { background-color: #f8fafc; color: #0f172a; font-size: 16px; padding: 14px; }
    header { background-color: #ffffff; border-color: #cbd5e1; border-width: 1px; border-radius: 10px; padding: 12px; margin: 6px; --vux-depth: 10px; }
    main { display: flex; gap: 22px; padding: 10px; background-color: #f8fafc; }
    section { background-color: #ffffff; border-color: #e2e8f0; border-width: 1px; border-radius: 8px; padding: 14px; width: 310px; --vux-depth: 8px; }
    form { background-color: #ffffff; padding: 4px; }
    input { background-color: #f8fafc; color: #334155; border-color: #cbd5e1; }
    table { background-color: #ffffff; border-color: #e2e8f0; }
    th { background-color: #f1f5f9; color: #475569; border-color: #e2e8f0; }
    td { background-color: #ffffff; color: #334155; border-color: #e2e8f0; }
    details { background-color: #eff6ff; color: #1e3a8a; border-color: #93c5fd; padding: 6px; }
    summary { color: #2563eb; }
    button { background-color: #2563eb; color: #ffffff; border-radius: 6px; padding: 6px; }
  </style>
</head>
<body>
  <header>
    <h1>VectorUX Equation Architecture</h1>
    <p>Live HTML5 + CSS-3D + SVG + MathML Compiled in Zero-Import WASM32</p>
  </header>
  <main>
    <section>
      <h2>Interactive Vector Form</h2>
      <form>
        <input type="text" value="Stiefel V3(R32)">
        <input type="range" min="0" max="100" value="68">
        <input type="checkbox" checked>
        <progress value="78" max="100"></progress>
        <button type="submit">Inspect Cell</button>
      </form>
      <table>
        <thead><tr><th>Class</th><th>Backend</th><th>Z-Buf</th></tr></thead>
        <tbody>
          <tr><td>0</td><td>Braille TTY</td><td>0 B</td></tr>
          <tr><td>1A</td><td>Mono 1-bit</td><td>0 B</td></tr>
          <tr><td>3</td><td>WebGL2 SDF</td><td>0 B</td></tr>
        </tbody>
      </table>
    </section>
    <section>
      <h2>SVG 2.0 &amp; MathML Core</h2>
      <svg width="240" height="108" viewBox="0 0 240 108">
        <rect x="6" y="6" width="228" height="96" rx="10" fill="#0284c7" stroke="#bae6fd" stroke-width="2"/>
        <circle cx="68" cy="54" r="28" fill="#f59e0b" stroke="#fef3c7" stroke-width="2"/>
        <path d="M 114 82 Q 156 16 212 74" fill="none" stroke="#ffffff" stroke-width="3"/>
      </svg>
      <math>
        <mrow><mi>J</mi><mo>=</mo><mi>D</mi><mo>+</mo><mi>λ</mi><mi>R</mi></mrow>
      </math>
      <details open>
        <summary>BSP Invariant</summary>
        <p>Strict Painter Order: 0 Occlusion Inversions</p>
      </details>
    </section>
  </main>
</body>
</html>"##;

const MAX_STUDIO_SPLAT_F32: usize = MAX_STUDIO_SPLATS * STUDIO_SPLAT_STRIDE_F32;

static STUDIO_STATE_WORDS: [AtomicU32; 40] = [const { AtomicU32::new(0) }; 40];
static STUDIO_META_WORDS: [AtomicU32; MAX_STUDIO_META_U32] =
    [const { AtomicU32::new(0) }; MAX_STUDIO_META_U32];
static STUDIO_SCENE_WORDS: [AtomicU32; MAX_STUDIO_SCENE_F32] =
    [const { AtomicU32::new(0) }; MAX_STUDIO_SCENE_F32];
static STUDIO_UI_WORDS: [AtomicU32; MAX_STUDIO_UI_F32] =
    [const { AtomicU32::new(0) }; MAX_STUDIO_UI_F32];
static STUDIO_SPLAT_WORDS: [AtomicU32; MAX_STUDIO_SPLAT_F32] =
    [const { AtomicU32::new(0) }; MAX_STUDIO_SPLAT_F32];
static STUDIO_HITZONE_WORDS: [AtomicU32; MAX_STUDIO_HITZONE_F32] =
    [const { AtomicU32::new(0) }; MAX_STUDIO_HITZONE_F32];
static STUDIO_HITZONE_LABELS: [AtomicU8; MAX_STUDIO_HITZONES * HITZONE_LABEL_STRIDE] =
    [const { AtomicU8::new(0) }; MAX_STUDIO_HITZONES * HITZONE_LABEL_STRIDE];
static STUDIO_HTML_BUF: [AtomicU8; MAX_STUDIO_HTML_BYTES] =
    [const { AtomicU8::new(0) }; MAX_STUDIO_HTML_BYTES];
static STUDIO_HTML_LEN: AtomicU32 = AtomicU32::new(0);
static STUDIO_HTML_REV: AtomicU32 = AtomicU32::new(1);

static STUDIO_SOR_BUF: [AtomicU8; MAX_STUDIO_SOR_BYTES] =
    [const { AtomicU8::new(0) }; MAX_STUDIO_SOR_BYTES];
static STUDIO_SOR_LEN: AtomicU32 = AtomicU32::new(0);
static STUDIO_SOR_SHA: [AtomicU8; 32] = [const { AtomicU8::new(0) }; 32];
static STUDIO_ACTIVE_PRESET_BUF: [AtomicU8; 32] = [const { AtomicU8::new(0) }; 32];
static STUDIO_ACTIVE_PRESET_LEN: AtomicU32 = AtomicU32::new(0);
static STUDIO_DIAG_WORDS: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];
static STUDIO_DRAG_KIND: AtomicU32 = AtomicU32::new(0);
static STUDIO_DRAG_NODE: AtomicU32 = AtomicU32::new(0);
static STUDIO_DRAG_LAST_X: AtomicU32 = AtomicU32::new(0);
static STUDIO_DRAG_LAST_Y: AtomicU32 = AtomicU32::new(0);
static STUDIO_UI_CACHE_VALID: AtomicU32 = AtomicU32::new(0);
static STUDIO_UI_CACHE_GEN: AtomicU32 = AtomicU32::new(0);
static STUDIO_UI_CACHE_HITS: AtomicU32 = AtomicU32::new(0);
static STUDIO_UI_CACHE_KEY_WORDS: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];
static STUDIO_UI_CACHE_SHA_WORDS: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];
static STUDIO_UI_CACHE_META_WORDS: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];

fn load_digest_words(src: &[AtomicU32; 8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, slot) in src.iter().enumerate() {
        let le = slot.load(Ordering::Relaxed).to_le_bytes();
        out[i * 4..i * 4 + 4].copy_from_slice(&le);
    }
    out
}

fn store_digest_words(dst: &[AtomicU32; 8], bytes: &[u8; 32]) {
    for (i, slot) in dst.iter().enumerate() {
        let w = u32::from_le_bytes([bytes[i * 4], bytes[i * 4 + 1], bytes[i * 4 + 2], bytes[i * 4 + 3]]);
        slot.store(w, Ordering::Relaxed);
    }
}

fn load_ui_static_cache() -> StudioUiStaticCacheMeta {
    if STUDIO_UI_CACHE_VALID.load(Ordering::Relaxed) == 0 {
        return StudioUiStaticCacheMeta::default();
    }
    StudioUiStaticCacheMeta {
        valid: true,
        key_sha256: load_digest_words(&STUDIO_UI_CACHE_KEY_WORDS),
        static_sha256: load_digest_words(&STUDIO_UI_CACHE_SHA_WORDS),
        static_floats: STUDIO_UI_CACHE_META_WORDS[0].load(Ordering::Relaxed),
        static_tris: STUDIO_UI_CACHE_META_WORDS[1].load(Ordering::Relaxed),
        static_opaque_tris: STUDIO_UI_CACHE_META_WORDS[2].load(Ordering::Relaxed),
        static_trans_tris: STUDIO_UI_CACHE_META_WORDS[3].load(Ordering::Relaxed),
        static_glyph_tris: STUDIO_UI_CACHE_META_WORDS[4].load(Ordering::Relaxed),
    }
}

fn store_ui_static_cache(meta: &StudioUiStaticCacheMeta, valid: bool) {
    if !valid || !meta.valid {
        STUDIO_UI_CACHE_VALID.store(0, Ordering::Relaxed);
        return;
    }
    store_digest_words(&STUDIO_UI_CACHE_KEY_WORDS, &meta.key_sha256);
    store_digest_words(&STUDIO_UI_CACHE_SHA_WORDS, &meta.static_sha256);
    STUDIO_UI_CACHE_META_WORDS[0].store(meta.static_floats, Ordering::Relaxed);
    STUDIO_UI_CACHE_META_WORDS[1].store(meta.static_tris, Ordering::Relaxed);
    STUDIO_UI_CACHE_META_WORDS[2].store(meta.static_opaque_tris, Ordering::Relaxed);
    STUDIO_UI_CACHE_META_WORDS[3].store(meta.static_trans_tris, Ordering::Relaxed);
    STUDIO_UI_CACHE_META_WORDS[4].store(meta.static_glyph_tris, Ordering::Relaxed);
    STUDIO_UI_CACHE_VALID.store(1, Ordering::Relaxed);
}

fn load_studio_state() -> StudioState {
    let mut words = [0u32; 40];
    for (i, slot) in words.iter_mut().enumerate() {
        *slot = STUDIO_STATE_WORDS[i].load(Ordering::Relaxed);
    }
    StudioState::from_words(&words)
}

fn store_studio_state(st: &StudioState) {
    let words = st.to_words();
    for (i, &w) in words.iter().enumerate() {
        STUDIO_STATE_WORDS[i].store(w, Ordering::Relaxed);
    }
}

fn store_active_preset_slug(slug: &str) {
    let mut len = slug.len().min(32);
    while len > 0 && !slug.is_char_boundary(len) {
        len -= 1;
    }
    let bytes = &slug.as_bytes()[..len];
    for (i, &b) in bytes.iter().enumerate() {
        STUDIO_ACTIVE_PRESET_BUF[i].store(b, Ordering::Relaxed);
    }
    for slot in &STUDIO_ACTIVE_PRESET_BUF[len..] {
        slot.store(0, Ordering::Relaxed);
    }
    STUDIO_ACTIVE_PRESET_LEN.store(len as u32, Ordering::Relaxed);
}

fn sync_builder_meta_words(st: &StudioState) {
    STUDIO_META_WORDS[74].store(st.builder_mode % 3, Ordering::Relaxed);
    STUDIO_META_WORDS[75].store(st.preview_target % 6, Ordering::Relaxed);
    STUDIO_META_WORDS[76].store(st.active_preset, Ordering::Relaxed);
    STUDIO_META_WORDS[77].store(STUDIO_DIAG_WORDS[0].load(Ordering::Relaxed), Ordering::Relaxed);
    STUDIO_META_WORDS[78].store(STUDIO_DIAG_WORDS[1].load(Ordering::Relaxed), Ordering::Relaxed);
    STUDIO_META_WORDS[79].store(STUDIO_DIAG_WORDS[2].load(Ordering::Relaxed), Ordering::Relaxed);
    STUDIO_META_WORDS[80].store(STUDIO_DIAG_WORDS[3].load(Ordering::Relaxed), Ordering::Relaxed);
    STUDIO_META_WORDS[81].store(STUDIO_DIAG_WORDS[4].load(Ordering::Relaxed), Ordering::Relaxed);
    STUDIO_META_WORDS[82].store(STUDIO_DIAG_WORDS[5].load(Ordering::Relaxed), Ordering::Relaxed);
    STUDIO_META_WORDS[83].store(STUDIO_SOR_LEN.load(Ordering::Relaxed), Ordering::Relaxed);
    for i in 0..8 {
        let word = u32::from_le_bytes([
            STUDIO_SOR_SHA[i * 4].load(Ordering::Relaxed),
            STUDIO_SOR_SHA[i * 4 + 1].load(Ordering::Relaxed),
            STUDIO_SOR_SHA[i * 4 + 2].load(Ordering::Relaxed),
            STUDIO_SOR_SHA[i * 4 + 3].load(Ordering::Relaxed),
        ]);
        STUDIO_META_WORDS[84 + i].store(word, Ordering::Relaxed);
    }
    STUDIO_META_WORDS[92].store(st.selected_node_id, Ordering::Relaxed);
    STUDIO_META_WORDS[93].store(u32::from(st.builder_active || st.scene_index == 5), Ordering::Relaxed);
}

fn write_sor_diagnostics_to_bss(sess: &ScreenBuilderSession) {
    STUDIO_DIAG_WORDS[0].store(sess.graph.nodes.len() as u32, Ordering::Relaxed);
    let wcag_f32 = sess.last_diagnostics.min_wcag_contrast as f32;
    STUDIO_DIAG_WORDS[1].store(wcag_f32.to_bits(), Ordering::Relaxed);
    STUDIO_DIAG_WORDS[2].store(sess.last_diagnostics.wcag_aa_failures as u32, Ordering::Relaxed);
    STUDIO_DIAG_WORDS[3].store(sess.last_diagnostics.nyquist_warnings as u32, Ordering::Relaxed);
    STUDIO_DIAG_WORDS[4].store(u32::from(sess.last_diagnostics.dq_in_bounds), Ordering::Relaxed);
    STUDIO_DIAG_WORDS[5].store(sess.last_braille_bytes, Ordering::Relaxed);
    STUDIO_DIAG_WORDS[6].store(sess.last_diagnostics.bsp_max_depth as u32, Ordering::Relaxed);
}

fn try_write_sor_session_to_bss(sess: &ScreenBuilderSession, st: &StudioState) -> bool {
    let Ok(json) = sess.graph.to_canonical_json() else {
        return false;
    };
    let bytes = json.as_bytes();
    if bytes.len() > MAX_STUDIO_SOR_BYTES {
        return false;
    }
    if VuxScreenGraph::from_canonical_json(&json).is_err() {
        return false;
    }
    for (i, &b) in bytes.iter().enumerate() {
        STUDIO_SOR_BUF[i].store(b, Ordering::Relaxed);
    }
    STUDIO_SOR_LEN.store(bytes.len() as u32, Ordering::Relaxed);
    for (i, &b) in sess.last_sor_sha256.iter().enumerate() {
        STUDIO_SOR_SHA[i].store(b, Ordering::Relaxed);
    }
    store_active_preset_slug(preset_slug(st.active_preset));
    write_sor_diagnostics_to_bss(sess);
    sync_builder_meta_words(st);
    true
}

#[inline]
fn clamp_finite_f32_shim(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if v.is_finite() {
        v.clamp(min_v, max_v)
    } else {
        fallback.clamp(min_v, max_v)
    }
}

fn load_builder_session_from_bss(st: &StudioState) -> ScreenBuilderSession {
    let len = (STUDIO_SOR_LEN.load(Ordering::Relaxed) as usize).min(MAX_STUDIO_SOR_BYTES);
    if len == 0 {
        return ScreenBuilderSession::from_preset(st.active_preset);
    }
    let mut bytes = Vec::with_capacity(len);
    for slot in &STUDIO_SOR_BUF[..len] {
        bytes.push(slot.load(Ordering::Relaxed));
    }
    if let Ok(json_str) = core::str::from_utf8(&bytes)
        && let Ok(graph) = VuxScreenGraph::from_canonical_json(json_str)
    {
        let mut sha = [0u8; 32];
        for (i, slot) in STUDIO_SOR_SHA.iter().enumerate() {
            sha[i] = slot.load(Ordering::Relaxed);
        }
        let mut sess = ScreenBuilderSession::from_preset(st.active_preset);
        sess.graph = graph;
        sess.last_sor_sha256 = sha;
        sess.last_sor_json_bytes = len as u32;
        sess.sor_dirty = false;
        sess.last_diagnostics.min_wcag_contrast =
            f32::from_bits(STUDIO_DIAG_WORDS[1].load(Ordering::Relaxed)) as f64;
        sess.last_diagnostics.wcag_aa_failures =
            STUDIO_DIAG_WORDS[2].load(Ordering::Relaxed) as u16;
        sess.last_diagnostics.nyquist_warnings =
            STUDIO_DIAG_WORDS[3].load(Ordering::Relaxed) as u16;
        sess.last_diagnostics.dq_in_bounds = STUDIO_DIAG_WORDS[4].load(Ordering::Relaxed) != 0;
        sess.last_braille_bytes = STUDIO_DIAG_WORDS[5].load(Ordering::Relaxed);
        sess.last_diagnostics.bsp_max_depth = STUDIO_DIAG_WORDS[6].load(Ordering::Relaxed) as u8;
        return sess;
    }
    ScreenBuilderSession::from_preset(st.active_preset)
}

fn persist_drag_op(sess: &ScreenBuilderSession) {
    let (k, nid) = match sess.drag_op {
        BuilderDragOp::None => (0, 0),
        BuilderDragOp::MoveNode(id) => (1, id),
        BuilderDragOp::ResizeNode(id) => (2, id),
    };
    STUDIO_DRAG_KIND.store(k, Ordering::Relaxed);
    STUDIO_DRAG_NODE.store(nid, Ordering::Relaxed);
    STUDIO_DRAG_LAST_X.store(sess.drag_last_px[0].to_bits(), Ordering::Relaxed);
    STUDIO_DRAG_LAST_Y.store(sess.drag_last_px[1].to_bits(), Ordering::Relaxed);
}

fn restore_drag_op(sess: &mut ScreenBuilderSession) {
    let k = STUDIO_DRAG_KIND.load(Ordering::Relaxed);
    let nid = STUDIO_DRAG_NODE.load(Ordering::Relaxed);
    sess.drag_op = match k {
        1 => BuilderDragOp::MoveNode(nid),
        2 => BuilderDragOp::ResizeNode(nid),
        _ => BuilderDragOp::None,
    };
    sess.drag_last_px = [
        f32::from_bits(STUDIO_DRAG_LAST_X.load(Ordering::Relaxed)),
        f32::from_bits(STUDIO_DRAG_LAST_Y.load(Ordering::Relaxed)),
    ];
}

fn read_staged_html_bytes() -> Vec<u8> {
    let len = (STUDIO_HTML_LEN.load(Ordering::Relaxed) as usize).min(MAX_STUDIO_HTML_BYTES);
    if len == 0 {
        return DEFAULT_STUDIO_LIVE_HTML.as_bytes().to_vec();
    }
    let mut bytes = Vec::with_capacity(len);
    for slot in &STUDIO_HTML_BUF[..len] {
        bytes.push(slot.load(Ordering::Relaxed));
    }
    bytes
}

#[inline]
fn arena_mark() -> usize {
    #[cfg(all(target_arch = "wasm32", not(test)))]
    {
        wasm_runtime::head_bytes()
    }
    #[cfg(not(all(target_arch = "wasm32", not(test))))]
    {
        0
    }
}

#[inline]
fn arena_reset(mark: usize) {
    #[cfg(all(target_arch = "wasm32", not(test)))]
    {
        wasm_runtime::reset_head(mark);
    }
    #[cfg(not(all(target_arch = "wasm32", not(test))))]
    {
        let _ = mark;
    }
}

#[inline]
fn arena_remaining() -> usize {
    #[cfg(all(target_arch = "wasm32", not(test)))]
    {
        wasm_runtime::remaining_bytes()
    }
    #[cfg(not(all(target_arch = "wasm32", not(test))))]
    {
        64 * 1024 * 1024
    }
}

/// Pre-flight zero-allocation arena headroom guard for adversarial dense HTML payloads (`VUX-STRESS-07`).
///
/// Rejects element bombs (`> 12,000` opening tags or estimated transient DOM+BSP footprint exceeding
/// available `.bss` arena headroom) with `Err(WASM_ERR_OOM)` (`-12`) BEFORE any `unreachable` trap.
pub fn preflight_html_arena_headroom(html_str: &str, remaining_bytes: usize) -> Result<(), i32> {
    const MAX_WASM_HTML_OPEN_TAGS: usize = 12_000;
    const BYTES_PER_ELEMENT_EST: usize = 4_096;
    const SAFETY_RESERVE_BYTES: usize = 4 * 1024 * 1024;
    let bytes = html_str.as_bytes();
    let mut open_tags = 0usize;
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        if bytes[i] == b'<' {
            let next = bytes[i + 1];
            if next.is_ascii_alphabetic() {
                open_tags += 1;
                if open_tags > MAX_WASM_HTML_OPEN_TAGS {
                    return Err(WASM_ERR_OOM);
                }
            }
        }
        i += 1;
    }
    let estimated = open_tags
        .saturating_mul(BYTES_PER_ELEMENT_EST)
        .saturating_add(SAFETY_RESERVE_BYTES);
    if estimated > remaining_bytes {
        return Err(WASM_ERR_OOM);
    }
    Ok(())
}

/// WASM C ABI export: returns the last structured ABI error code (`0` = OK, `-12` = OOM, `-22` = invalid input).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_last_error_code() -> i32 {
    LAST_ERROR_CODE.load(Ordering::Acquire)
}

/// WASM C ABI export: returns remaining unallocated headroom in the 64 MiB `.bss` linear-memory arena.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_arena_remaining_bytes() -> u32 {
    arena_remaining().min(u32::MAX as usize) as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_vs_ptr() -> u32 {
    TESS_VERTEX_SHADER_300_ES.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_vs_len() -> u32 {
    TESS_VERTEX_SHADER_300_ES.len() as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_fs_ptr() -> u32 {
    TESS_FRAGMENT_SHADER_300_ES.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_fs_len() -> u32 {
    TESS_FRAGMENT_SHADER_300_ES.len() as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_scene_ptr() -> u32 {
    STUDIO_SCENE_WORDS.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_ui_ptr() -> u32 {
    STUDIO_UI_WORDS.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_splat_ptr() -> u32 {
    STUDIO_SPLAT_WORDS.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_meta_ptr() -> u32 {
    STUDIO_META_WORDS.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_hitzones_ptr() -> u32 {
    STUDIO_HITZONE_WORDS.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_hitzone_labels_ptr() -> u32 {
    STUDIO_HITZONE_LABELS.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_sor_json_ptr() -> u32 {
    STUDIO_SOR_BUF.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_sor_json_len() -> u32 {
    STUDIO_SOR_LEN.load(Ordering::Relaxed)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_active_preset_ptr() -> u32 {
    STUDIO_ACTIVE_PRESET_BUF.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_active_preset_len() -> u32 {
    STUDIO_ACTIVE_PRESET_LEN.load(Ordering::Relaxed)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_html_buf_ptr() -> u32 {
    STUDIO_HTML_BUF.as_ptr() as usize as u32
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_html_buf_cap() -> u32 {
    MAX_STUDIO_HTML_BYTES as u32
}

/// Validates and activates UTF-8 HTML bytes previously written into `wasm_studio_html_buf_ptr()`.
/// Returns compiled `RenderPrimitive` count (`> 0` on success, `0` on invalid UTF-8 / OOM / compile error,
/// with structured error code available via `wasm_last_error_code()`).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_load_html(len: u32, rev: u32) -> u32 {
    LAST_ERROR_CODE.store(WASM_ERR_OK, Ordering::Release);
    let clamped = (len as usize).min(MAX_STUDIO_HTML_BYTES);
    let mark = arena_mark();
    let prim_count = {
        let mut bytes = Vec::with_capacity(clamped);
        for slot in &STUDIO_HTML_BUF[..clamped] {
            bytes.push(slot.load(Ordering::Relaxed));
        }
        // If input was truncated at MAX_STUDIO_HTML_BYTES mid-UTF-8 char, back up to valid prefix!
        let valid_len = match core::str::from_utf8(&bytes) {
            Ok(_) => bytes.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => 0,
        };
        if valid_len > 0
            && let Ok(html_str) = core::str::from_utf8(&bytes[..valid_len])
            && !html_str.trim().is_empty()
        {
            if let Err(err_code) = preflight_html_arena_headroom(html_str, arena_remaining()) {
                LAST_ERROR_CODE.store(err_code, Ordering::Release);
                0
            } else {
                let vp = Viewport::new(720, 440, 1.0, 8);
                match compile_html_to_scene(html_str, vp, 0.0) {
                    Ok(scene) => {
                        STUDIO_HTML_LEN.store(valid_len as u32, Ordering::Relaxed);
                        STUDIO_HTML_REV.store(rev.max(1), Ordering::Relaxed);
                        let mut st = load_studio_state();
                        st.live_html_rev = rev.max(1);
                        st.live_dom_nodes = scene.dom.nodes.len() as u32;
                        st.live_aria_nodes = scene.aria_tree.nodes.len() as u32;
                        store_studio_state(&st);
                        scene
                            .primitives
                            .len()
                            .saturating_add(scene.top_layer_primitives.len()) as u32
                    }
                    Err(_) => {
                        LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
                        0
                    }
                }
            }
        } else {
            LAST_ERROR_CODE.store(WASM_ERR_INVALID_INPUT, Ordering::Release);
            0
        }
    };
    arena_reset(mark);
    prim_count
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_init(depth_bits: u32, wasm_imports: u32) {
    arena_reset(0);
    {
        let st = StudioState {
            depth_bits,
            wasm_imports,
            ..StudioState::default()
        };
        store_studio_state(&st);
        let sess = ScreenBuilderSession::from_preset(0);
        let _ = try_write_sor_session_to_bss(&sess, &st);
        STUDIO_DRAG_KIND.store(0, Ordering::Relaxed);
        STUDIO_UI_CACHE_VALID.store(0, Ordering::Relaxed);
        STUDIO_UI_CACHE_GEN.store(0, Ordering::Relaxed);
        STUDIO_UI_CACHE_HITS.store(0, Ordering::Relaxed);
    }
    arena_reset(0);
    STUDIO_META_WORDS[53].store(arena_mark() as u32, Ordering::Relaxed);
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_load_preset(preset_idx: u32) -> u32 {
    arena_reset(0);
    let node_cnt = {
        let mut st = load_studio_state();
        let sess = ScreenBuilderSession::apply_preset(&mut st, preset_idx);
        let cnt = sess.graph.nodes.len() as u32;
        let _ = try_write_sor_session_to_bss(&sess, &st);
        store_studio_state(&st);
        cnt
    };
    arena_reset(0);
    STUDIO_META_WORDS[53].store(arena_mark() as u32, Ordering::Relaxed);
    node_cnt
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_set_builder_mode(mode: u32) {
    let mut st = load_studio_state();
    st.builder_mode = mode % 3;
    st.builder_active = true;
    st.scene_index = 5;
    store_studio_state(&st);
    sync_builder_meta_words(&st);
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_set_preview_target(target_idx: u32) {
    let mark = arena_mark();
    {
        let mut st = load_studio_state();
        st.preview_target = target_idx % 6;
        st.builder_active = true;
        st.scene_index = 5;
        let mut sess = load_builder_session_from_bss(&st);
        sess.refresh_diagnostics(&st);
        write_sor_diagnostics_to_bss(&sess);
        store_studio_state(&st);
        sync_builder_meta_words(&st);
    }
    arena_reset(mark);
    STUDIO_META_WORDS[53].store(arena_mark() as u32, Ordering::Relaxed);
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_pointer_down(mx: f32, my: f32) -> u32 {
    let mark = arena_mark();
    let cur = {
        let mut st = load_studio_state();
        let prev_st = st;
        let mut sess = load_builder_session_from_bss(&st);
        let c = studio_pointer_down_with_builder(&mut st, mx, my, Some(&mut sess));
        persist_drag_op(&sess);
        if sess.sor_dirty {
            if !try_write_sor_session_to_bss(&sess, &st) {
                st = prev_st;
                STUDIO_DRAG_KIND.store(0, Ordering::Relaxed);
                let prev_sess = load_builder_session_from_bss(&st);
                write_sor_diagnostics_to_bss(&prev_sess);
                sync_builder_meta_words(&st);
            }
        } else {
            write_sor_diagnostics_to_bss(&sess);
            sync_builder_meta_words(&st);
        }
        store_studio_state(&st);
        c
    };
    arena_reset(mark);
    STUDIO_META_WORDS[53].store(arena_mark() as u32, Ordering::Relaxed);
    cur
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_pointer_move(mx: f32, my: f32) -> u32 {
    let mark = arena_mark();
    let cur = {
        let mut st = load_studio_state();
        if STUDIO_DRAG_KIND.load(Ordering::Relaxed) != 0 {
            let prev_st = st;
            let mut sess = load_builder_session_from_bss(&st);
            restore_drag_op(&mut sess);
            let c = studio_pointer_move_with_builder(&mut st, mx, my, Some(&mut sess));
            persist_drag_op(&sess);
            if sess.sor_dirty && !try_write_sor_session_to_bss(&sess, &st) {
                st = prev_st;
                STUDIO_DRAG_KIND.store(0, Ordering::Relaxed);
                let prev_sess = load_builder_session_from_bss(&st);
                write_sor_diagnostics_to_bss(&prev_sess);
                sync_builder_meta_words(&st);
            }
            store_studio_state(&st);
            c
        } else {
            let c = studio_pointer_move_with_builder(&mut st, mx, my, None);
            store_studio_state(&st);
            c
        }
    };
    arena_reset(mark);
    STUDIO_META_WORDS[53].store(arena_mark() as u32, Ordering::Relaxed);
    cur
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_pointer_up() {
    let mut st = load_studio_state();
    STUDIO_DRAG_KIND.store(0, Ordering::Relaxed);
    studio_pointer_up_with_builder(&mut st, None);
    store_studio_state(&st);
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_wheel(delta_y: f32) {
    let mut st = load_studio_state();
    studio_wheel(&mut st, delta_y);
    store_studio_state(&st);
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_key_down(ascii: u32) {
    let mark = arena_mark();
    {
        let mut st = load_studio_state();
        let prev_st = st;
        let mut sess = load_builder_session_from_bss(&st);
        studio_key_down_with_builder(&mut st, ascii, Some(&mut sess));
        if sess.sor_dirty {
            if !try_write_sor_session_to_bss(&sess, &st) {
                st = prev_st;
                let prev_sess = load_builder_session_from_bss(&st);
                write_sor_diagnostics_to_bss(&prev_sess);
                sync_builder_meta_words(&st);
            }
        } else {
            write_sor_diagnostics_to_bss(&sess);
            sync_builder_meta_words(&st);
        }
        store_studio_state(&st);
    }
    arena_reset(mark);
    STUDIO_META_WORDS[53].store(arena_mark() as u32, Ordering::Relaxed);
}

/// Deterministic state parameter setter for interactive scripting & Playwright proofs.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_set_param(key: u32, val_bits: u32) {
    let mark = arena_mark();
    {
        let mut st = load_studio_state();
        match key {
            0 => st.render_mode = val_bits % 3,
            1 => {
                st.scene_index = val_bits % STUDIO_SCENE_COUNT;
                st.builder_active = st.scene_index == 5;
                if st.scene_index == 6 {
                    st.show_splats = true;
                }
            }
            2 => st.tess_level = val_bits.clamp(1, 4),
            3 => st.auto_orbit = val_bits != 0,
            4 => st.yaw = clamp_finite_f32_shim(f32::from_bits(val_bits), -1000.0, 1000.0, 0.36),
            5 => st.pitch = clamp_finite_f32_shim(f32::from_bits(val_bits), -1.25, 1.25, 0.22),
            6 => st.anim_time = clamp_finite_f32_shim(f32::from_bits(val_bits), -10000.0, 10000.0, 0.0),
            7 => st.show_bsp_planes = val_bits != 0,
            8 => st.wire_all_tris = val_bits != 0,
            9 => st.zoom = clamp_finite_f32_shim(f32::from_bits(val_bits), 0.5, 6.0, 1.0),
            10 => {
                st.stiefel_t = clamp_finite_f32_shim(
                    f32::from_bits(val_bits),
                    0.0,
                    core::f32::consts::TAU,
                    0.45,
                )
            }
            11 => st.wire_width = clamp_finite_f32_shim(f32::from_bits(val_bits), 0.8, 2.6, 1.35),
            12 => st.shader_preset = val_bits % SHADER_PRESET_COUNT,
            13 => st.font_style = val_bits % VECTOR_FONT_COUNT,
            14 => st.flatten_2d = val_bits != 0,
            15 => st.z_explode = clamp_finite_f32_shim(f32::from_bits(val_bits), 0.15, 3.0, 1.35),
            16 => st.show_aria = val_bits != 0,
            17 => {
                st.builder_mode = val_bits % 3;
                st.builder_active = true;
                st.scene_index = 5;
            }
            18 => {
                st.preview_target = val_bits % 6;
                st.builder_active = true;
                st.scene_index = 5;
                let mut sess = load_builder_session_from_bss(&st);
                sess.refresh_diagnostics(&st);
                write_sor_diagnostics_to_bss(&sess);
            }
            19 => {
                st.builder_active = val_bits != 0;
                if st.builder_active {
                    st.scene_index = 5;
                }
            }
            20 => st.show_splats = val_bits != 0,
            21 => st.show_grid = val_bits != 0,
            22 => st.halation_on = val_bits != 0,
            _ => {}
        }
        store_studio_state(&st);
        sync_builder_meta_words(&st);
    }
    arena_reset(mark);
    STUDIO_META_WORDS[53].store(arena_mark() as u32, Ordering::Relaxed);
}

/// Renders one complete deterministic pure-vector frame into static zero-copy `.bss` buffers
/// and resets the bump arena immediately after dropping all transient frame `Vec`s (`0 B` leak!).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_studio_render_frame(width: f32, height: f32, dt_sec: f32) -> u32 {
    let mark = arena_mark();
    let total_tris = {
        let mut st = load_studio_state();
        let mut ui_cache_meta = load_ui_static_cache();
        let in_builder = st.builder_active || st.scene_index == 5;
        let out = if in_builder {
            let mut sess = load_builder_session_from_bss(&st);
            let frame = studio_render_frame_with_ui_cache(
                &mut st,
                width,
                height,
                dt_sec,
                None,
                Some(&mut sess),
                Some(&mut ui_cache_meta),
            );
            write_sor_diagnostics_to_bss(&sess);
            frame
        } else if st.scene_index == 4 {
            let html_bytes = read_staged_html_bytes();
            let html_str = core::str::from_utf8(&html_bytes).unwrap_or(DEFAULT_STUDIO_LIVE_HTML);
            let vp_html = Viewport::new(720, 440, 1.0, 8);
            match compile_html_to_scene(html_str, vp_html, st.anim_time as f64) {
                Ok(ir) => {
                    let rev = STUDIO_HTML_REV.load(Ordering::Relaxed);
                    let live_in = LiveHtmlSceneInput {
                        primitives: &ir.primitives,
                        top_layer_primitives: &ir.top_layer_primitives,
                        dynamic_slabs: &ir.dynamic_slabs,
                        positioned_glyphs: &ir.positioned_glyphs,
                        glyph_runs: &ir.glyph_runs,
                        gradient_stops: &ir.gradient_stops,
                        contour_segs: &ir.contour_segs,
                        background: ir.background,
                        layout_width: 720.0,
                        layout_height: 440.0,
                        bsp_max_depth: ir.bsp_static.max_depth as u32,
                        dom_node_count: ir.dom.nodes.len() as u32,
                        aria_node_count: ir.aria_tree.nodes.len() as u32,
                        rev,
                    };
                    studio_render_frame_with_ui_cache(
                        &mut st,
                        width,
                        height,
                        dt_sec,
                        Some(&live_in),
                        None,
                        Some(&mut ui_cache_meta),
                    )
                }
                Err(_) => {
                    studio_render_frame_with_ui_cache(
                        &mut st,
                        width,
                        height,
                        dt_sec,
                        None,
                        None,
                        Some(&mut ui_cache_meta),
                    )
                }
            }
        } else {
            studio_render_frame_with_ui_cache(
                &mut st,
                width,
                height,
                dt_sec,
                None,
                None,
                Some(&mut ui_cache_meta),
            )
        };

        const FLOATS_PER_TRI: usize = 54;
        let written_scene_tris = (out.scene.data.len().min(MAX_STUDIO_SCENE_F32) / FLOATS_PER_TRI) as u32;
        let scene_len = (written_scene_tris as usize) * FLOATS_PER_TRI;
        for (i, &f) in out.scene.data[..scene_len].iter().enumerate() {
            STUDIO_SCENE_WORDS[i].store(f.to_bits(), Ordering::Relaxed);
        }

        let written_splat_count =
            (out.splats.len().min(MAX_STUDIO_SPLAT_F32) / STUDIO_SPLAT_STRIDE_F32) as u32;
        let splat_len = (written_splat_count as usize) * STUDIO_SPLAT_STRIDE_F32;
        for (i, &f) in out.splats[..splat_len].iter().enumerate() {
            STUDIO_SPLAT_WORDS[i].store(f.to_bits(), Ordering::Relaxed);
        }

        let (
            ui_len,
            written_ui_tris,
            ui_static_floats,
            ui_dyn_floats,
            ui_static_gen,
            ui_cache_hits_total,
        ) = if out.ui_cache_hit {
            let base = (out.ui_static_floats as usize).min(MAX_STUDIO_UI_F32);
            let avail = MAX_STUDIO_UI_F32.saturating_sub(base);
            let dyn_tris = out.ui.data.len().min(avail) / FLOATS_PER_TRI;
            let dyn_len = dyn_tris * FLOATS_PER_TRI;
            for (i, &f) in out.ui.data[..dyn_len].iter().enumerate() {
                STUDIO_UI_WORDS[base + i].store(f.to_bits(), Ordering::Relaxed);
            }
            let total_len = base + dyn_len;
            let total_tris_ui = ((base / FLOATS_PER_TRI) + dyn_tris) as u32;
            let cache_gen = STUDIO_UI_CACHE_GEN.load(Ordering::Relaxed);
            let hits = STUDIO_UI_CACHE_HITS.fetch_add(1, Ordering::Relaxed).saturating_add(1);
            (
                total_len,
                total_tris_ui,
                base as u32,
                dyn_len as u32,
                cache_gen,
                hits,
            )
        } else {
            let total_tris_ui = (out.ui.data.len().min(MAX_STUDIO_UI_F32) / FLOATS_PER_TRI) as u32;
            let total_len = (total_tris_ui as usize) * FLOATS_PER_TRI;
            for (i, &f) in out.ui.data[..total_len].iter().enumerate() {
                STUDIO_UI_WORDS[i].store(f.to_bits(), Ordering::Relaxed);
            }
            let sf = (out.ui_static_floats as usize).min(total_len) as u32;
            let df = (total_len as u32).saturating_sub(sf);
            let cacheable = out.ui.data.len() <= MAX_STUDIO_UI_F32
                && (out.ui_static_floats as usize) <= total_len;
            store_ui_static_cache(&out.ui_static_meta, cacheable);
            let cache_gen = STUDIO_UI_CACHE_GEN.fetch_add(1, Ordering::Relaxed).saturating_add(1);
            let hits = STUDIO_UI_CACHE_HITS.load(Ordering::Relaxed);
            (total_len, total_tris_ui, sf, df, cache_gen, hits)
        };

        STUDIO_META_WORDS[94].store(ui_static_floats, Ordering::Relaxed);
        STUDIO_META_WORDS[95].store(ui_dyn_floats, Ordering::Relaxed);
        STUDIO_META_WORDS[96].store(ui_static_gen, Ordering::Relaxed);
        STUDIO_META_WORDS[97].store(u32::from(out.ui_cache_hit), Ordering::Relaxed);
        STUDIO_META_WORDS[98].store(ui_cache_hits_total, Ordering::Relaxed);
        STUDIO_META_WORDS[99].store(written_splat_count, Ordering::Relaxed);
        STUDIO_META_WORDS[100].store(u32::from(st.show_splats), Ordering::Relaxed);
        STUDIO_META_WORDS[101].store(u32::from(st.show_grid), Ordering::Relaxed);
        STUDIO_META_WORDS[102].store(u32::from(st.halation_on), Ordering::Relaxed);
        for i in 0..3 {
            STUDIO_META_WORDS[103 + i].store(out.cam_right[i].to_bits(), Ordering::Relaxed);
            STUDIO_META_WORDS[106 + i].store(out.cam_up[i].to_bits(), Ordering::Relaxed);
            STUDIO_META_WORDS[109 + i].store(out.cam_fwd[i].to_bits(), Ordering::Relaxed);
        }
        STUDIO_META_WORDS[112].store(out.tan_half[0].to_bits(), Ordering::Relaxed);
        STUDIO_META_WORDS[113].store(out.tan_half[1].to_bits(), Ordering::Relaxed);

        for (i, &f) in out.mvp_3d.iter().enumerate() {
            STUDIO_META_WORDS[i].store(f.to_bits(), Ordering::Relaxed);
        }
        for (i, &f) in out.mvp_ui.iter().enumerate() {
            STUDIO_META_WORDS[16 + i].store(f.to_bits(), Ordering::Relaxed);
        }
        for (i, &f) in out.eye_3d.iter().enumerate() {
            STUDIO_META_WORDS[32 + i].store(f.to_bits(), Ordering::Relaxed);
        }
        STUDIO_META_WORDS[35].store(scene_len as u32, Ordering::Relaxed);
        STUDIO_META_WORDS[36].store(ui_len as u32, Ordering::Relaxed);
        STUDIO_META_WORDS[37].store(written_scene_tris, Ordering::Relaxed);
        STUDIO_META_WORDS[38].store(written_ui_tris, Ordering::Relaxed);
        STUDIO_META_WORDS[39].store(st.last_opaque_tris, Ordering::Relaxed);
        STUDIO_META_WORDS[40].store(st.last_trans_tris, Ordering::Relaxed);
        STUDIO_META_WORDS[41].store(st.last_glyph_tris, Ordering::Relaxed);
        STUDIO_META_WORDS[42].store(out.bsp_max_depth, Ordering::Relaxed);
        STUDIO_META_WORDS[43].store(st.render_mode, Ordering::Relaxed);
        STUDIO_META_WORDS[44].store(st.scene_index, Ordering::Relaxed);
        STUDIO_META_WORDS[45].store(st.tess_level, Ordering::Relaxed);
        STUDIO_META_WORDS[46].store(u32::from(st.wire_all_tris), Ordering::Relaxed);
        STUDIO_META_WORDS[47].store(u32::from(st.show_bsp_planes), Ordering::Relaxed);
        STUDIO_META_WORDS[48].store(u32::from(st.auto_orbit), Ordering::Relaxed);
        STUDIO_META_WORDS[49].store(st.wire_width.to_bits(), Ordering::Relaxed);

        let hz_cnt = out.hit_zones.len().min(MAX_STUDIO_HITZONES);
        STUDIO_META_WORDS[50].store(hz_cnt as u32, Ordering::Relaxed);
        for (i, z) in out.hit_zones[..hz_cnt].iter().enumerate() {
            let o = i * 6;
            STUDIO_HITZONE_WORDS[o].store(z.id, Ordering::Relaxed);
            STUDIO_HITZONE_WORDS[o + 1].store(z.kind, Ordering::Relaxed);
            STUDIO_HITZONE_WORDS[o + 2].store(z.x.to_bits(), Ordering::Relaxed);
            STUDIO_HITZONE_WORDS[o + 3].store(z.y.to_bits(), Ordering::Relaxed);
            STUDIO_HITZONE_WORDS[o + 4].store(z.w.to_bits(), Ordering::Relaxed);
            STUDIO_HITZONE_WORDS[o + 5].store(z.h.to_bits(), Ordering::Relaxed);

            let lbl_bytes = widget_label(z.id).as_bytes();
            let lbl_len = lbl_bytes.len().min(HITZONE_LABEL_STRIDE);
            let loff = i * HITZONE_LABEL_STRIDE;
            for (j, &b) in lbl_bytes[..lbl_len].iter().enumerate() {
                STUDIO_HITZONE_LABELS[loff + j].store(b, Ordering::Relaxed);
            }
            for j in lbl_len..HITZONE_LABEL_STRIDE {
                STUDIO_HITZONE_LABELS[loff + j].store(0, Ordering::Relaxed);
            }
        }

        STUDIO_META_WORDS[51].store(st.frame_count, Ordering::Relaxed);
        #[cfg(all(target_arch = "wasm32", not(test)))]
        STUDIO_META_WORDS[52].store(wasm_runtime::peak_bytes(), Ordering::Relaxed);
        #[cfg(not(all(target_arch = "wasm32", not(test))))]
        STUDIO_META_WORDS[52].store(0, Ordering::Relaxed);

        for i in 0..8 {
            let word = u32::from_le_bytes([
                out.frame_sha256[i * 4],
                out.frame_sha256[i * 4 + 1],
                out.frame_sha256[i * 4 + 2],
                out.frame_sha256[i * 4 + 3],
            ]);
            STUDIO_META_WORDS[54 + i].store(word, Ordering::Relaxed);
        }

        STUDIO_META_WORDS[62].store(st.shader_preset, Ordering::Relaxed);
        STUDIO_META_WORDS[63].store(st.font_style, Ordering::Relaxed);
        STUDIO_META_WORDS[64].store(u32::from(st.flatten_2d), Ordering::Relaxed);
        STUDIO_META_WORDS[65].store(st.z_explode.to_bits(), Ordering::Relaxed);
        STUDIO_META_WORDS[66].store(st.live_html_rev, Ordering::Relaxed);
        STUDIO_META_WORDS[67].store(st.live_dom_nodes, Ordering::Relaxed);
        STUDIO_META_WORDS[68].store(st.live_aria_nodes, Ordering::Relaxed);
        STUDIO_META_WORDS[69].store(st.anim_time.to_bits(), Ordering::Relaxed);
        STUDIO_META_WORDS[70].store(u32::from(out.sort_bypassed), Ordering::Relaxed);
        STUDIO_META_WORDS[71].store(out.scene.opaque_tris, Ordering::Relaxed);
        STUDIO_META_WORDS[72].store(out.scene.trans_tris, Ordering::Relaxed);
        STUDIO_META_WORDS[73].store(u32::from(st.show_aria), Ordering::Relaxed);

        sync_builder_meta_words(&st);
        store_studio_state(&st);
        out.scene.tri_count.saturating_add(st.last_ui_tris)
    };
    arena_reset(mark);
    STUDIO_META_WORDS[53].store(arena_mark() as u32, Ordering::Relaxed);
    total_tris
}

// ============================================================================
// Phase 1 Perceptual Depth Cross-ISA Bit-Exact Determinism Digest (`VUX-SPEC-06`)
// ============================================================================

static PERCEPTUAL_DIGEST_BUF: [AtomicU8; 32] = [const { AtomicU8::new(0) }; 32];

/// Runs the canonical Phase 1 perceptual depth, easing, spline, `r3`, and render bridge
/// workload (`VUX-SPEC-06` Epic E10) and returns its deterministic FIPS 180-4 SHA-256 digest.
pub fn run_perceptual_digest() -> Result<[u8; 32], VuxError> {
    use vux_math::{
        BACK_OUT_DEFAULT_OVERSHOOT, ConformanceTier, DiffuminationParams, DiffuminationParamsQ16,
        EasingCurve, EffectiveDisplay, EffectiveDisplayQ16, EnvelopeCurve, MotionProfile,
        ParallaxParams, ParallaxParamsQ16, SpringEasing, compute_parallax, compute_parallax_q16,
        exp_neg_q16, format_r3_buf, resolve_motion_profile, sample_diffumination,
        sample_diffumination_q16, sample_easing, sample_envelope, sample_spring_easing,
        sample_uniform_cardinal_spline_vec3,
    };
    use vux_render::{
        PerceptualSceneConfig, RuntimeTarget, preset_app_inspector, project_screen_with_perceptual,
    };

    let mut h = Sha256Hasher::new();

    // 1. All 8 K-P-4 lattice rows
    let kp4 = [
        (false, MotionProfile::Full, None),
        (false, MotionProfile::Reduce, None),
        (false, MotionProfile::Still, None),
        (true, MotionProfile::Full, None),
        (false, MotionProfile::Full, Some(MotionProfile::Still)),
        (false, MotionProfile::Reduce, Some(MotionProfile::Full)),
        (true, MotionProfile::Full, Some(MotionProfile::Full)),
        (true, MotionProfile::Still, None),
    ];
    for (ua, app, ov) in kp4 {
        h.update(&[resolve_motion_profile(ua, app, ov) as u8]);
    }

    // 2. EffectiveDisplay f64 + Q16 across 5 display classes
    let eds = [
        EffectiveDisplay::new(128.0, 64.0, 128.0, 250.0, 2.2, MotionProfile::Full)?,
        EffectiveDisplay::phone(MotionProfile::Full),
        EffectiveDisplay::desktop(MotionProfile::Full),
        EffectiveDisplay::tv(MotionProfile::Reduce),
        EffectiveDisplay::xr(MotionProfile::Still),
    ];
    for ed in eds {
        h.update(&ed.theta_1_rad()?.to_le_bytes());
        h.update(&ed.r_max_ed()?.to_le_bytes());
    }
    let q_ed = EffectiveDisplayQ16::default();
    h.update(&q_ed.r_max_q16()?.0.to_le_bytes());

    // 3. Beer-Lambert diffumination & parallax (f64 + Q16) across Full/Reduce/Still
    let dp = DiffuminationParams::default();
    let pp = ParallaxParams::default();
    for profile in [MotionProfile::Full, MotionProfile::Reduce, MotionProfile::Still] {
        let ed = EffectiveDisplay::desktop(profile);
        for &z in &[-60.0_f64, 0.0, 50.0, 100.0, 150.0] {
            let ds = sample_diffumination(&ed, &dp, z)?;
            h.update(&ds.alpha_air.to_le_bytes());
            h.update(&ds.r_blur.to_le_bytes());
            h.update(&ds.sigma_air.to_le_bytes());
            h.update(&[u8::from(ds.out_of_scene_depth)]);

            let ps = compute_parallax(&ed, &pp, z, 300.0, -150.0)?;
            h.update(&ps.dx.to_le_bytes());
            h.update(&ps.dy.to_le_bytes());
            h.update(&[u8::from(ps.excessive_parallax)]);

            let mut buf = [0u8; 32];
            h.update(format_r3_buf(ds.alpha_air, &mut buf)?.as_bytes());
            h.update(format_r3_buf(ps.dx, &mut buf)?.as_bytes());
        }
    }
    let sq = sample_diffumination_q16(&q_ed, &DiffuminationParamsQ16::default(), Q16::from_int(50))?;
    h.update(&sq.alpha_air.0.to_le_bytes());
    h.update(&sq.r_blur.0.to_le_bytes());
    h.update(&sq.sigma_air.0.to_le_bytes());
    h.update(&exp_neg_q16(Q16::from_int(2))?.0.to_le_bytes());
    let pq = compute_parallax_q16(
        &q_ed,
        &ParallaxParamsQ16 {
            focus_z: Q16_ZERO,
            camera_to_focus_zc: Q16::from_int(600),
            gain: Q16_ONE,
        },
        Q16::from_int(-60),
        Q16::from_int(300),
        Q16::from_int(-150),
    )?;
    h.update(&pq.dx.0.to_le_bytes());
    h.update(&pq.dy.0.to_le_bytes());

    // 4. All canonical easings, springs, envelopes & uniform cardinal spline
    let curves = [
        EasingCurve::Linear,
        EasingCurve::CubicInOut,
        EasingCurve::Cosine,
        EasingCurve::SmootherStep,
        EasingCurve::QuinticHermite { m0: 0.5, m1: 1.5 },
        EasingCurve::BackOut {
            overshoot: BACK_OUT_DEFAULT_OVERSHOOT,
        },
        EasingCurve::ElasticOut,
    ];
    for c in curves {
        for &t in &[0.0_f64, 0.25, 0.5, 0.75, 1.0] {
            h.update(&sample_easing(c, t)?.to_le_bytes());
        }
    }
    for sp in [
        SpringEasing::Critical {
            omega0: 14.0,
            duration_s: 0.5,
        },
        SpringEasing::Damped {
            omega0: 18.0,
            zeta: 0.5,
            duration_s: 0.6,
        },
    ] {
        for &t in &[0.0_f64, 0.35, 0.7, 1.0] {
            h.update(&sample_spring_easing(sp, t)?.to_le_bytes());
        }
    }
    for env in [EnvelopeCurve::Triangle, EnvelopeCurve::HalfSine] {
        for &t in &[0.0_f64, 0.25, 0.5, 1.0] {
            h.update(&sample_envelope(env, t)?.to_le_bytes());
        }
    }
    let sp_pt = sample_uniform_cardinal_spline_vec3(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 2.0, 3.0),
        Vec3::new(3.0, 4.0, 5.0),
        Vec3::new(4.0, 6.0, 7.0),
        0.375,
    )?;
    h.update(&sp_pt.x.to_le_bytes());
    h.update(&sp_pt.y.to_le_bytes());
    h.update(&sp_pt.z.to_le_bytes());

    // 5. vux-render perceptual bridge + R-14 ARIA preservation
    let graph = preset_app_inspector();
    let cfg = PerceptualSceneConfig {
        conformance_tier: ConformanceTier::Certified,
        ed: EffectiveDisplay::desktop(MotionProfile::Full),
        diffumination: DiffuminationParams {
            focus_z: 100.0,
            depth_extent: 100.0,
            slider_t: 0.56,
        },
        parallax: ParallaxParams::default(),
        ua_prefers_reduced: false,
        motion_override: None,
    };
    let (proj, perc) =
        project_screen_with_perceptual(&graph, RuntimeTarget::AppUi, 0.0, 0, &cfg, 100.0, -50.0)?;
    h.update(perc.conformance_tier.as_str().as_bytes());
    h.update(&(proj.aria_tree.nodes.len() as u32).to_le_bytes());
    for eff in &perc.effects {
        h.update(&eff.alpha_air.to_le_bytes());
        h.update(&eff.r_blur.to_le_bytes());
        h.update(&eff.parallax_dx.to_le_bytes());
    }

    Ok(h.finalize())
}

/// Exported WASM entrypoint executing the Phase 1 perceptual cross-ISA digest (`1` = success).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_run_perceptual_digest() -> u32 {
    let mark = arena_mark();
    let ok = match run_perceptual_digest() {
        Ok(digest) => {
            for (i, &b) in digest.iter().enumerate() {
                PERCEPTUAL_DIGEST_BUF[i].store(b, Ordering::Relaxed);
            }
            1
        }
        Err(_) => 0,
    };
    arena_reset(mark);
    ok
}

/// Exported byte accessor (`0..32`) for the Phase 1 perceptual SHA-256 digest.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_perceptual_digest_byte(idx: u32) -> u8 {
    let i = idx as usize;
    if i < PERCEPTUAL_DIGEST_BUF.len() {
        PERCEPTUAL_DIGEST_BUF[i].load(Ordering::Relaxed)
    } else {
        0
    }
}

// ============================================================================
// Phase 2 Layout, R-07-FIX Ellipsis & Peer NRE Cross-ISA Digest (`VUX-SPEC-06`)
// ============================================================================

static NRE_PARITY_DIGEST_BUF: [AtomicU8; 32] = [const { AtomicU8::new(0) }; 32];

/// Runs the canonical Phase 2 `R-07-FIX` ellipsis, `hpanels`/`clip`/`<_paint` layout,
/// peer NRE, and `SvgPathBackend` parity workload (`VUX-SPEC-06` Epic E11) and returns
/// its deterministic FIPS 180-4 SHA-256 digest.
pub fn run_nre_parity_digest() -> Result<[u8; 32], VuxError> {
    use alloc::string::String;
    use vux_font::{OverflowPolicy, VuxFontMetrics, truncate_with_ellipsis, width_est_upper_bound};
    use vux_math::{
        ConformanceTier, DiffuminationParams, EffectiveDisplay, MotionProfile, ParallaxParams,
    };
    use vux_render::{
        NreDocument, NreEngine, NreNode, NreNodeKind, PaddingRect, PerceptualSceneConfig,
        WidthSpec, render_nre_document_with_svg_peer,
    };

    let mut h = Sha256Hasher::new();

    // 1. R-07-FIX ellipsis across bold weight 900 + scripts + R-08 width_est
    let bold = FontStyle {
        weight: 900,
        ..FontStyle::default()
    };
    let metrics = VuxFontMetrics::new(bold, 16.0).map_err(|_| VuxError::InvalidDimension)?;
    for s in [
        "VectorUX Analytical Precision Engine",
        "AVAVAVAVAVAV L'apostrophe bold kern",
        "Hello שלום العربية 日本語 2026",
    ] {
        let out = truncate_with_ellipsis(s, 140.0, OverflowPolicy::Ellipsis, &metrics)
            .map_err(|_| VuxError::InvalidDimension)?;
        h.update(out.text.as_bytes());
        h.update(&(out.retained_graphemes as u32).to_le_bytes());
        h.update(&out.measured_width_ed.to_le_bytes());
        let est = width_est_upper_bound(s, 16.0, bold.tracking)?;
        h.update(&est.to_le_bytes());
    }

    // 2. HPanels + Clip + <_paint + Beer-Lambert + Parallax + R-14 peer parity
    let mut root = NreNode::container("root-hp", NreNodeKind::HPanels);
    root.padding = PaddingRect::uniform(16.0);
    root.gap = 12.0;
    root.hpanel_weights = vec![
        WidthSpec::Fraction(1.0),
        WidthSpec::Fraction(2.0),
        WidthSpec::Fraction(1.0),
    ];

    let mut left = NreNode::panel("left");
    left.z = 20.0;
    left.text = Some(String::from("DELTA header very long title truncated deterministically"));
    left.role = String::from("region");
    left.name = String::from("Left");

    let mut center = NreNode::panel("center");
    center.z = 110.0; // out-of-scene depth L-3002, alpha_air ~= 0.15, R-14 ariaHidden stays false
    center.overflow = OverflowPolicy::Clip;
    center.padding = PaddingRect::uniform(10.0);
    center.role = String::from("main");
    center.name = String::from("Center");
    let mut clipped_child = NreNode::panel("clipped-child");
    clipped_child.local_offset = (500.0, 0.0);
    clipped_child.width_spec = WidthSpec::Fixed(400.0);
    clipped_child.explicit_height = Some(100.0);
    center.children = vec![clipped_child];

    let mut right = NreNode::panel("right");
    right.z = -15.0; // painted first in <_paint!
    right.text = Some(String::from("Inspector"));
    right.role = String::from("complementary");

    root.children = vec![left, center, right];
    let doc = NreDocument {
        root,
        font_style: bold,
    };

    let cfg = PerceptualSceneConfig {
        conformance_tier: ConformanceTier::Certified,
        ed: EffectiveDisplay::desktop(MotionProfile::Full),
        diffumination: DiffuminationParams::default(),
        parallax: ParallaxParams::default(),
        ua_prefers_reduced: false,
        motion_override: None,
    };

    let nre = NreEngine::evaluate_document(&doc, &cfg, 150.0, -75.0)
        .map_err(|_| VuxError::InvalidDimension)?;
    let peer = render_nre_document_with_svg_peer(&doc, &cfg, 150.0, -75.0)
        .map_err(|_| VuxError::InvalidDimension)?;
    if nre.sha256 != peer.renderer_snapshot.sha256 || !peer.zero_text_tags || !peer.zero_fegaussianblur_tags {
        return Err(VuxError::ChecksumMismatch);
    }

    h.update(&nre.sha256);
    h.update(&peer.renderer_snapshot.sha256);
    h.update(&vux_math::sha256(&peer.svg_bytes));
    Ok(h.finalize())
}

/// Exported WASM entrypoint executing the Phase 2 NRE cross-ISA digest (`1` = success).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_run_nre_parity_digest() -> u32 {
    let mark = arena_mark();
    let ok = match run_nre_parity_digest() {
        Ok(digest) => {
            for (i, &b) in digest.iter().enumerate() {
                NRE_PARITY_DIGEST_BUF[i].store(b, Ordering::Relaxed);
            }
            1
        }
        Err(_) => 0,
    };
    arena_reset(mark);
    ok
}

/// Exported byte accessor (`0..32`) for the Phase 2 NRE cross-ISA SHA-256 digest.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_nre_parity_digest_byte(idx: u32) -> u8 {
    let i = idx as usize;
    if i < NRE_PARITY_DIGEST_BUF.len() {
        NRE_PARITY_DIGEST_BUF[i].load(Ordering::Relaxed)
    } else {
        0
    }
}

// ============================================================================
// Phase 3 87-Pattern HCI Engine, App F Policy & Presentron PTC Cross-ISA Digest
// ============================================================================

static HCI_PTC_DIGEST_BUF: [AtomicU8; 32] = [const { AtomicU8::new(0) }; 32];

/// Runs the canonical Phase 3 AST `expr`, 87-pattern 3-way bijection (`P5`), live APG
/// runtime + undo, Appendix F `VerificationPolicy`, and Presentron PTC workload
/// (`VUX-SPEC-06` Epic E12) and returns its deterministic FIPS 180-4 SHA-256 digest.
pub fn run_hci_ptc_digest() -> Result<[u8; 32], VuxError> {
    use alloc::boxed::Box;
    use alloc::string::String;
    use vux_html::{
        CANONICAL_87_CATALOG, ExprEnv, HciBinOp, HciExpr, HciRuntime, HciValue, MAX_EXPR_DEPTH,
        PresentronDeck, VerificationPolicy, canonical_hci_release_ledger,
        canonical_hci_state_machines, evaluate_expr, fixture_dense_3x3x2, fixture_rc7_orphan,
        fixture_single_node, verify_three_way_bijection,
    };
    use vux_math::{ConformanceTier, MotionProfile};

    let mut h = Sha256Hasher::new();

    // 1. Zero-eval AST expr engine + depth-bomb defense
    let mut env = ExprEnv::default();
    env.regions.insert(String::from("checked"), String::from("on"));
    env.context.insert(String::from("val"), HciValue::Number(42.0));
    env.attrs.insert(String::from("disabled"), HciValue::Bool(false));
    env.part_counts.insert(String::from("option"), 5);
    env.arg_index = 2;
    let expr = HciExpr::If {
        cond: Box::new(HciExpr::Op {
            op: HciBinOp::And,
            args: vec![
                HciExpr::InState {
                    region: String::from("checked"),
                    state: String::from("on"),
                },
                HciExpr::Not(Box::new(HciExpr::Attr(String::from("disabled")))),
            ],
        }),
        then_br: Box::new(HciExpr::Op {
            op: HciBinOp::Add,
            args: vec![
                HciExpr::Ctx(String::from("val")),
                HciExpr::ArgIndex,
                HciExpr::Count(String::from("option")),
            ],
        }),
        else_br: Box::new(HciExpr::Lit(HciValue::Number(0.0))),
    };
    match evaluate_expr(&expr, &env)? {
        HciValue::Number(v) => h.update(&v.to_le_bytes()),
        _ => return Err(VuxError::ChecksumMismatch),
    }
    let mut bomb = HciExpr::Lit(HciValue::Bool(true));
    for _ in 0..(MAX_EXPR_DEPTH + 4) {
        bomb = HciExpr::Not(Box::new(bomb));
    }
    if evaluate_expr(&bomb, &env).is_ok() {
        return Err(VuxError::ChecksumMismatch);
    }
    h.update(b"bomb_rejected");

    // 2. Full 87 == 87 == 87 three-way bijection (P5) + live APG runtime + undo
    let machines = canonical_hci_state_machines();
    let ledger = canonical_hci_release_ledger();
    let summary = verify_three_way_bijection(&CANONICAL_87_CATALOG, &machines, &ledger)
        .map_err(|_| VuxError::ChecksumMismatch)?;
    for &n in &[
        summary.total_patterns,
        summary.interactive_count,
        summary.structural_count,
        summary.shipped_count,
        summary.ships_inside_count,
        summary.blocked_count,
        summary.wave_a_count,
        summary.wave_b_count,
        summary.wave_c_count,
        summary.machines_validated,
        summary.undo_inverse_verified,
    ] {
        h.update(&(n as u32).to_le_bytes());
    }
    for entry in CANONICAL_87_CATALOG {
        h.update(entry.id.as_bytes());
        h.update(entry.role.unwrap_or("none").as_bytes());
        h.update(entry.spec_anchor.as_bytes());
    }

    // Live switch + checkbox-tri + depth-slider execution & undo
    let sw_m = machines.iter().find(|m| m.pattern == "switch").ok_or(VuxError::InvalidDimension)?;
    let mut sw = HciRuntime::new(sw_m);
    let fired = sw.dispatch_event("toggle", 0)?;
    h.update(&(fired as u32).to_le_bytes());
    for (k, v) in sw.project_host_aria()? {
        h.update(k.as_bytes());
        h.update(v.as_bytes());
    }
    let tri_m = machines
        .iter()
        .find(|m| m.pattern == "checkbox-tri")
        .ok_or(VuxError::InvalidDimension)?;
    let mut tri = HciRuntime::new(tri_m);
    tri.dispatch_event("toggle", 0)?;
    tri.dispatch_event("toggle", 0)?;
    let undone = tri.undo();
    h.update(&[u8::from(undone)]);
    for (k, v) in tri.project_host_aria()? {
        h.update(k.as_bytes());
        h.update(v.as_bytes());
    }
    let sl_m = machines
        .iter()
        .find(|m| m.pattern == "depth-slider")
        .ok_or(VuxError::InvalidDimension)?;
    let mut sl = HciRuntime::new(sl_m);
    sl.dispatch_event("to-max", 0)?;
    sl.dispatch_event("decrement", 0)?;
    if let Some(HciValue::Number(v)) = sl.context_value("value") {
        h.update(&v.to_le_bytes());
    }

    // 3. Appendix F VerificationPolicy + DIR-07 Certified/Compat
    let pol = VerificationPolicy::CANONICAL;
    h.update(&pol.focus_visible_changed_pixels.to_le_bytes());
    h.update(&pol.state_change_pixels.to_le_bytes());
    h.update(&pol.distinct_signature_l1.to_le_bytes());
    h.update(&pol.target_size_min_px.to_le_bytes());
    h.update(&pol.status_persist_ms.to_le_bytes());
    h.update(&[
        u8::from(pol.check_native_field_paint(ConformanceTier::Certified, 0, 0)),
        u8::from(pol.check_native_field_paint(ConformanceTier::Certified, 1, 0)),
        u8::from(pol.check_native_field_paint(ConformanceTier::Compat, 1, 0)),
    ]);

    // 4. Presentron PTC fixtures (dense-3x3x2, rc7-orphan PRES-1105, single-node) + K-P-4
    let dense = fixture_dense_3x3x2()
        .verify_reachability()
        .map_err(|_| VuxError::ChecksumMismatch)?;
    h.update(&(dense.total_slides as u32).to_le_bytes());
    h.update(&(dense.reachable_from_start as u32).to_le_bytes());
    h.update(&[dense.active_axes_mask, u8::from(dense.reach1_pass), u8::from(dense.reach2_pass)]);
    let orphan_err = fixture_rc7_orphan()
        .verify_reachability()
        .err()
        .ok_or(VuxError::ChecksumMismatch)?;
    h.update(orphan_err.code.code().as_bytes());
    let single = fixture_single_node()
        .verify_reachability()
        .map_err(|_| VuxError::ChecksumMismatch)?;
    h.update(&(single.total_slides as u32).to_le_bytes());
    let deck = PresentronDeck {
        slides: fixture_single_node().slides,
        motion_profile: MotionProfile::Full,
        beta_base: 1.9,
        depth_extent: 100.0,
        z_convergence: 250.0,
    };
    let eff_m = deck.effective_motion_profile(true, Some(MotionProfile::Full));
    h.update(eff_m.as_str().as_bytes());

    Ok(h.finalize())
}

/// Exported WASM entrypoint executing the Phase 3 HCI + Presentron cross-ISA digest (`1` = success).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_run_hci_ptc_digest() -> u32 {
    let mark = arena_mark();
    let ok = match run_hci_ptc_digest() {
        Ok(digest) => {
            for (i, &b) in digest.iter().enumerate() {
                HCI_PTC_DIGEST_BUF[i].store(b, Ordering::Relaxed);
            }
            1
        }
        Err(_) => 0,
    };
    arena_reset(mark);
    ok
}

/// Exported byte accessor (`0..32`) for the Phase 3 HCI + Presentron SHA-256 digest.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_hci_ptc_digest_byte(idx: u32) -> u8 {
    let i = idx as usize;
    if i < HCI_PTC_DIGEST_BUF.len() {
        HCI_PTC_DIGEST_BUF[i].load(Ordering::Relaxed)
    } else {
        0
    }
}

// ============================================================================
// VUX-DSL Cross-ISA Determinism Digest & Zero-DOM Pure-Vector Live DSL IDE
// (ZERO `unsafe {}` blocks, ZERO WASM imports, 0-byte per-frame arena leak!)
// ============================================================================

static DSL_DIGEST_BUF: [AtomicU8; 32] = [const { AtomicU8::new(0) }; 32];

/// Runs the canonical 6-pillar `vux-dsl` workload (`VUX-SPEC-08`, `ADR-18`) and returns
/// its bit-exact FIPS 180-4 SHA-256 digest across `x86_64` and `wasm32-unknown-unknown`.
pub fn run_dsl_parity_digest() -> [u8; 32] {
    vux_dsl::run_dsl_cross_isa_digest()
}

/// Exported WASM entrypoint executing the canonical `vux-dsl` cross-ISA digest (`1` = ok).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_run_dsl_digest() -> u32 {
    let mark = arena_mark();
    let digest = run_dsl_parity_digest();
    for (i, &b) in digest.iter().enumerate() {
        DSL_DIGEST_BUF[i].store(b, Ordering::Relaxed);
    }
    arena_reset(mark);
    1
}

/// Exported byte accessor (`0..32`) for the `vux-dsl` cross-ISA SHA-256 digest.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_digest_byte(idx: u32) -> u8 {
    let i = idx as usize;
    if i < DSL_DIGEST_BUF.len() {
        DSL_DIGEST_BUF[i].load(Ordering::Relaxed)
    } else {
        0
    }
}

const MAX_DSL_IDE_SRC_BYTES: usize = 65_536;
const MAX_DSL_IDE_STATUS_BYTES: usize = 32_768;
const MAX_DSL_IDE_SNAPSHOT_BYTES: usize = 262_144;
const MAX_DSL_IDE_ENTITY_OVERRIDES_BYTES: usize = 8_192;
const MAX_DSL_IDE_VM_CACHE_BYTES: usize = 32_768;

static DSL_IDE_INITIALIZED: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_SRC_BUF: [AtomicU8; MAX_DSL_IDE_SRC_BYTES] =
    [const { AtomicU8::new(0) }; MAX_DSL_IDE_SRC_BYTES];
static DSL_IDE_SRC_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_LAST_GOOD_BUF: [AtomicU8; MAX_DSL_IDE_SRC_BYTES] =
    [const { AtomicU8::new(0) }; MAX_DSL_IDE_SRC_BYTES];
static DSL_IDE_LAST_GOOD_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_UNDO_BUF: [AtomicU8; MAX_DSL_IDE_SRC_BYTES] =
    [const { AtomicU8::new(0) }; MAX_DSL_IDE_SRC_BYTES];
static DSL_IDE_UNDO_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_UNDO_CURSOR: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_REDO_BUF: [AtomicU8; MAX_DSL_IDE_SRC_BYTES] =
    [const { AtomicU8::new(0) }; MAX_DSL_IDE_SRC_BYTES];
static DSL_IDE_REDO_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_REDO_CURSOR: AtomicU32 = AtomicU32::new(0);

static DSL_IDE_CURSOR: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_SCROLL: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_PRESET: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_RENDER_MODE: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_MOBILE_PANE: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_AC_OPEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_AC_SEL: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_REV: AtomicU32 = AtomicU32::new(1);
static DSL_IDE_FRAME_COUNT: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_DEPTH_BITS: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_WASM_IMPORTS: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_CTX_OPEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_CTX_X: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_CTX_Y: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_CTX_TARGET_BUF: [AtomicU8; 64] = [const { AtomicU8::new(0) }; 64];
static DSL_IDE_CTX_TARGET_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_NAV_VP_BUF: [AtomicU8; 64] = [const { AtomicU8::new(0) }; 64];
static DSL_IDE_NAV_VP_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_NAV_HIST_BUF: [AtomicU8; 1024] = [const { AtomicU8::new(0) }; 1024];
static DSL_IDE_NAV_HIST_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_BANNER_BUF: [AtomicU8; 256] = [const { AtomicU8::new(0) }; 256];
static DSL_IDE_BANNER_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_TABSTOPS: [AtomicU32; 34] = [const { AtomicU32::new(0) }; 34];
static DSL_IDE_STATUS_BUF: [AtomicU8; MAX_DSL_IDE_STATUS_BYTES] =
    [const { AtomicU8::new(0) }; MAX_DSL_IDE_STATUS_BYTES];
static DSL_IDE_STATUS_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_SNAPSHOT_BUF: [AtomicU8; MAX_DSL_IDE_SNAPSHOT_BYTES] =
    [const { AtomicU8::new(0) }; MAX_DSL_IDE_SNAPSHOT_BYTES];
static DSL_IDE_SNAPSHOT_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_ENTITY_OVERRIDES_BUF: [AtomicU8; MAX_DSL_IDE_ENTITY_OVERRIDES_BYTES] =
    [const { AtomicU8::new(0) }; MAX_DSL_IDE_ENTITY_OVERRIDES_BYTES];
static DSL_IDE_ENTITY_OVERRIDES_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_VM_CACHE_VALID: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_VM_CACHE_SHA: [AtomicU8; 32] = [const { AtomicU8::new(0) }; 32];
static DSL_IDE_VM_CACHE_BUF: [AtomicU8; MAX_DSL_IDE_VM_CACHE_BYTES] =
    [const { AtomicU8::new(0) }; MAX_DSL_IDE_VM_CACHE_BYTES];
static DSL_IDE_VM_CACHE_LEN: AtomicU32 = AtomicU32::new(0);
static DSL_IDE_USING_LAST_GOOD: AtomicU32 = AtomicU32::new(0);

fn atomic_read_string(buf: &[AtomicU8], len_atom: &AtomicU32) -> alloc::string::String {
    let n = (len_atom.load(Ordering::Relaxed) as usize).min(buf.len());
    let mut bytes = Vec::with_capacity(n);
    for b in &buf[..n] {
        bytes.push(b.load(Ordering::Relaxed));
    }
    match alloc::string::String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => {
            let valid = e.utf8_error().valid_up_to();
            let raw = e.into_bytes();
            alloc::string::String::from_utf8(raw[..valid].to_vec()).unwrap_or_default()
        }
    }
}

fn atomic_write_str(buf: &[AtomicU8], len_atom: &AtomicU32, s: &str) {
    let mut n = s.len().min(buf.len());
    while n > 0 && !s.is_char_boundary(n) {
        n -= 1;
    }
    let raw = &s.as_bytes()[..n];
    for (i, &b) in raw.iter().enumerate() {
        buf[i].store(b, Ordering::Relaxed);
    }
    len_atom.store(n as u32, Ordering::Relaxed);
}

fn clear_dsl_ide_transient_state() {
    DSL_IDE_LAST_GOOD_LEN.store(0, Ordering::Relaxed);
    DSL_IDE_UNDO_LEN.store(0, Ordering::Relaxed);
    DSL_IDE_REDO_LEN.store(0, Ordering::Relaxed);
    DSL_IDE_NAV_VP_LEN.store(0, Ordering::Relaxed);
    DSL_IDE_NAV_HIST_LEN.store(0, Ordering::Relaxed);
    DSL_IDE_CTX_OPEN.store(0, Ordering::Relaxed);
    DSL_IDE_CTX_TARGET_LEN.store(0, Ordering::Relaxed);
    DSL_IDE_ENTITY_OVERRIDES_LEN.store(0, Ordering::Relaxed);
    DSL_IDE_VM_CACHE_VALID.store(0, Ordering::Relaxed);
    DSL_IDE_VM_CACHE_LEN.store(0, Ordering::Relaxed);
    DSL_IDE_USING_LAST_GOOD.store(0, Ordering::Relaxed);
}

fn read_entity_overrides_map() -> alloc::collections::BTreeMap<alloc::string::String, alloc::string::String> {
    let mut map = alloc::collections::BTreeMap::new();
    let raw = atomic_read_string(&DSL_IDE_ENTITY_OVERRIDES_BUF, &DSL_IDE_ENTITY_OVERRIDES_LEN);
    for line in raw.split('\n') {
        if let Some((k, v)) = line.split_once('=')
            && !k.is_empty()
            && !v.is_empty()
        {
            map.insert(alloc::string::String::from(k), alloc::string::String::from(v));
        }
    }
    map
}

fn apply_persisted_entity_overrides(sess: &mut vux_dsl::DslEditorSession) {
    let overrides = read_entity_overrides_map();
    if overrides.is_empty() {
        return;
    }
    for (dom_id, encoded) in &overrides {
        let Some(&eid) = sess.world.dom_index.get(dom_id) else {
            continue;
        };
        let Some(ent) = sess.world.entities.get_mut(&eid) else {
            continue;
        };
        if let Some(b_str) = encoded.strip_prefix("b:") {
            let val = b_str == "1";
            ent.attrs.insert(alloc::string::String::from("checked"), vux_dsl::DslValue::Bool(val));
            if ent.kind == "radio" {
                ent.attrs.insert(alloc::string::String::from("selected"), vux_dsl::DslValue::Bool(val));
            }
        } else if let Some(f_hex) = encoded.strip_prefix("f:")
            && let Ok(bits) = u64::from_str_radix(f_hex, 16)
        {
            let v = f64::from_bits(bits);
            if v.is_finite() {
                ent.attrs.insert(alloc::string::String::from("value"), vux_dsl::DslValue::Number(v));
            }
        }
    }
}

fn persist_entity_overrides(sess: &vux_dsl::DslEditorSession) {
    use alloc::format;
    let mut map = read_entity_overrides_map();
    for ent in sess.world.entities.values() {
        if matches!(ent.kind.as_str(), "switch" | "checkbox" | "radio") {
            let chk = ent
                .attrs
                .get("checked")
                .or_else(|| ent.attrs.get("selected"))
                .is_some_and(vux_dsl::DslValue::as_bool);
            map.insert(
                ent.dom_id.clone(),
                alloc::string::String::from(if chk { "b:1" } else { "b:0" }),
            );
        } else if ent.kind == "slider"
            && let Some(v) = ent.attrs.get("value").and_then(vux_dsl::DslValue::as_f64)
        {
            map.insert(ent.dom_id.clone(), format!("f:{:016x}", v.to_bits()));
        }
    }
    let mut out = alloc::string::String::new();
    for (k, v) in map.iter().take(128) {
        let entry = format!("{}={}\n", k, v);
        if out.len() + entry.len() > MAX_DSL_IDE_ENTITY_OVERRIDES_BYTES {
            break;
        }
        out.push_str(&entry);
    }
    atomic_write_str(&DSL_IDE_ENTITY_OVERRIDES_BUF, &DSL_IDE_ENTITY_OVERRIDES_LEN, &out);
}

fn vm_cache_matches(sha: &[u8; 32]) -> bool {
    if DSL_IDE_VM_CACHE_VALID.load(Ordering::Relaxed) == 0 {
        return false;
    }
    for (i, &b) in sha.iter().enumerate() {
        if DSL_IDE_VM_CACHE_SHA[i].load(Ordering::Relaxed) != b {
            return false;
        }
    }
    true
}

fn ensure_dsl_ide_vm_cache(sess: &mut vux_dsl::DslEditorSession, force_rerun: bool) -> alloc::string::String {
    let sha = sess.compiled.bundle_sha256;
    if !force_rerun && vm_cache_matches(&sha) {
        return atomic_read_string(&DSL_IDE_VM_CACHE_BUF, &DSL_IDE_VM_CACHE_LEN);
    }
    if !sess.compiled.journeys.is_empty() && !sess.compiled.has_errors() {
        sess.last_vm_report = Some(vux_dsl::VectorUxTestVm::run_bundle_suites(&sess.compiled));
    } else {
        sess.last_vm_report = None;
    }
    let vm_json = vux_dsl::serialize_ide_vm_json(sess.last_vm_report.as_ref());
    if vm_json.len() <= MAX_DSL_IDE_VM_CACHE_BYTES {
        for (i, &b) in sha.iter().enumerate() {
            DSL_IDE_VM_CACHE_SHA[i].store(b, Ordering::Relaxed);
        }
        atomic_write_str(&DSL_IDE_VM_CACHE_BUF, &DSL_IDE_VM_CACHE_LEN, &vm_json);
        DSL_IDE_VM_CACHE_VALID.store(1, Ordering::Relaxed);
    } else {
        DSL_IDE_VM_CACHE_VALID.store(0, Ordering::Relaxed);
    }
    vm_json
}

fn load_dsl_ide_session() -> vux_dsl::DslEditorSession {
    load_dsl_ide_session_inner(true)
}

fn load_dsl_ide_session_inner(run_vm: bool) -> vux_dsl::DslEditorSession {
    use vux_dsl::{DslEditorSession, compile_dsl};

    if DSL_IDE_INITIALIZED.load(Ordering::Relaxed) == 0 {
        clear_dsl_ide_transient_state();
        let sess = DslEditorSession::new_preset(0);
        persist_dsl_ide_session(&sess, false);
        DSL_IDE_INITIALIZED.store(1, Ordering::Relaxed);
        return sess;
    }

    let src_use = atomic_read_string(&DSL_IDE_SRC_BUF, &DSL_IDE_SRC_LEN);

    let mut sess = DslEditorSession::from_source_with_vm(src_use, run_vm);
    sess.preset_index = DSL_IDE_PRESET.load(Ordering::Relaxed) as usize;
    sess.compile_revision = DSL_IDE_REV.load(Ordering::Relaxed).max(1);
    sess.mobile_pane = (DSL_IDE_MOBILE_PANE.load(Ordering::Relaxed) as u8).min(2);
    sess.cursor = (DSL_IDE_CURSOR.load(Ordering::Relaxed) as usize).min(sess.source.len());
    while sess.cursor > 0 && !sess.source.is_char_boundary(sess.cursor) {
        sess.cursor -= 1;
    }
    sess.scroll_line = DSL_IDE_SCROLL.load(Ordering::Relaxed) as usize;

    // Preserve last-good preview world when current source has syntax/compile errors!
    let mut used_last_good = false;
    if sess.compiled.has_errors() {
        let good_src = atomic_read_string(&DSL_IDE_LAST_GOOD_BUF, &DSL_IDE_LAST_GOOD_LEN);
        if !good_src.is_empty() {
            let good_bundle = compile_dsl(&good_src);
            if !good_bundle.screens.is_empty() {
                sess.world = vux_dsl::RuntimeWorld::from_bundle(good_bundle);
                used_last_good = true;
            }
        }
    }
    DSL_IDE_USING_LAST_GOOD.store(u32::from(used_last_good), Ordering::Relaxed);

    // Restore persisted full Navigation FSM history stack + active viewport pointer (`ADV-07`)
    let saved_hist = atomic_read_string(&DSL_IDE_NAV_HIST_BUF, &DSL_IDE_NAV_HIST_LEN);
    let mut restored_hist = false;
    if !saved_hist.is_empty() && sess.world.nav.restore_history_compact(&saved_hist) {
        let next_sc = sess.world.nav.pointer.screen_id.clone();
        if next_sc != sess.world.active_screen_id
            && sess.world.bundle.screens.contains_key(&next_sc)
        {
            sess.world.load_screen(&next_sc);
        }
        sess.world.sync_viewport_scope();
        restored_hist = true;
    }
    if !restored_hist {
        let saved_vp = atomic_read_string(&DSL_IDE_NAV_VP_BUF, &DSL_IDE_NAV_VP_LEN);
        if !saved_vp.is_empty()
            && saved_vp != sess.world.nav.pointer.viewport_id
            && sess.world.nav.viewports.contains_key(&saved_vp)
        {
            let _ = sess.world.go_to_viewport(&saved_vp);
        }
    }

    // Re-apply persisted interactive widget overrides (switches, checkboxes, sliders)
    apply_persisted_entity_overrides(&mut sess);

    // Restore undo / redo 1-level snapshot
    let undo_len = DSL_IDE_UNDO_LEN.load(Ordering::Relaxed) as usize;
    if undo_len > 0 {
        let u_src = atomic_read_string(&DSL_IDE_UNDO_BUF, &DSL_IDE_UNDO_LEN);
        let u_cur = DSL_IDE_UNDO_CURSOR.load(Ordering::Relaxed) as usize;
        sess.undo_stack.push((u_src, u_cur));
    }
    let redo_len = DSL_IDE_REDO_LEN.load(Ordering::Relaxed) as usize;
    if redo_len > 0 {
        let r_src = atomic_read_string(&DSL_IDE_REDO_BUF, &DSL_IDE_REDO_LEN);
        let r_cur = DSL_IDE_REDO_CURSOR.load(Ordering::Relaxed) as usize;
        sess.redo_stack.push((r_src, r_cur));
    }

    // Restore active snippet tabstops
    let ts_cnt = (DSL_IDE_TABSTOPS[0].load(Ordering::Relaxed) as usize).min(16);
    sess.tabstop_idx = DSL_IDE_TABSTOPS[1].load(Ordering::Relaxed) as usize;
    sess.active_tabstops.clear();
    for i in 0..ts_cnt {
        let s = DSL_IDE_TABSTOPS[2 + i * 2].load(Ordering::Relaxed) as usize;
        let e = DSL_IDE_TABSTOPS[3 + i * 2].load(Ordering::Relaxed) as usize;
        sess.active_tabstops.push((s, e));
    }

    // Restore autocomplete open/selected & refresh IntelliSense for current cursor
    let ac_open = DSL_IDE_AC_OPEN.load(Ordering::Relaxed) != 0;
    let ac_sel = DSL_IDE_AC_SEL.load(Ordering::Relaxed) as usize;
    sess.refresh_intellisense(ac_open);
    sess.completion_open = ac_open
        && sess
            .completion
            .as_ref()
            .is_some_and(|c| !c.items.is_empty());
    if let Some(ref c) = sess.completion
        && !c.items.is_empty()
    {
        sess.completion_selected = ac_sel.min(c.items.len() - 1);
    }

    // Restore right-click 5-tier context menu state if open
    if DSL_IDE_CTX_OPEN.load(Ordering::Relaxed) != 0 {
        let cx = f32::from_bits(DSL_IDE_CTX_X.load(Ordering::Relaxed));
        let cy = f32::from_bits(DSL_IDE_CTX_Y.load(Ordering::Relaxed));
        let target_dom = atomic_read_string(&DSL_IDE_CTX_TARGET_BUF, &DSL_IDE_CTX_TARGET_LEN);
        let target_eid = if target_dom.is_empty() {
            None
        } else {
            sess.world
                .entities
                .values()
                .find(|e| e.dom_id == target_dom)
                .map(|e| e.id)
        };
        sess.context_menu_items = sess.world.resolve_context_menu(target_eid);
        sess.context_menu_open = !sess.context_menu_items.is_empty();
        sess.context_menu_pos = (cx, cy);
    }

    let banner = atomic_read_string(&DSL_IDE_BANNER_BUF, &DSL_IDE_BANNER_LEN);
    if !banner.is_empty() {
        sess.status_banner = banner;
    }

    sess
}

fn persist_dsl_ide_session(sess: &vux_dsl::DslEditorSession, bump_rev: bool) {
    atomic_write_str(&DSL_IDE_SRC_BUF, &DSL_IDE_SRC_LEN, &sess.source);
    if !sess.compiled.has_errors() && !sess.compiled.screens.is_empty() {
        atomic_write_str(&DSL_IDE_LAST_GOOD_BUF, &DSL_IDE_LAST_GOOD_LEN, &sess.source);
    }
    if let Some((u_src, u_cur)) = sess.undo_stack.last() {
        atomic_write_str(&DSL_IDE_UNDO_BUF, &DSL_IDE_UNDO_LEN, u_src);
        DSL_IDE_UNDO_CURSOR.store(*u_cur as u32, Ordering::Relaxed);
    } else {
        DSL_IDE_UNDO_LEN.store(0, Ordering::Relaxed);
    }
    if let Some((r_src, r_cur)) = sess.redo_stack.last() {
        atomic_write_str(&DSL_IDE_REDO_BUF, &DSL_IDE_REDO_LEN, r_src);
        DSL_IDE_REDO_CURSOR.store(*r_cur as u32, Ordering::Relaxed);
    } else {
        DSL_IDE_REDO_LEN.store(0, Ordering::Relaxed);
    }

    DSL_IDE_CURSOR.store(sess.cursor as u32, Ordering::Relaxed);
    DSL_IDE_SCROLL.store(sess.scroll_line as u32, Ordering::Relaxed);
    DSL_IDE_PRESET.store(sess.preset_index as u32, Ordering::Relaxed);
    DSL_IDE_MOBILE_PANE.store((sess.mobile_pane as u32).min(2), Ordering::Relaxed);
    DSL_IDE_AC_OPEN.store(u32::from(sess.completion_open), Ordering::Relaxed);
    DSL_IDE_AC_SEL.store(sess.completion_selected as u32, Ordering::Relaxed);
    if bump_rev {
        let next_rev = DSL_IDE_REV
            .load(Ordering::Relaxed)
            .saturating_add(1)
            .max(1);
        DSL_IDE_REV.store(next_rev, Ordering::Relaxed);
    }

    atomic_write_str(
        &DSL_IDE_NAV_VP_BUF,
        &DSL_IDE_NAV_VP_LEN,
        &sess.world.nav.pointer.viewport_id,
    );
    let compact_hist = sess.world.nav.serialize_history_compact();
    atomic_write_str(&DSL_IDE_NAV_HIST_BUF, &DSL_IDE_NAV_HIST_LEN, &compact_hist);
    atomic_write_str(&DSL_IDE_BANNER_BUF, &DSL_IDE_BANNER_LEN, &sess.status_banner);

    let ts_cnt = sess.active_tabstops.len().min(16);
    DSL_IDE_TABSTOPS[0].store(ts_cnt as u32, Ordering::Relaxed);
    DSL_IDE_TABSTOPS[1].store(sess.tabstop_idx as u32, Ordering::Relaxed);
    for (i, &(s, e)) in sess.active_tabstops[..ts_cnt].iter().enumerate() {
        DSL_IDE_TABSTOPS[2 + i * 2].store(s as u32, Ordering::Relaxed);
        DSL_IDE_TABSTOPS[3 + i * 2].store(e as u32, Ordering::Relaxed);
    }

    DSL_IDE_CTX_OPEN.store(u32::from(sess.context_menu_open), Ordering::Relaxed);
    DSL_IDE_CTX_X.store(sess.context_menu_pos.0.to_bits(), Ordering::Relaxed);
    DSL_IDE_CTX_Y.store(sess.context_menu_pos.1.to_bits(), Ordering::Relaxed);
    if !sess.context_menu_open {
        DSL_IDE_CTX_TARGET_LEN.store(0, Ordering::Relaxed);
    }
    persist_entity_overrides(sess);
}

#[allow(clippy::too_many_arguments)]
fn write_dsl_ide_status_json_meta(
    sess: &vux_dsl::DslEditorSession,
    preview_entity_count: u32,
    diag_error_count: u32,
    diag_warning_count: u32,
    ui_tris: u32,
    written_ui_tris: u32,
    hit_zone_count: usize,
    frame_sha256: &[u8; 32],
) {
    use alloc::format;
    use alloc::string::String;
    use vux_dsl::{bytes_hex, push_json_escaped};

    let (line, col) = sess.cursor_line_col();
    let crumbs = sess.world.breadcrumbs();
    let mut out = String::with_capacity(2048);
    out.push_str("{\"preset\":");
    out.push_str(&format!("{}", sess.preset_index));
    out.push_str(",\"preset_name\":\"");
    push_json_escaped(&mut out, vux_dsl::dsl_preset_name(sess.preset_index));
    out.push_str(&format!(
        "\",\"revision\":{},\"cursor\":{},\"line\":{},\"col\":{},\"scroll_line\":{},\"render_mode\":{},\"mobile_pane\":{}",
        DSL_IDE_REV.load(Ordering::Relaxed),
        sess.cursor,
        line,
        col,
        sess.scroll_line,
        DSL_IDE_RENDER_MODE.load(Ordering::Relaxed),
        sess.mobile_pane
    ));
    out.push_str(",\"viewport_id\":\"");
    push_json_escaped(&mut out, &sess.world.nav.pointer.viewport_id);
    out.push_str("\",\"breadcrumbs\":[");
    for (i, b) in crumbs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        push_json_escaped(&mut out, &b.label);
        out.push('"');
    }
    out.push_str(&format!(
        "],\"entity_count\":{},\"error_count\":{},\"warning_count\":{},\"total_diagnostics\":{}",
        preview_entity_count,
        diag_error_count,
        diag_warning_count,
        sess.compiled.diagnostics.len()
    ));
    out.push_str(&format!(
        ",\"completion_open\":{},\"completion_count\":{},\"completion_selected\":{}",
        sess.completion_open,
        sess.completion.as_ref().map(|c| c.items.len()).unwrap_or(0),
        sess.completion_selected
    ));
    out.push_str(",\"top_completion\":\"");
    if let Some(item) = sess
        .completion
        .as_ref()
        .and_then(|c| c.items.get(sess.completion_selected))
    {
        push_json_escaped(&mut out, &item.label);
    }
    out.push_str("\",\"signature_active\":");
    out.push_str(if sess.signature.is_some() {
        "true"
    } else {
        "false"
    });
    out.push_str(",\"signature_label\":\"");
    if let Some(ref sig) = sess.signature {
        push_json_escaped(&mut out, &sig.label);
    }
    out.push_str(&format!(
        "\",\"context_menu_open\":{},\"context_menu_items\":[",
        sess.context_menu_open
    ));
    for (i, item) in sess.context_menu_items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        push_json_escaped(&mut out, &item.label);
        out.push('"');
    }
    out.push_str(&format!(
        "],\"ui_tris\":{},\"written_ui_tris\":{},\"hit_zone_count\":{},\"frame_count\":{},\"depth_bits\":{},\"wasm_imports\":{},\"arena_bytes\":{},\"frame_sha256\":\"",
        ui_tris,
        written_ui_tris,
        hit_zone_count,
        DSL_IDE_FRAME_COUNT.load(Ordering::Relaxed),
        DSL_IDE_DEPTH_BITS.load(Ordering::Relaxed),
        DSL_IDE_WASM_IMPORTS.load(Ordering::Relaxed),
        arena_mark()
    ));
    out.push_str(&bytes_hex(frame_sha256));
    out.push_str("\",\"status_banner\":\"");
    push_json_escaped(&mut out, &sess.status_banner);
    out.push_str("\",\"diagnostics\":[");
    for (emitted_diags, d) in sess.compiled.diagnostics.iter().take(8).enumerate() {
        let mut entry = String::new();
        if emitted_diags > 0 {
            entry.push(',');
        }
        entry.push_str("{\"code\":\"");
        push_json_escaped(&mut entry, &d.code);
        entry.push_str("\",\"severity\":\"");
        push_json_escaped(&mut entry, d.severity.as_str());
        entry.push_str("\",\"message\":\"");
        push_json_escaped(&mut entry, &d.message);
        entry.push_str("\",\"tip\":\"");
        push_json_escaped(&mut entry, &d.tip);
        entry.push_str("\",\"has_fix\":");
        entry.push_str(if d.suggested_fix.is_some() {
            "true"
        } else {
            "false"
        });
        entry.push('}');
        if out.len() + entry.len() + 2 > MAX_DSL_IDE_STATUS_BYTES {
            break;
        }
        out.push_str(&entry);
    }
    out.push_str("]}");

    if out.len() <= MAX_DSL_IDE_STATUS_BYTES {
        atomic_write_str(&DSL_IDE_STATUS_BUF, &DSL_IDE_STATUS_LEN, &out);
    } else {
        // Fallback minimal guaranteed-valid JSON if upstream strings ever exceed cap!
        let fallback = format!(
            "{{\"preset\":{},\"revision\":{},\"error_count\":{},\"warning_count\":{},\"ui_tris\":{},\"written_ui_tris\":{},\"diagnostics\":[]}}",
            sess.preset_index,
            DSL_IDE_REV.load(Ordering::Relaxed),
            diag_error_count,
            diag_warning_count,
            ui_tris,
            written_ui_tris,
        );
        atomic_write_str(&DSL_IDE_STATUS_BUF, &DSL_IDE_STATUS_LEN, &fallback);
    }
}

fn write_dsl_ide_status_json(
    sess: &vux_dsl::DslEditorSession,
    frame: &vux_dsl::DslIdeFrame,
    written_ui_tris: u32,
) {
    write_dsl_ide_status_json_meta(
        sess,
        frame.preview_entity_count,
        frame.diag_error_count,
        frame.diag_warning_count,
        frame.ui.tri_count,
        written_ui_tris,
        frame.hit_zones.len(),
        &frame.frame_sha256,
    );
}

fn write_dsl_ide_snapshot_from_session(
    sess: &mut vux_dsl::DslEditorSession,
    hover_cursor: Option<usize>,
    force_vm_rerun: bool,
) -> u32 {
    let vm_json = ensure_dsl_ide_vm_cache(sess, force_vm_rerun);
    let ctx_target = atomic_read_string(&DSL_IDE_CTX_TARGET_BUF, &DSL_IDE_CTX_TARGET_LEN);
    let snap_ctx = vux_dsl::IdeSnapshotContext {
        hover_cursor,
        ctx_target_dom_id: &ctx_target,
        arena_bytes: arena_mark() as u32,
        depth_bits: DSL_IDE_DEPTH_BITS.load(Ordering::Relaxed),
        wasm_imports: DSL_IDE_WASM_IMPORTS.load(Ordering::Relaxed),
        cached_vm_json: Some(&vm_json),
        using_last_good: DSL_IDE_USING_LAST_GOOD.load(Ordering::Relaxed) != 0,
    };
    let snap = vux_dsl::build_ide_snapshot_json(sess, &snap_ctx);
    if snap.len() <= MAX_DSL_IDE_SNAPSHOT_BYTES {
        atomic_write_str(&DSL_IDE_SNAPSHOT_BUF, &DSL_IDE_SNAPSHOT_LEN, &snap);
    } else {
        let fb = alloc::format!(
            "{{\"ok\":{},\"revision\":{},\"preset_index\":{},\"preset_count\":{},\"presets\":[],\"compile_ms_x10\":1,\"using_last_good\":false,\"bundle_sha256\":\"\",\"state_sha256\":\"\",\"viewport_id\":\"\",\"active_route\":\"\",\"design_w\":640,\"design_h\":520,\"bg_rgba\":[0.0157,0.0275,0.0588,1.0],\"highlights\":[],\"diagnostics\":[],\"entities\":[],\"breadcrumbs\":[],\"completion\":{{\"open\":false,\"prefix\":\"\",\"replace_start\":0,\"replace_end\":0,\"items\":[]}},\"signature\":null,\"hover\":null,\"context_menu\":{{\"open\":false,\"x\":0,\"y\":0,\"target\":\"\",\"items\":[]}},\"vm\":{{\"ran\":false,\"passed\":0,\"failed\":0,\"total\":0,\"passed_steps\":0,\"total_steps\":0,\"suite_sha256\":\"\",\"junit_xml\":\"\",\"cases\":[]}},\"scopes\":[],\"events\":[],\"telemetry\":{{\"entity_count\":{},\"error_count\":{},\"warning_count\":{},\"fixable_count\":0,\"blocking_stalls\":0,\"events_dispatched\":0,\"arena_bytes\":{},\"depth_bits\":{},\"wasm_imports\":{}}}}}",
            !sess.compiled.has_errors(),
            DSL_IDE_REV.load(Ordering::Relaxed),
            sess.preset_index,
            vux_dsl::DSL_PRESET_COUNT,
            sess.world.entities.len(),
            sess.error_count(),
            sess.compiled.warning_count(),
            arena_mark(),
            DSL_IDE_DEPTH_BITS.load(Ordering::Relaxed),
            DSL_IDE_WASM_IMPORTS.load(Ordering::Relaxed),
        );
        atomic_write_str(&DSL_IDE_SNAPSHOT_BUF, &DSL_IDE_SNAPSHOT_LEN, &fb);
    }
    let state_sha = sess.world.state_sha256();
    write_dsl_ide_status_json_meta(
        sess,
        sess.world.entities.len() as u32,
        sess.error_count() as u32,
        sess.compiled.warning_count() as u32,
        0,
        0,
        0,
        &state_sha,
    );
    DSL_IDE_SNAPSHOT_LEN.load(Ordering::Relaxed)
}

/// Initializes the Pure-Vector Zero-HTML/CSS WebGL2 Live DSL IDE session.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_init(depth_bits: u32, wasm_imports: u32) {
    arena_reset(0);
    {
        DSL_IDE_DEPTH_BITS.store(depth_bits, Ordering::Relaxed);
        DSL_IDE_WASM_IMPORTS.store(wasm_imports, Ordering::Relaxed);
        DSL_IDE_RENDER_MODE.store(0, Ordering::Relaxed);
        DSL_IDE_MOBILE_PANE.store(0, Ordering::Relaxed);
        DSL_IDE_FRAME_COUNT.store(0, Ordering::Relaxed);
        DSL_IDE_REV.store(1, Ordering::Relaxed);
        clear_dsl_ide_transient_state();
        DSL_IDE_SNAPSHOT_LEN.store(0, Ordering::Relaxed);
        let mut sess = vux_dsl::DslEditorSession::new_preset(0);
        persist_dsl_ide_session(&sess, false);
        DSL_IDE_INITIALIZED.store(1, Ordering::Relaxed);
        let _ = write_dsl_ide_snapshot_from_session(&mut sess, None, true);
    }
    arena_reset(0);
}

/// Returns the total number of built-in curated VUX-DSL presets (`6`).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_get_preset_count() -> u32 {
    vux_dsl::DSL_PRESET_COUNT as u32
}

/// Loads one of the 6 built-in VUX-DSL presets (`0..=5`) cleanly, clearing stale
/// `LAST_GOOD_BUF`, entity overrides, nav stack, and context menus so zero state leaks!
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_load_preset(preset_idx: u32) -> u32 {
    let mark = arena_mark();
    let errs = {
        let prev_pane = (DSL_IDE_MOBILE_PANE.load(Ordering::Relaxed) as u8).min(2);
        clear_dsl_ide_transient_state();
        let mut sess = vux_dsl::DslEditorSession::new_preset(preset_idx as usize);
        sess.mobile_pane = prev_pane;
        persist_dsl_ide_session(&sess, true);
        DSL_IDE_INITIALIZED.store(1, Ordering::Relaxed);
        let _ = write_dsl_ide_snapshot_from_session(&mut sess, None, true);
        sess.error_count() as u32
    };
    arena_reset(mark);
    errs
}

/// Pointer to the 64 KiB `.bss` DSL source staging buffer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_src_ptr() -> *const AtomicU8 {
    DSL_IDE_SRC_BUF.as_ptr()
}

/// Capacity in bytes of the DSL source buffer (`65_536`).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_src_cap() -> u32 {
    MAX_DSL_IDE_SRC_BYTES as u32
}

/// Current byte length of the live DSL source text.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_src_len() -> u32 {
    DSL_IDE_SRC_LEN.load(Ordering::Relaxed)
}

/// Commits source staged into `wasm_dsl_ide_src_ptr()[0..len]`, sets cursor byte offset,
/// and live-recompiles immediately (preserving last-good preview if errored!).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_set_source(len: u32, cursor: u32) -> u32 {
    LAST_ERROR_CODE.store(WASM_ERR_OK, Ordering::Release);
    let mark = arena_mark();
    let errs = {
        let mut n = (len as usize).min(MAX_DSL_IDE_SRC_BYTES);
        // Back up across any truncated trailing UTF-8 sequence directly in `DSL_IDE_SRC_BUF[..n]`
        // (re-reading the live buffer so valid multi-byte chars preceding a truncated tail are NEVER stripped!).
        while n > 0 {
            let mut start = n - 1;
            let mut cont = 0usize;
            while start > 0 && cont < 3 && (DSL_IDE_SRC_BUF[start].load(Ordering::Relaxed) & 0xC0) == 0x80 {
                start -= 1;
                cont += 1;
            }
            let lead = DSL_IDE_SRC_BUF[start].load(Ordering::Relaxed);
            let expected = if lead < 0x80 {
                1
            } else if (lead & 0xE0) == 0xC0 {
                2
            } else if (lead & 0xF0) == 0xE0 {
                3
            } else if (lead & 0xF8) == 0xF0 {
                4
            } else {
                0
            };
            if expected > 0 && start + expected == n {
                break;
            }
            n = start;
        }
        // Pre-flight arena headroom check on dense DSL block bombs before compiling
        let mut open_braces = 0usize;
        for slot in &DSL_IDE_SRC_BUF[..n] {
            if slot.load(Ordering::Relaxed) == b'{' {
                open_braces += 1;
            }
        }
        let est_dsl_bytes = open_braces
            .saturating_mul(8_192)
            .saturating_add(4 * 1024 * 1024);
        if open_braces > 6_000 || est_dsl_bytes > arena_remaining() {
            LAST_ERROR_CODE.store(WASM_ERR_OOM, Ordering::Release);
            1
        } else {
            DSL_IDE_SRC_LEN.store(n as u32, Ordering::Relaxed);
            DSL_IDE_CURSOR.store(cursor.min(n as u32), Ordering::Relaxed);
            DSL_IDE_INITIALIZED.store(1, Ordering::Relaxed);
            let mut sess = load_dsl_ide_session();
            sess.refresh_intellisense(false);
            persist_dsl_ide_session(&sess, true);
            sess.error_count() as u32
        }
    };
    arena_reset(mark);
    errs
}

/// Routes a keyboard code (`32..=126` ASCII or `vux_dsl::KEY_*` control codes) into the live editor!
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_key_down(code: u32) -> u32 {
    let mark = arena_mark();
    let rev = {
        let mut sess = load_dsl_ide_session();
        sess.handle_key(code);
        persist_dsl_ide_session(&sess, true);
        DSL_IDE_REV.load(Ordering::Relaxed)
    };
    arena_reset(mark);
    rev
}

/// Routes a pointer click (`is_right != 0` opens the 5-tier scoped right-click context menu!)
/// into the Pure-Vector Live DSL IDE.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_pointer_down(
    w: f32,
    h: f32,
    mx: f32,
    my: f32,
    is_right: u32,
) -> u32 {
    let mark = arena_mark();
    let changed = {
        let mut sess = load_dsl_ide_session();
        let mut mode = DSL_IDE_RENDER_MODE.load(Ordering::Relaxed);
        let right = is_right != 0;

        // If right-clicking inside preview, capture target entity dom_id for cross-frame persistence
        if right {
            let lay = vux_dsl::IdeLayout::compute_for_pane(w as f64, h as f64, sess.mobile_pane);
            if lay.show_preview && (mx as f64) >= lay.preview_x && (my as f64) >= lay.preview_y {
                let vp = sess
                    .world
                    .active_compiled_screen()
                    .map(|s| s.graph.design_viewport)
                    .unwrap_or(Viewport {
                        width: 640,
                        height: 520,
                        dpi_scale: 1.0,
                        bit_depth: 8,
                    });
                let stage_x = lay.preview_x + 10.0;
                let stage_y = lay.preview_y + 30.0;
                let stage_w = (lay.preview_w - 20.0).max(120.0);
                let stage_h = (lay.preview_h - 86.0).max(120.0);
                let scale = (stage_w / (vp.width as f64).max(1.0))
                    .min(stage_h / (vp.height as f64).max(1.0))
                    .clamp(0.2, 2.0);
                let vx = ((mx as f64) - stage_x) / scale;
                let vy = ((my as f64) - stage_y) / scale;
                let dom_id = sess
                    .world
                    .hit_test_2d(vx, vy)
                    .and_then(|eid| sess.world.entities.get(&eid).map(|e| e.dom_id.clone()))
                    .unwrap_or_default();
                atomic_write_str(&DSL_IDE_CTX_TARGET_BUF, &DSL_IDE_CTX_TARGET_LEN, &dom_id);
            }
        }

        let did_change = vux_dsl::handle_ide_pointer_down(
            &mut sess,
            w as f64,
            h as f64,
            mx,
            my,
            right,
            &mut mode,
        );
        DSL_IDE_RENDER_MODE.store(mode, Ordering::Relaxed);
        persist_dsl_ide_session(&sess, did_change);
        u32::from(did_change)
    };
    arena_reset(mark);
    changed
}

/// Renders one complete 100% Pure-Vector Zero-HTML/CSS WebGL2 Live DSL IDE frame into
/// `STUDIO_UI_WORDS` + `STUDIO_META_WORDS` + `STUDIO_HITZONE_*` and resets the arena (`0 B` leak!).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_render_frame(w: f32, h: f32, dt_sec: f32) -> u32 {
    let mark = arena_mark();
    let written_tris = {
        STUDIO_UI_CACHE_VALID.store(0, Ordering::Relaxed);
        let sess = load_dsl_ide_session();
        let mode = DSL_IDE_RENDER_MODE.load(Ordering::Relaxed);
        let frame = vux_dsl::render_dsl_ide_frame(&sess, w as f64, h as f64, mode, dt_sec);

        let ui_len = frame.ui.data.len().min(MAX_STUDIO_UI_F32);
        for (i, &f) in frame.ui.data[..ui_len].iter().enumerate() {
            STUDIO_UI_WORDS[i].store(f.to_bits(), Ordering::Relaxed);
        }
        let written_ui_tris = (ui_len / 54) as u32;

        for (i, &f) in frame.mvp_ui.iter().enumerate() {
            STUDIO_META_WORDS[16 + i].store(f.to_bits(), Ordering::Relaxed);
        }
        STUDIO_META_WORDS[36].store(ui_len as u32, Ordering::Relaxed);
        STUDIO_META_WORDS[38].store(written_ui_tris, Ordering::Relaxed);
        STUDIO_META_WORDS[43].store(mode, Ordering::Relaxed);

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
            for (j, &b) in lbl_bytes[..lbl_len].iter().enumerate() {
                STUDIO_HITZONE_LABELS[loff + j].store(b, Ordering::Relaxed);
            }
            for j in lbl_len..HITZONE_LABEL_STRIDE {
                STUDIO_HITZONE_LABELS[loff + j].store(0, Ordering::Relaxed);
            }
        }

        let fc = DSL_IDE_FRAME_COUNT.fetch_add(1, Ordering::Relaxed).saturating_add(1);
        STUDIO_META_WORDS[51].store(fc, Ordering::Relaxed);
        #[cfg(all(target_arch = "wasm32", not(test)))]
        STUDIO_META_WORDS[52].store(wasm_runtime::peak_bytes(), Ordering::Relaxed);
        #[cfg(not(all(target_arch = "wasm32", not(test))))]
        STUDIO_META_WORDS[52].store(0, Ordering::Relaxed);

        for i in 0..8 {
            let word = u32::from_le_bytes([
                frame.frame_sha256[i * 4],
                frame.frame_sha256[i * 4 + 1],
                frame.frame_sha256[i * 4 + 2],
                frame.frame_sha256[i * 4 + 3],
            ]);
            STUDIO_META_WORDS[54 + i].store(word, Ordering::Relaxed);
        }

        write_dsl_ide_status_json(&sess, &frame, written_ui_tris);
        written_ui_tris
    };
    arena_reset(mark);
    STUDIO_META_WORDS[53].store(arena_mark() as u32, Ordering::Relaxed);
    written_tris
}

/// Pointer to the live DSL IDE JSON telemetry buffer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_status_json_ptr() -> *const AtomicU8 {
    DSL_IDE_STATUS_BUF.as_ptr()
}

/// Byte length of the live DSL IDE JSON telemetry buffer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_status_json_len() -> u32 {
    DSL_IDE_STATUS_LEN.load(Ordering::Relaxed)
}

/// Pointer to the 256 KiB `.bss` structured IDE Snapshot JSON buffer (`vux-ide.js` Slug WebGL2 ABI).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_snapshot_json_ptr() -> *const AtomicU8 {
    DSL_IDE_SNAPSHOT_BUF.as_ptr()
}

/// Byte length of the structured IDE Snapshot JSON buffer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_snapshot_json_len() -> u32 {
    DSL_IDE_SNAPSHOT_LEN.load(Ordering::Relaxed)
}

/// Compiles `DSL_IDE_SRC_BUF[..len]`, preserves persistent entity overrides (`checked`, `value`,
/// active nav viewport), caches `VectorUxTestVm` per `bundle_sha256`, writes the complete
/// structured Snapshot JSON + Status JSON, and resets the arena (`0 B` leak!).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_sync_snapshot(
    cursor: u32,
    hover_cursor: i32,
    force_ac: u32,
) -> u32 {
    let mark = arena_mark();
    let snap_len = {
        let src_len = DSL_IDE_SRC_LEN.load(Ordering::Relaxed);
        DSL_IDE_CURSOR.store(cursor.min(src_len), Ordering::Relaxed);
        let mut sess = load_dsl_ide_session_inner(false);
        sess.cursor = (cursor as usize).min(sess.source.len());
        while sess.cursor > 0 && !sess.source.is_char_boundary(sess.cursor) {
            sess.cursor -= 1;
        }
        sess.refresh_intellisense(force_ac != 0);
        let hover_opt = if hover_cursor >= 0 {
            Some((hover_cursor as usize).min(sess.source.len()))
        } else {
            None
        };
        persist_dsl_ide_session(&sess, false);
        write_dsl_ide_snapshot_from_session(&mut sess, hover_opt, false)
    };
    arena_reset(mark);
    snap_len
}

/// Dispatches a live pointer click (`is_right == 0`) or 5-tier context menu request (`is_right != 0`)
/// directly in design-viewport coordinates `(vx, vy)` into the persistent `RuntimeWorld`,
/// refreshing Snapshot JSON & Status JSON (`0 B` arena leak!).
///
/// Returns bitmask: `1 = handled`, `2 = widget toggled/mutated`, `4 = route changed`, `8 = ctx opened`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_preview_pointer(
    vx: f32,
    vy: f32,
    sx: f32,
    sy: f32,
    is_right: u32,
) -> u32 {
    if !vx.is_finite() || !vy.is_finite() || !sx.is_finite() || !sy.is_finite() {
        return 0;
    }
    let mark = arena_mark();
    let bitmask = {
        let mut sess = load_dsl_ide_session_inner(false);
        let mask = if is_right != 0 {
            let target_dom = sess
                .world
                .hit_test_2d(vx as f64, vy as f64)
                .and_then(|eid| sess.world.entities.get(&eid).map(|e| e.dom_id.clone()))
                .unwrap_or_default();
            atomic_write_str(&DSL_IDE_CTX_TARGET_BUF, &DSL_IDE_CTX_TARGET_LEN, &target_dom);
            sess.preview_right_click(vx as f64, vy as f64, sx, sy);
            1u32 | if sess.context_menu_open { 8u32 } else { 0u32 }
        } else {
            sess.preview_click_result(vx as f64, vy as f64)
        };
        persist_dsl_ide_session(&sess, mask != 0);
        let _ = write_dsl_ide_snapshot_from_session(&mut sess, None, false);
        mask
    };
    arena_reset(mark);
    bitmask
}

/// Executes a high-level IDE command cleanly without CPU triangle tessellation (`0 B` arena leak!):
/// - `0`: `nav_breadcrumb(arg)`
/// - `1`: `ctx_item(arg)`
/// - `2`: `apply_fix(arg)`
/// - `3`: `apply_all_fixes()`
/// - `4`: `run_vm()` (forces fresh `VectorUxTestVm` execution & cache refresh)
/// - `5`: `format_source()` (deterministic canonical 4-space formatter)
/// - `6`: `close_ctx()`
/// - `7`: `reset_preview_state()` (clears entity overrides, nav stack & context menu)
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dsl_ide_exec_action(action: u32, arg: u32) -> u32 {
    let mark = arena_mark();
    let changed = {
        let mut sess = load_dsl_ide_session_inner(false);
        let mut force_vm = false;
        let did_change = match action {
            0 => {
                let _ = sess.world.click_breadcrumb(arg as usize);
                sess.context_menu_open = false;
                sess.status_banner =
                    alloc::format!("BREADCRUMB -> {}", sess.world.nav.pointer.viewport_id);
                true
            }
            1 => {
                if let Some(item) = sess.context_menu_items.get(arg as usize).cloned() {
                    let _ = sess.world.execute_context_menu_item(&item.id);
                    sess.context_menu_open = false;
                    sess.status_banner =
                        alloc::format!("EXECUTED CONTEXT ACTION: {}", item.label);
                    true
                } else {
                    sess.context_menu_open = false;
                    false
                }
            }
            2 => {
                let ok = sess.apply_diagnostic_fix(arg as usize);
                if ok {
                    DSL_IDE_VM_CACHE_VALID.store(0, Ordering::Relaxed);
                }
                ok
            }
            3 => {
                let mut any = false;
                for _ in 0..32 {
                    if sess.apply_first_quick_fix() {
                        any = true;
                    } else {
                        break;
                    }
                }
                if any {
                    DSL_IDE_VM_CACHE_VALID.store(0, Ordering::Relaxed);
                }
                any
            }
            4 => {
                force_vm = true;
                true
            }
            5 => {
                let ok = sess.format_source();
                if ok {
                    DSL_IDE_VM_CACHE_VALID.store(0, Ordering::Relaxed);
                }
                ok
            }
            6 => {
                let was_open = sess.context_menu_open;
                sess.context_menu_open = false;
                was_open
            }
            7 => {
                DSL_IDE_ENTITY_OVERRIDES_LEN.store(0, Ordering::Relaxed);
                DSL_IDE_NAV_HIST_LEN.store(0, Ordering::Relaxed);
                DSL_IDE_NAV_VP_LEN.store(0, Ordering::Relaxed);
                DSL_IDE_CTX_OPEN.store(0, Ordering::Relaxed);
                DSL_IDE_CTX_TARGET_LEN.store(0, Ordering::Relaxed);
                sess.world = vux_dsl::RuntimeWorld::from_bundle(sess.compiled.clone());
                sess.context_menu_open = false;
                sess.status_banner = alloc::string::String::from("PREVIEW STATE RESET");
                true
            }
            _ => false,
        };
        persist_dsl_ide_session(&sess, did_change);
        let _ = write_dsl_ide_snapshot_from_session(&mut sess, None, force_vm);
        u32::from(did_change)
    };
    arena_reset(mark);
    changed
}

/// Safe host-parity test helpers (zero `unsafe {}` blocks even in integration tests!).
#[cfg(feature = "host_parity")]
pub fn host_dsl_ide_stage_source_bytes(bytes: &[u8]) {
    let n = bytes.len().min(MAX_DSL_IDE_SRC_BYTES);
    for (i, &b) in bytes[..n].iter().enumerate() {
        DSL_IDE_SRC_BUF[i].store(b, Ordering::Relaxed);
    }
}

#[cfg(feature = "host_parity")]
pub fn host_dsl_ide_read_source_bytes() -> alloc::vec::Vec<u8> {
    let n = (DSL_IDE_SRC_LEN.load(Ordering::Relaxed) as usize).min(MAX_DSL_IDE_SRC_BYTES);
    let mut out = alloc::vec::Vec::with_capacity(n);
    for slot in &DSL_IDE_SRC_BUF[..n] {
        out.push(slot.load(Ordering::Relaxed));
    }
    out
}

#[cfg(feature = "host_parity")]
pub fn host_dsl_ide_read_status_bytes() -> alloc::vec::Vec<u8> {
    let n = (DSL_IDE_STATUS_LEN.load(Ordering::Relaxed) as usize).min(MAX_DSL_IDE_STATUS_BYTES);
    let mut out = alloc::vec::Vec::with_capacity(n);
    for slot in &DSL_IDE_STATUS_BUF[..n] {
        out.push(slot.load(Ordering::Relaxed));
    }
    out
}

#[cfg(feature = "host_parity")]
pub fn host_dsl_ide_read_snapshot_bytes() -> alloc::vec::Vec<u8> {
    let n = (DSL_IDE_SNAPSHOT_LEN.load(Ordering::Relaxed) as usize).min(MAX_DSL_IDE_SNAPSHOT_BYTES);
    let mut out = alloc::vec::Vec::with_capacity(n);
    for slot in &DSL_IDE_SNAPSHOT_BUF[..n] {
        out.push(slot.load(Ordering::Relaxed));
    }
    out
}
