#!/usr/bin/env node
/**
 * VectorUXFramework — VUX-DSL Cross-ISA Bit-Exact Determinism Parity Verifier (`ADR-18`).
 *
 * Verifies 100.0% FIPS 180-4 SHA-256 bit-for-bit parity of `run_dsl_cross_isa_digest()`
 * (covering all 6 pillars: multi-paradigm compiler, jQuery/Unity entity runtime, non-blocking
 * correlation-ID legacy envelope, global navigation FSM & 5-tier scopes, headless equation VM,
 * and VSCode-grade IntelliSense) across:
 *   - x86_64-pc-windows-msvc (-O0 debug)
 *   - x86_64-pc-windows-msvc (-O3 release)
 *   - wasm32-unknown-unknown (-O3 release in live Node.js v24, ZERO host imports!)
 */

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const WORKSPACE_ROOT = resolve(__dirname, "..", "..");
const MANIFEST_PATH = resolve(__dirname, "Cargo.toml");
const WASM_PATH = resolve(
  __dirname,
  "target",
  "wasm32-unknown-unknown",
  "release",
  "vux_wasm_shim.wasm"
);
const RECEIPT_PATH = resolve(WORKSPACE_ROOT, "proofs", "dsl", "dsl_cross_isa_parity.json");

function canonicalJson(val) {
  if (val === null || typeof val !== "object") return JSON.stringify(val);
  if (Array.isArray(val)) return "[" + val.map(canonicalJson).join(",") + "]";
  const keys = Object.keys(val).sort();
  return "{" + keys.map((k) => JSON.stringify(k) + ":" + canonicalJson(val[k])).join(",") + "}";
}

function sha256Hex(bufOrStr) {
  return createHash("sha256").update(bufOrStr).digest("hex");
}

function runNativeDslDigest(release) {
  const args = [
    "test",
    "--manifest-path",
    MANIFEST_PATH,
    "--features",
    "host_parity",
    "--test",
    "native_parity",
    "native_dsl_cross_isa_digest_deterministic",
    "-j",
    "8",
  ];
  if (release) args.push("--release");
  args.push("--", "--nocapture");

  const stdout = execFileSync("cargo", args, {
    cwd: WORKSPACE_ROOT,
    encoding: "utf8",
    env: { ...process.env, CARGO_BUILD_JOBS: "8" },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const marker = "VUX_NATIVE_DSL_SHA256:";
  const line = stdout.split(/\r?\n/).find((l) => l.includes(marker));
  if (!line) {
    throw new Error(`Missing ${marker} in native test output:\n${stdout}`);
  }
  return line.slice(line.indexOf(marker) + marker.length).trim();
}

async function runWasmDslDigest(wasmModule) {
  const inst = await WebAssembly.instantiate(wasmModule, {});
  const { wasm_run_dsl_digest, wasm_dsl_digest_byte } = inst.exports;
  if (typeof wasm_run_dsl_digest !== "function" || typeof wasm_dsl_digest_byte !== "function") {
    throw new Error("Missing WASM exports wasm_run_dsl_digest / wasm_dsl_digest_byte");
  }
  const ok = wasm_run_dsl_digest();
  if (ok !== 1) throw new Error(`wasm_run_dsl_digest returned ${ok}`);
  let hex = "";
  for (let i = 0; i < 32; i++) {
    hex += (wasm_dsl_digest_byte(i) & 0xff).toString(16).padStart(2, "0");
  }
  return hex;
}

async function main() {
  const t0 = performance.now();
  const rustcVer = execFileSync("rustc", ["--version"], { encoding: "utf8" }).trim();

  const wasmBytes = readFileSync(WASM_PATH);
  const wasmModule = new WebAssembly.Module(wasmBytes);
  const imports = WebAssembly.Module.imports(wasmModule);

  const hWasm1 = await runWasmDslDigest(wasmModule);
  const hWasm2 = await runWasmDslDigest(wasmModule);
  const hO0 = runNativeDslDigest(false);
  const hO3 = runNativeDslDigest(true);

  const allMatch = hWasm1 === hWasm2 && hWasm1 === hO0 && hO0 === hO3 && imports.length === 0;
  const payload = {
    schema_version: "vux-proof-v1",
    gate_id: "VUX-DSL-CROSS-ISA-PARITY",
    adrs_verified: ["ADR-01", "ADR-07", "ADR-18"],
    wasm_size_bytes: wasmBytes.length,
    wasm_sha256: sha256Hex(wasmBytes),
    wasm_import_count: imports.length,
    x86_64_debug_O0_sha256: hO0,
    x86_64_release_O3_sha256: hO3,
    wasm32_release_O3_run1_sha256: hWasm1,
    wasm32_release_O3_run2_sha256: hWasm2,
    bit_exact_match: allMatch,
  };
  const detSha = sha256Hex(canonicalJson(payload));
  const receipt = {
    ...payload,
    status: allMatch ? "ACCEPTED" : "FAILED",
    deterministic_payload_sha256: detSha,
    toolchain: {
      rustc: rustcVer,
      node: process.version,
    },
    run_metadata: {
      timestamp_utc: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
      wall_clock_ms: Math.round((performance.now() - t0) * 100) / 100,
    },
  };

  mkdirSync(dirname(RECEIPT_PATH), { recursive: true });
  writeFileSync(RECEIPT_PATH, JSON.stringify(receipt, null, 2) + "\n", "utf8");

  console.log(`VUX-DSL Cross-ISA Parity: ${allMatch ? "PASS (100% BIT-EXACT)" : "FAIL"}`);
  console.log(`  x86_64 -O0 : ${hO0}`);
  console.log(`  x86_64 -O3 : ${hO3}`);
  console.log(`  wasm32 -O3 : ${hWasm1} (imports=${imports.length})`);
  console.log(`  Receipt    : ${RECEIPT_PATH}`);
  process.exit(allMatch ? 0 : 1);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
