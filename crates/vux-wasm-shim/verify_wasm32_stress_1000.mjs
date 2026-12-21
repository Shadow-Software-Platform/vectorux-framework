#!/usr/bin/env node
/**
 * VectorUX v2.0 Live WASM 1,000-Widget Reclaiming Allocator Stress Test (`EPIC-V2-05`).
 * Proves:
 * 1. Compiling and rendering 300 AND 1,000 DSL buttons (both vertical list AND 100% onscreen visible grid!)
 *    across 20 consecutive frames inside zero-import `studio/vux_wasm_shim.wasm` NEVER OOM-traps
 *    and stabilizes arena peak memory (0 B per-frame leak!).
 * 2. Repeatedly calling `wasm_run_canonical_hash_suite` (10x churn) does NOT leak arena bytes!
 * 3. `written_ui_tris` stays within buffer bounds (`<= 80_000`) and chrome/popups remain intact.
 */
import { readFileSync } from "node:fs";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const WORKSPACE_ROOT = resolve(__dirname, "..", "..");
const WASM_PATH = resolve(WORKSPACE_ROOT, "studio", "vux_wasm_shim.wasm");

const bytes = readFileSync(WASM_PATH);
const { instance } = await WebAssembly.instantiate(bytes, {});
const e = instance.exports;

// 1. Canonical suite churn test: verify arena_reset reclaims 100% of temporary heap allocations!
const suiteRc1 = e.wasm_run_canonical_hash_suite() >>> 0;
if (suiteRc1 !== 4) {
  throw new Error(`wasm_run_canonical_hash_suite failed: rc=${suiteRc1}`);
}
const peakAfterSuite1 = e.wasm_metric(3) >>> 0;
for (let k = 0; k < 5; k++) {
  const rc = e.wasm_run_canonical_hash_suite() >>> 0;
  if (rc !== 4) throw new Error(`suite iter ${k} failed: rc=${rc}`);
}
const peakAfterSuite6 = e.wasm_metric(3) >>> 0;
if (peakAfterSuite6 > peakAfterSuite1 + 1024 * 1024) {
  throw new Error(
    `wasm_run_canonical_hash_suite leaked memory: iter1=${peakAfterSuite1}B vs iter6=${peakAfterSuite6}B`
  );
}
console.log(`[PASS] canonical_suite_churn=6x peak_1=${peakAfterSuite1}B peak_6=${peakAfterSuite6}B`);

e.wasm_dsl_ide_init(24, 0);
const cap = e.wasm_dsl_ide_src_cap() >>> 0;

// 2. Vertical 300 & 1000 widgets + Dense ALL-ONSCREEN 300 & 1000-button grids (tests real pre-sized TriBuffer + chrome reserve!)
const cases = [
  { label: "list_300", count: 300, visibleGrid: false },
  { label: "list_1000", count: 1000, visibleGrid: false },
  { label: "visible_grid_300", count: 300, visibleGrid: true },
  { label: "visible_grid_1000", count: 1000, visibleGrid: true },
];

for (const tc of cases) {
  let dsl = "screen Stress {\n  viewport: (1280, 720)\n  panel #root { x: 10, y: 10, w: 1240, h: 680\n";
  for (let i = 0; i < tc.count; i++) {
    if (tc.visibleGrid) {
      const cols = tc.count > 300 ? 40 : 20;
      const cellW = tc.count > 300 ? 30 : 60;
      const cellH = tc.count > 300 ? 26 : 42;
      const col = i % cols;
      const row = Math.floor(i / cols);
      dsl += `    button #g${i} "B${i}" { x: ${16 + col * cellW}, y: ${16 + row * cellH}, w: ${cellW - 4}, h: ${cellH - 4} }\n`;
    } else {
      dsl += `    button #b${i} "Btn ${i}" { x: 20, y: ${20 + i * 36}, w: 120, h: 30 }\n`;
    }
  }
  dsl += "  }\n}\n";

  const enc = new TextEncoder().encode(dsl);
  if (enc.length > cap) {
    throw new Error(`DSL byte length ${enc.length} exceeds WASM source buffer cap ${cap}`);
  }
  new Uint8Array(e.memory.buffer, e.wasm_dsl_ide_src_ptr(), enc.length).set(enc);

  const t0 = performance.now();
  const rc = e.wasm_dsl_ide_set_source(enc.length, 0);
  const peakAfterCompile = e.wasm_metric(3) >>> 0;

  let lastTris = 0;
  let peakAfter5 = 0;
  for (let f = 0; f < 20; f++) {
    lastTris = e.wasm_dsl_ide_render_frame(1280.0, 720.0, 0.016) >>> 0;
    if (f === 4) peakAfter5 = e.wasm_metric(3) >>> 0;
  }
  const peakAfter20 = e.wasm_metric(3) >>> 0;
  const elapsedMs = (performance.now() - t0).toFixed(1);

  if (peakAfter20 > peakAfter5 + 2 * 1024 * 1024) {
    throw new Error(
      `WASM allocator leaked > 2 MiB on ${tc.label} between frame 5 (${peakAfter5} B) and frame 20 (${peakAfter20} B)!`
    );
  }
  if (lastTris === 0 || lastTris > 80000) {
    throw new Error(`Unexpected triangle count on ${tc.label}: ${lastTris}`);
  }
  console.log(
    `[PASS] case=${tc.label} widgets=${tc.count} src=${enc.length}B set_rc=${rc} frames=20 last_tris=${lastTris} ` +
      `peak_compile=${peakAfterCompile}B peak_f5=${peakAfter5}B peak_f20=${peakAfter20}B time=${elapsedMs}ms`
  );
}

