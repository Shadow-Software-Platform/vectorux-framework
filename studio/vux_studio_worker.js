// Module B WebWorker (`CompatMode` std wasm32 <= 128 MiB) -> Module A Ring-Buffer Delta Bridge
// Hosts `vux_studio_compat.wasm` off the main thread so Module A keeps 0 WASM host imports.

let compatInstance = null;
let compatExports = null;
const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8");

async function ensureLoaded(wasmUrl) {
  if (compatExports) return compatExports;
  const resp = await fetch(wasmUrl || "./vux_studio_compat.wasm", { cache: "no-store" });
  if (!resp.ok) {
    throw new Error(`HTTP ${resp.status} loading Module B compat WASM`);
  }
  const bytes = new Uint8Array(await resp.arrayBuffer());
  const mod = new WebAssembly.Module(bytes);
  const inst = await WebAssembly.instantiate(mod, {});
  compatInstance = inst;
  compatExports = inst.exports;
  const memBytes = compatExports.memory.buffer.byteLength;
  const budget = compatExports.wasm_compat_memory_budget_bytes();
  if (memBytes > budget) {
    throw new Error(`Module B memory ${memBytes} exceeds budget ${budget}`);
  }
  return compatExports;
}

self.onmessage = async (ev) => {
  const msg = ev.data || {};
  try {
    const ex = await ensureLoaded(msg.wasmUrl);
    if (msg.type === "init") {
      self.postMessage({
        type: "ready",
        memoryBytes: ex.memory.buffer.byteLength,
        budgetBytes: ex.wasm_compat_memory_budget_bytes(),
      });
      return;
    }
    if (msg.type === "projectDelta") {
      const payloadStr = typeof msg.payload === "string" ? msg.payload : JSON.stringify(msg.payload || {});
      const encoded = encoder.encode(payloadStr);
      const cap = ex.wasm_compat_in_cap();
      if (encoded.length > cap) {
        self.postMessage({ type: "deltaResult", id: msg.id, ok: false, error: "payload exceeds compat cap" });
        return;
      }
      const inPtr = ex.wasm_compat_in_ptr();
      new Uint8Array(ex.memory.buffer, inPtr, encoded.length).set(encoded);
      const rc = ex.wasm_compat_process_delta(encoded.length);
      const outPtr = ex.wasm_compat_out_ptr();
      const outLen = ex.wasm_compat_out_len();
      const outJson = decoder.decode(new Uint8Array(ex.memory.buffer, outPtr, outLen));
      self.postMessage({
        type: "deltaResult",
        id: msg.id,
        ok: rc === 0,
        rc,
        json: outJson,
        memoryBytes: ex.memory.buffer.byteLength,
      });
    }
  } catch (err) {
    self.postMessage({ type: "error", id: msg.id, error: String(err && err.message ? err.message : err) });
  }
};
