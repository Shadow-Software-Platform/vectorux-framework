#!/usr/bin/env node
/**
 * VectorUX v2.0 Live WASM 1,000-Widget Reclaiming Allocator Stress Test (`EPIC-V2-05`).
 * Proves that compiling and rendering 300 AND 1,000 DSL buttons across 20 consecutive frames
 * inside zero-import `studio/vux_wasm_shim.wasm` NEVER OOM-traps and stabilizes arena peak memory.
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

e.wasm_dsl_ide_init(24, 0);
const cap = e.wasm_dsl_ide_src_cap() >>> 0;

for (const count of [300, 1000]) {
  let dsl = "screen Stress {\n  viewport: (1280, 720)\n  col #list { x: 10, y: 10, w: 600, h: 680\n";
  for (let i = 0; i < count; i++) {
    dsl += `    button #b${i} "Btn ${i}" { x: 20, y: ${20 + i * 36}, w: 120, h: 30 }\n`;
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
      `WASM allocator leaked > 2 MiB between frame 5 (${peakAfter5} B) and frame 20 (${peakAfter20} B)!`
    );
  }
  console.log(
    `[PASS] widgets=${count} src=${enc.length}B set_rc=${rc} frames=20 last_tris=${lastTris} ` +
      `peak_compile=${peakAfterCompile}B peak_f5=${peakAfter5}B peak_f20=${peakAfter20}B time=${elapsedMs}ms`
  );
}