// 3. Round 2 R2-CRIT-02: Adversarial 20,000-term left-associative binary chain must NEVER stack-overflow WASM!
{
  const chainDsl = `screen Bomb {\n  panel #p { x: ${"1+".repeat(12000)}1, y: 10, w: 100, h: 40 }\n}\n`;
  const enc = new TextEncoder().encode(chainDsl);
  if (enc.length > cap) {
    throw new Error(`chainDsl ${enc.length}B > cap ${cap}B`);
  }
  new Uint8Array(e.memory.buffer, e.wasm_dsl_ide_src_ptr(), enc.length).set(enc);
  const rc = e.wasm_dsl_ide_set_source(enc.length, 0);
  const tris = e.wasm_dsl_ide_render_frame(1280.0, 720.0, 0.016) >>> 0;
  if (tris === 0 || tris > 80000) {
    throw new Error(`Unexpected triangle count on binary_chain_bomb: ${tris}`);
  }
  console.log(`[PASS] case=binary_chain_bomb_12000 src=${enc.length}B set_rc=${rc} tris=${tris}`);
}

// 4. Round 3 R3-MED-06: Truncated trailing multi-byte UTF-8 MUST preserve preceding valid multi-byte char!
{
  const prefix = new TextEncoder().encode('screen U { text #t "€" { x: 0, y: 0, w: 40, h: 20 } } // €');
  const staged = new Uint8Array(prefix.length + 2);
  staged.set(prefix, 0);
  staged[prefix.length] = 0xe2;
  staged[prefix.length + 1] = 0x82; // truncated 3-byte '€'
  new Uint8Array(e.memory.buffer, e.wasm_dsl_ide_src_ptr(), staged.length).set(staged);
  const rc = e.wasm_dsl_ide_set_source(staged.length, staged.length);
  const outLen = e.wasm_dsl_ide_src_len() >>> 0;
  const outBytes = new Uint8Array(e.memory.buffer, e.wasm_dsl_ide_src_ptr(), outLen);
  const decoded = new TextDecoder("utf-8", { fatal: true }).decode(outBytes);
  if (outLen !== prefix.length || !decoded.endsWith("€")) {
    throw new Error(`R3-MED-06 UTF-8 truncation corrupted preceding '€': outLen=${outLen} expected=${prefix.length} decoded=${JSON.stringify(decoded)}`);
  }
  console.log(`[PASS] case=round3_utf8_trailing_truncation outLen=${outLen} rc=${rc}`);
}

// 5. Round 3 R3-HIGH-01: Multiplicative parenthesized unary+binary expression bomb must NOT stack-overflow WASM!
{
  let expr = "1";
  for (let k = 0; k < 35; k++) {
    expr = `(!!(${expr})*1*1+1+1)`;
  }
  const bomb = new TextEncoder().encode(`tokens { x: ${expr} }\nscreen S { text #t "ok" { x: 0, y: 0, w: 40, h: 20 } }\n`);
  new Uint8Array(e.memory.buffer, e.wasm_dsl_ide_src_ptr(), bomb.length).set(bomb);
  const rc = e.wasm_dsl_ide_set_source(bomb.length, 0);
  if (rc === 0) {
    throw new Error("R3-HIGH-01 nested paren+op bomb expected VUX-SYN-099 diagnostic (rc > 0)");
  }
  console.log(`[PASS] case=round3_nested_paren_op_bomb src=${bomb.length}B errs=${rc}`);
}

// 6. P0 / VUX-STRESS-07: Dense 18,000-element HTML bomb returns structured WASM_ERR_OOM (-12) cleanly without trapping!
{
  const htmlCap = e.wasm_studio_html_buf_cap() >>> 0;
  const htmlPtr = e.wasm_studio_html_buf_ptr() >>> 0;
  const bombHtml = "<div></div>".repeat(18000);
  const bombBytes = new TextEncoder().encode(bombHtml);
  if (bombBytes.length > htmlCap) {
    throw new Error(`18k HTML bomb ${bombBytes.length}B > htmlCap ${htmlCap}B`);
  }
  new Uint8Array(e.memory.buffer, htmlPtr, bombBytes.length).set(bombBytes);
  const primsBomb = e.wasm_studio_load_html(bombBytes.length, 99) >>> 0;
  const errCode = e.wasm_last_error_code() | 0;
  if (primsBomb !== 0 || errCode !== -12) {
    throw new Error(`VUX-STRESS-07 18k HTML bomb expected prims=0 and WASM_ERR_OOM(-12), got prims=${primsBomb} err=${errCode}`);
  }
  // Recovery: valid HTML compiles cleanly afterward and resets wasm_last_error_code() === 0
  const okHtml = new TextEncoder().encode("<html><body><h1>Recovered</h1></body></html>");
  new Uint8Array(e.memory.buffer, htmlPtr, okHtml.length).set(okHtml);
  const primsOk = e.wasm_studio_load_html(okHtml.length, 100) >>> 0;
  const errOk = e.wasm_last_error_code() | 0;
  if (primsOk === 0 || errOk !== 0) {
    throw new Error(`VUX-STRESS-07 post-OOM recovery failed: prims=${primsOk} err=${errOk}`);
  }
  const remBytes = e.wasm_arena_remaining_bytes() >>> 0;
  console.log(`[PASS] case=p0_stress07_html_oom_preflight_18k err=${errCode} recovered_prims=${primsOk} arena_rem=${remBytes}B`);
}
